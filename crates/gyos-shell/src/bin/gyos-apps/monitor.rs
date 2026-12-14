use super::*;
use std::fs;

fn cpu() -> Option<(u64, u64)> {
    let data = fs::read_to_string("/proc/stat").ok()?;
    let times: Vec<u64> = data
        .lines()
        .next()?
        .split_whitespace()
        .skip(1)
        .take(8)
        .filter_map(|s| s.parse().ok())
        .collect();
    Some((times.iter().sum(), times.get(3)? + times.get(4)?))
}
fn memory() -> Option<(u64, u64)> {
    let data = fs::read_to_string("/proc/meminfo").ok()?;
    let field = |key: &str| {
        data.lines()
            .find(|line| line.starts_with(key))?
            .split_whitespace()
            .nth(1)?
            .parse::<u64>()
            .ok()
    };
    let total = field("MemTotal:")?;
    Some((total.saturating_sub(field("MemAvailable:")?), total))
}
fn command(program: &str, args: &[&str]) -> String {
    match std::process::Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
    {
        Ok(out) if out.status.success() => {
            String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
        }
        _ => format!("Unable to run {program}."),
    }
}
fn report(body: &gtk::Box) -> gtk::Label {
    let text = gtk::Label::builder()
        .selectable(true)
        .xalign(0.)
        .yalign(0.)
        .label("Loading…")
        .build();
    text.add_css_class("monospace");
    text.add_css_class("card");
    let scroll = gtk::ScrolledWindow::builder().child(&text)
        .vscrollbar_policy(gtk::PolicyType::Never).hexpand(true).build();
    body.append(&scroll);
    text
}
fn format_health_report(
    boot: &str,
    mem: &str,
    zram: &str,
    firewall: &str,
    sysctl: &[(&str, &str)],
    session: &str,
) -> String {
    let mut out = String::new();
    out.push_str("Boot\n");
    out.push_str(boot.trim());
    out.push_str("\n\nMemory and zRAM\n");
    out.push_str(mem.trim());
    if !zram.trim().is_empty() {
        out.push('\n');
        out.push_str(zram.trim());
    } else {
        out.push_str("\nNo active swap/zRAM device");
    }
    out.push_str("\n\nSecurity baseline\n");
    out.push_str(&format!("nftables.service: {}\n", firewall.trim()));
    for (k, v) in sysctl {
        out.push_str(&format!("{k}: {}\n", v.trim()));
    }
    out.push_str("\nGraphics and audio\n");
    out.push_str(session.trim());
    out
}

fn read_proc_sys(rel: &str) -> String {
    fs::read_to_string(format!("/proc/sys/{rel}"))
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|_| "unavailable".to_owned())
}

fn collect_health_report() -> String {
    let boot = command("systemd-analyze", &[]);
    let mem = command("free", &["-h"]);
    let zram = command("/usr/sbin/swapon", &["--show=NAME,TYPE,SIZE,USED,PRIO"]);
    let fw = command("systemctl", &["is-active", "nftables.service"]);
    let kptr = read_proc_sys("kernel/kptr_restrict");
    let dmesg = read_proc_sys("kernel/dmesg_restrict");
    let ptrace = read_proc_sys("kernel/yama/ptrace_scope");
    let syncookies = read_proc_sys("net/ipv4/tcp_syncookies");
    let pipewire = command("systemctl", &["--user", "is-active", "pipewire.service"]);
    let wireplumber = command("systemctl", &["--user", "is-active", "wireplumber.service"]);
    let wayland = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "unset".to_owned());
    let session_type = std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".to_owned());
    let session = format!(
        "XDG_SESSION_TYPE: {session_type}\nWAYLAND_DISPLAY: {wayland}\npipewire.service: {}\nwireplumber.service: {}",
        pipewire.trim(),
        wireplumber.trim()
    );
    format_health_report(
        &boot,
        &mem,
        &zram,
        &fw,
        &[
            ("kernel.kptr_restrict", &kptr),
            ("kernel.dmesg_restrict", &dmesg),
            ("kernel.yama.ptrace_scope", &ptrace),
            ("net.ipv4.tcp_syncookies", &syncookies),
        ],
        &session,
    )
}

fn history(body: &gtk::Box) -> impl Fn(f64) + use<> {
    let chart = gtk::DrawingArea::builder().content_height(112).hexpand(true).build();
    chart.add_css_class("chart");
    chart.set_tooltip_text(Some("Last 30 samples · 2 seconds per sample"));
    let values = std::rc::Rc::new(std::cell::RefCell::new(std::collections::VecDeque::<f64>::new()));
    let data = values.clone();
    chart.set_draw_func(move |area, cr, w, h| {
        let (w,h) = (w as f64, h as f64);
        let c = area.style_context().color();
        let color = |a| cr.set_source_rgba(c.red().into(),c.green().into(),c.blue().into(),a);
        color(0.13);
        cr.set_line_width(1.);
        for i in 1..10 {
            let x = w * i as f64 / 10.;
            cr.move_to(x,0.); cr.line_to(x,h);
        }
        for i in 1..4 {
            let y = h * i as f64 / 4.;
            cr.move_to(0.,y); cr.line_to(w,y);
        }
        let _ = cr.stroke();
        let data = data.borrow();
        if data.is_empty() {return;}
        let left = w * (30-data.len()) as f64 / 30.;
        cr.move_to(left, h * (1.-data[0]));
        for (i,v) in data.iter().enumerate() {
            cr.line_to(left + (i+1) as f64*w/30., h*(1.-v));
        }
        color(1.);
        cr.set_line_width(2.);
        let _ = cr.stroke_preserve();
        cr.line_to(w,h); cr.line_to(left,h); cr.close_path();
        color(0.18);
        let _ = cr.fill();
    });
    body.append(&chart);
    move |sample| {
        let mut values = values.borrow_mut();
        if values.len()==30 { values.pop_front(); }
        values.push_back(sample);
        chart.queue_draw();
    }
}

pub fn build(root: &gtk::Box) {
    toolbar(root, "System Monitor");
    let layout = row();
    layout.set_vexpand(true);
    root.append(&layout);
    let nav = gtk::StackSidebar::new();
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(160);
    nav.set_stack(&stack);
    layout.append(&nav);
    layout.append(&stack);
    let perf = page(&stack, "performance", "Performance");
    let cpu_label = label("Processor   ·   Sampling…");
    perf.append(&cpu_label);
    let cpu_bar = gtk::ProgressBar::new();
    perf.append(&cpu_bar);
    let cpu_graph = history(&perf);
    let memory_label = label("Memory");
    perf.append(&memory_label);
    let memory_bar = gtk::ProgressBar::new();
    perf.append(&memory_bar);
    let memory_graph = history(&perf);
    let processes = page(&stack, "processes", "Processes");
    processes.append(&label("Sorted by resident memory (KiB)"));
    let list = report(&processes);
    let devices = page(&stack, "storage", "Storage");
    devices.append(&label("Block devices and mount points   ·   Read only"));
    let disks = report(&devices);
    let health_page = page(&stack, "health", "System Health");
    let health_actions = row();
    let health_note = wrapped_label("Boot timing, zRAM, firewall, sysctl hardening, and audio   ·   Read only");
    health_actions.append(&health_note);
    health_page.append(&health_actions);
    let health_text = report(&health_page);
    {
        let target = health_text.clone();
        let note = health_note.clone();
        button(&health_actions, "Copy report", move || {
            let content = target.label();
            WidgetExt::clipboard(&target).set_text(&content);
            note.set_label("Copied diagnostics report to Wayland clipboard.");
        });
    }
    let health_initial = health_text.clone();
    glib::spawn_future_local(async move {
        if let Ok(data) = gio::spawn_blocking(collect_health_report).await {
            health_initial.set_label(&data);
        }
    });
    let stack = stack.downgrade();
    glib::spawn_future_local(async move {
        let mut previous = None;
        while let Some(active) = stack.upgrade().and_then(|s| s.visible_child_name()) {
            match active.as_str() {
                "processes" => {
                    if let Ok(data) = gio::spawn_blocking(|| {
                        command("ps", &["-eo", "pid,user,rss,comm", "--sort=-rss"])
                    })
                    .await
                    {
                        list.set_label(&data);
                    }
                }
                "storage" => {
                    if let Ok(data) = gio::spawn_blocking(|| {
                        command("lsblk", &["-o", "NAME,SIZE,TYPE,FSTYPE,MOUNTPOINT"])
                    })
                    .await
                    {
                        disks.set_label(&data);
                    }
                }
                "health" => {
                    if let Ok(data) = gio::spawn_blocking(collect_health_report).await {
                        health_text.set_label(&data);
                    }
                }
                _ => {
                    if let Some((total, idle)) = cpu() {
                        if let Some((last, unused)) = previous {
                            let dt = total.saturating_sub(last);
                            let pct = dt.saturating_sub(idle.saturating_sub(unused)) as f64
                                / dt.max(1) as f64;
                            cpu_bar.set_fraction(pct);
                            cpu_graph(pct);
                            cpu_label.set_label(&format!("Processor   ·   {:.0}%", pct * 100.));
                        }
                        previous = Some((total, idle));
                    }
                    if let Some((used, total)) = memory() {
                        memory_label.set_label(&format!(
                            "Memory   ·   {} MiB of {} MiB",
                            used / 1024,
                            total / 1024
                        ));
                        memory_bar.set_fraction(used as f64 / total.max(1) as f64);
                        memory_graph(memory_bar.fraction());
                    }
                }
            }
            glib::timeout_future_seconds(2).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_health_report_sections() {
        let out = format_health_report(
            "Startup finished in 2.1s (kernel) + 4.3s (userspace)",
            "Mem: 2.0Gi 410Mi 1.5Gi",
            "/dev/zram0 partition 1024M 0B 100",
            "active",
            &[
                ("kernel.kptr_restrict", "2"),
                ("kernel.dmesg_restrict", "1"),
            ],
            "WAYLAND_DISPLAY: wayland-0",
        );
        assert!(out.contains("Startup finished in 2.1s"));
        assert!(out.contains("/dev/zram0 partition 1024M"));
        assert!(out.contains("nftables.service: active"));
        assert!(out.contains("kernel.kptr_restrict: 2"));
        assert!(out.contains("WAYLAND_DISPLAY: wayland-0"));
    }
}
