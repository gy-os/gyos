use super::*;
use std::{fs, process::Command};
#[path = "../../network.rs"]
mod profile;

fn field(body: &gtk::Box, title: &str, hint: &str) -> gtk::Entry {
    let line = row();
    let caption = label(title);
    caption.set_hexpand(false);
    caption.set_width_chars(14);
    line.append(&caption);
    let entry = gtk::Entry::builder()
        .placeholder_text(hint)
        .hexpand(true)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(title)]);
    line.append(&entry);
    body.append(&line);
    entry
}

fn execute(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr)
            .lines()
            .last()
            .unwrap_or("Operation cancelled.")
            .to_owned())
    }
}

fn details(target: &gtk::Label, name: String) {
    target.set_label("Reading connection…");
    target.set_widget_name(&name);
    let target = target.downgrade();
    glib::spawn_future_local(async move {
        let adapter = name.clone();
        let data = gio::spawn_blocking(move || {
            let addresses =
                execute("ip", &["-brief", "address", "show", "dev", &adapter]).unwrap_or_default();
            let dns = execute("resolvectl", &["dns", &adapter]).unwrap_or_default();
            let route =
                execute("ip", &["route", "show", "default", "dev", &adapter]).unwrap_or_default();
            format!(
                "{}\nDNS   {}\n{}",
                addresses.split_whitespace().collect::<Vec<_>>().join("   "),
                dns.split_once(": ").map(|p| p.1).unwrap_or("Automatic"),
                route
            )
        })
        .await;
        if let Some(target) = target.upgrade()
            && target.widget_name() == name
        {
            target.set_label(
                data.as_deref()
                    .map(str::trim)
                    .unwrap_or("Could not read adapter status."),
            );
        }
    });
}

fn apply(body: &gtk::Box, status: &gtk::Label, args: Vec<String>, wifi: bool) {
    body.set_sensitive(false);
    status.set_label("Waiting for authorization…");
    let body = body.clone();
    let status = status.clone();
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(move || {
            if wifi && execute("systemctl", &["is-active", "--quiet", "iwd.service"]).is_ok() {
                return Command::new("iwgtk")
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| e.to_string());
            }
            let mut params = vec!["/usr/libexec/gyos-network"];
            params.extend(args.iter().map(String::as_str));
            execute("pkexec", &params)?;
            if wifi {
                Command::new("iwgtk").spawn().map_err(|e| e.to_string())?;
            }
            Ok::<_, String>(())
        })
        .await;
        body.set_sensitive(true);
        match result {
            Ok(Ok(())) => status.set_label(if wifi {
                "Wi-Fi manager opened."
            } else {
                "Settings saved. Refresh to see the new addresses."
            }),
            Ok(Err(e)) => status.set_label(&e),
            _ => status.set_label("Could not change network settings."),
        }
    });
}

pub fn build(stack: &gtk::Stack) {
    let body = page(stack, "network", "Network & internet");
    let mut names: Vec<_> = fs::read_dir("/sys/class/net")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| profile::supported(name))
        .collect();
    names.sort();
    let wifi = names.iter().any(|n| n.starts_with("wl"));
    let wifi_line = row();
    wifi_line.add_css_class("card");
    wifi_line.append(&gtk::Image::from_icon_name("network-wireless-symbolic"));
    wifi_line.append(&wrapped_label(if wifi {
        "Wi-Fi networks"
    } else {
        "No Wi-Fi adapter detected. Virtual machines usually use Ethernet."
    }));
    let wifi_btn = gtk::Button::with_label("Choose network");
    wifi_btn.set_sensitive(wifi);
    wifi_line.append(&wifi_btn);
    body.append(&wifi_line);
    if names.is_empty() {
        body.append(&wrapped_label(
            "No supported adapters found. Reopen Settings after connecting one.",
        ));
        return;
    }
    let summary = gtk::Box::new(gtk::Orientation::Vertical, 8);
    summary.add_css_class("card");
    body.append(&summary);
    let head = row();
    head.append(&gtk::Image::from_icon_name("network-wired-symbolic"));
    head.append(&label("Adapter"));
    let selector =
        gtk::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
    head.append(&selector);
    let refresh = gtk::Button::with_label("Refresh");
    head.append(&refresh);
    summary.append(&head);
    let info = wrapped_label("");
    info.set_selectable(true);
    info.add_css_class("muted");
    summary.append(&info);
    let form = gtk::Box::new(gtk::Orientation::Vertical, 10);
    form.add_css_class("card");
    body.append(&form);
    let manual = gtk::CheckButton::with_label("Manual IPv4 address");
    form.append(&manual);
    let fields = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let reveal = gtk::Revealer::builder()
        .child(&fields)
        .transition_duration(160)
        .build();
    form.append(&reveal);
    manual
        .bind_property("active", &reveal, "reveal-child")
        .sync_create()
        .build();
    let ip = field(&fields, "IPv4 / prefix", "192.168.1.20/24");
    let router = field(&fields, "Gateway", "192.168.1.1");
    let dns = field(&form, "DNS servers", "Automatic");
    let note = wrapped_label(
        "Separate IPv4 or IPv6 servers with commas. Applying changes may briefly disconnect this adapter.",
    );
    note.add_css_class("muted");
    form.append(&note);
    let actions = row();
    let reset = gtk::Button::with_label("Restore automatic");
    actions.append(&reset);
    let status = wrapped_label("");
    actions.append(&status);
    let save = gtk::Button::with_label("Apply");
    save.add_css_class("primary");
    actions.append(&save);
    body.append(&actions);
    let selected = |s: &gtk::DropDown| {
        s.selected_item()
            .and_downcast::<gtk::StringObject>()
            .map(|v| v.string().to_string())
            .unwrap_or_default()
    };
    let load = {
        let (ip, router, dns, manual, info, status) = (
            ip.clone(),
            router.clone(),
            dns.clone(),
            manual.clone(),
            info.clone(),
            status.clone(),
        );
        move |s: &gtk::DropDown| {
            let name = selected(s);
            let config = fs::read_to_string(profile::profile(&name)).unwrap_or_default();
            let values = |prefix: &str| {
                config
                    .lines()
                    .filter_map(|line| line.strip_prefix(prefix))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            ip.set_text(&values("Address="));
            router.set_text(&values("Gateway="));
            dns.set_text(&values("DNS="));
            manual.set_active(!ip.text().is_empty());
            status.set_label("");
            details(&info, name);
        }
    };
    load(&selector);
    selector.connect_selected_notify(load);
    let pick = selector.clone();
    refresh.connect_clicked(move |_| details(&info, selected(&pick)));
    let (page, feedback) = (body.downgrade(), status.clone());
    wifi_btn.connect_clicked(move |_| {
        if let Some(page) = page.upgrade() {
            apply(&page, &feedback, vec!["enable-wifi".into()], true);
        }
    });
    let (toggle, addr, gw, servers) = (manual.clone(), ip.clone(), router.clone(), dns.clone());
    let feedback = status.clone();
    reset.connect_clicked(move |_| {
        toggle.set_active(false);
        addr.set_text("");
        gw.set_text("");
        servers.set_text("");
        feedback.set_label("Click Apply to restore DHCP and DNS.");
    });
    let page = body.downgrade();
    save.connect_clicked(move |_| {
        let name = selected(&selector);
        let (ip, gw) = if manual.is_active() {
            if ip.text().trim().is_empty() {
                status.set_label("Enter an IPv4 address and prefix.");
                return;
            }
            (ip.text().trim().to_owned(), router.text().trim().to_owned())
        } else {
            (String::new(), String::new())
        };
        let dns = dns.text().trim().to_owned();
        if let Err(e) = profile::render(&name, &ip, &gw, &dns) {
            status.set_label(e);
            return;
        }
        if let Some(page) = page.upgrade() {
            apply(&page, &status, vec![name, ip, gw, dns], false);
        }
    });
}
