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
    body.append(&text);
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
    let memory_label = label("Memory");
    perf.append(&memory_label);
    let memory_bar = gtk::ProgressBar::new();
    perf.append(&memory_bar);
    let processes = page(&stack, "processes", "Processes");
    processes.append(&label("Sorted by resident memory (KiB)"));
    let list = report(&processes);
    let devices = page(&stack, "storage", "Storage");
    devices.append(&label("Block devices and mount points   ·   Read only"));
    let disks = report(&devices);
    let health_page = page(&stack, "health", "System Health");
    let health_actions = row();
    let health_note = label("Boot timing, zRAM, firewall, sysctl hardening, and audio   ·   Read only");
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
