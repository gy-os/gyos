use super::pkg::{
    UpgradablePkg, apt_lists_available, is_live_session, is_valid_channel_url,
    last_refresh_summary, list_pending_updates, read_update_channel, reboot_required, run_helper,
};
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

struct UpdateState {
    busy: bool,
    has_updates: bool,
}

fn pill(text: &str, class_name: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("pill");
    if !class_name.is_empty() {
        l.add_css_class(class_name);
    }
    l
}

fn clear_box(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

pub fn build(root: &gtk::Box) {
    let bar = toolbar(root, "Software Updater");
    let state = Rc::new(RefCell::new(UpdateState {
        busy: false,
        has_updates: false,
    }));

    let page_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
    page_box.add_css_class("page");
    let scroller = gtk::ScrolledWindow::builder()
        .child(&page_box)
        .vexpand(true)
        .hexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    root.append(&scroller);

    let summary_card = gtk::Box::new(gtk::Orientation::Vertical, 4);
    summary_card.add_css_class("card");
    let summary_title = label("Checking installed package status…");
    summary_title.add_css_class("heading");
    let summary_meta = label("");
    summary_meta.add_css_class("muted");
    summary_card.append(&summary_title);
    summary_card.append(&summary_meta);
    page_box.append(&summary_card);

    // GYos Update Channel Card
    let channel_card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    channel_card.add_css_class("card");
    let chan_row = row();
    let chan_label = label("GYos update channel");
    chan_label.add_css_class("section");
    chan_row.append(&chan_label);

    let chan_dd = gtk::DropDown::from_strings(&[
        "Stable (GitHub Pages)",
        "Dev (GitHub Pages)",
        "Local Dev Server",
    ]);
    let init_chan = read_update_channel();
    chan_dd.set_selected(match init_chan.channel.as_str() {
        "dev" => 1,
        "local" => 2,
        _ => 0,
    });
    chan_row.append(&chan_dd);

    let apply_chan_btn = gtk::Button::with_label("Apply channel");
    chan_row.append(&apply_chan_btn);
    channel_card.append(&chan_row);

    let url_entry = gtk::Entry::new();
    url_entry.set_placeholder_text(Some("http://10.0.2.2:8088"));
    if init_chan.channel == "local" {
        url_entry.set_text(&init_chan.uri);
    } else {
        url_entry.set_text("http://10.0.2.2:8088");
    }
    url_entry.set_visible(init_chan.channel == "local");
    chan_dd.connect_selected_notify({
        let url_entry = url_entry.clone();
        move |dd| url_entry.set_visible(dd.selected() == 2)
    });
    channel_card.append(&url_entry);
    page_box.append(&channel_card);

    if is_live_session() {
        let live_banner = wrapped_label(
            "Live session: update checks reflect the ISO baseline; install GYos to persist system updates across reboots.",
        );
        live_banner.add_css_class("banner");
        page_box.append(&live_banner);
    }

    let reboot_banner = row();
    reboot_banner.append(&wrapped_label("Save your work and restart to finish applying updates."));
    let restart = gtk::Button::with_label("Restart now");
    let restart_state = state.clone();
    restart.connect_clicked(move |btn| {
        if restart_state.borrow().busy {
            return;
        }
        btn.set_sensitive(false);
        let btn = btn.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(|| {
                std::process::Command::new("systemctl").arg("reboot").status()
            }).await;
            if !matches!(result, Ok(Ok(status)) if status.success()) {
                btn.set_label("Restart failed. Retry");
                btn.set_sensitive(true);
            }
        });
    });
    reboot_banner.append(&restart);
    reboot_banner.add_css_class("banner");
    reboot_banner.set_visible(reboot_required());
    page_box.append(&reboot_banner);

    let list_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    page_box.append(&list_box);

    let log_heading = label("Update Activity Log");
    log_heading.add_css_class("section");
    page_box.append(&log_heading);

    let log_buf = gtk::TextBuffer::new(None);
    let log_view = gtk::TextView::builder()
        .buffer(&log_buf)
        .editable(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .build();
    log_view.add_css_class("log-view");
    let log_scroll = gtk::ScrolledWindow::builder()
        .child(&log_view)
        .min_content_height(130)
        .vexpand(false)
        .build();
    page_box.append(&log_scroll);

    let progress = gtk::ProgressBar::new();
    progress.set_visible(false);
    root.append(&progress);
    let status_bar = status(root);

    let install_btn = gtk::Button::with_label("Install updates");
    install_btn.set_sensitive(false);

    type OpRunner = Rc<dyn Fn(Vec<String>, String)>;
    let ctx_run_op: Rc<RefCell<Option<OpRunner>>> = Rc::new(RefCell::new(None));

    let refresh_view: Rc<dyn Fn()> = {
        let state = state.clone();
        let summary_title = summary_title.clone();
        let summary_meta = summary_meta.clone();
        let list_box = list_box.clone();
        let reboot_banner = reboot_banner.clone();
        let status_bar = status_bar.clone();
        let install_btn = install_btn.clone();
        let ctx_run_op = ctx_run_op.clone();
        Rc::new(move || {
            let state = state.clone();
            let summary_title = summary_title.clone();
            let summary_meta = summary_meta.clone();
            let list_box = list_box.clone();
            let reboot_banner = reboot_banner.clone();
            let status_bar = status_bar.clone();
            let install_btn = install_btn.clone();
            let ctx_run_op = ctx_run_op.clone();
            glib::spawn_future_local(async move {
                let (updates, has_lists, refreshed, need_reboot, channel_cfg) =
                    gio::spawn_blocking(|| {
                        (
                            list_pending_updates(),
                            apt_lists_available(),
                            last_refresh_summary(),
                            reboot_required(),
                            read_update_channel(),
                        )
                    })
                    .await
                    .unwrap_or_else(|_| {
                        (
                            Vec::new(),
                            false,
                            String::new(),
                            false,
                            read_update_channel(),
                        )
                    });

                reboot_banner.set_visible(need_reboot);
                let gyos_updates: Vec<&UpgradablePkg> =
                    updates.iter().filter(|u| u.is_gyos).collect();
                let security: Vec<&UpgradablePkg> = updates
                    .iter()
                    .filter(|u| u.is_security && !u.is_gyos)
                    .collect();
                let other: Vec<&UpgradablePkg> = updates
                    .iter()
                    .filter(|u| !u.is_security && !u.is_gyos)
                    .collect();

                let sec_count = security.len();
                let total = updates.len();
                state.borrow_mut().has_updates = total > 0;
                install_btn.set_sensitive(total > 0 && !state.borrow().busy);

                let chan_tag = match channel_cfg.channel.as_str() {
                    "dev" => "Dev",
                    "local" => "Local",
                    _ => "Stable",
                };

                if total == 0 {
                    if has_lists {
                        summary_title.set_label("Your system is up to date");
                    } else {
                        summary_title.set_label("Ready to check for Debian & GYos updates");
                    }
                    summary_meta.set_label(&format!(
                        "Channel: {chan_tag} ({})   ·   Last APT refresh: {refreshed}",
                        channel_cfg.uri
                    ));
                } else {
                    summary_title.set_label(&format!(
                        "{total} update{} available ({} GYos, {sec_count} security)",
                        if total == 1 { "" } else { "s" },
                        gyos_updates.len()
                    ));
                    summary_meta.set_label(&format!(
                        "Channel: {chan_tag} ({})   ·   Last APT refresh: {refreshed}",
                        channel_cfg.uri
                    ));
                }

                clear_box(&list_box);

                if !gyos_updates.is_empty() {
                    let head = row();
                    let h = label("GYos System Updates");
                    h.add_css_class("section");
                    head.append(&h);
                    if let Some(run_op) = ctx_run_op.borrow().clone() {
                        button(&head, "Update GYos", move || {
                            run_op(
                                vec!["upgrade-gyos".to_owned()],
                                "Installing GYos system updates…".to_owned(),
                            );
                        });
                    }
                    list_box.append(&head);
                    for pkg in gyos_updates {
                        list_box.append(&update_row(pkg));
                    }
                }
                if !security.is_empty() {
                    let h = label("Security updates");
                    h.add_css_class("section");
                    list_box.append(&h);
                    for pkg in security {
                        list_box.append(&update_row(pkg));
                    }
                }
                if !other.is_empty() {
                    let h = label("System and application updates");
                    h.add_css_class("section");
                    list_box.append(&h);
                    for pkg in other {
                        list_box.append(&update_row(pkg));
                    }
                }
                if total == 0 && !has_lists {
                    let hint = wrapped_label(
                        "Local package lists have not been downloaded yet. Click 'Check for updates' while connected to the network.",
                    );
                    hint.add_css_class("muted");
                    list_box.append(&hint);
                }
                status_bar.set_label(&format!(
                    "{total} pending update{}   ·   Channel: {chan_tag}   ·   APT index: {refreshed}",
                    if total == 1 { "" } else { "s" }
                ));
            });
        })
    };

    let run_op: Rc<dyn Fn(Vec<String>, String)> = {
        let state = state.clone();
        let status_bar = status_bar.clone();
        let progress = progress.clone();
        let log_buf = log_buf.clone();
        let install_btn = install_btn.clone();
        let apply_chan_btn = apply_chan_btn.clone();
        let refresh_view = refresh_view.clone();
        Rc::new(move |args: Vec<String>, summary: String| {
            if state.borrow().busy {
                return;
            }
            state.borrow_mut().busy = true;
            install_btn.set_sensitive(false);
            apply_chan_btn.set_sensitive(false);
            status_bar.set_label(&summary);
            progress.set_visible(true);
            log_buf.set_text(&format!("$ pkexec gyos-pkg-helper {}\n", args.join(" ")));

            let p_tick = progress.clone();
            let s_tick = state.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
                if s_tick.borrow().busy {
                    p_tick.pulse();
                    glib::ControlFlow::Continue
                } else {
                    glib::ControlFlow::Break
                }
            });

            let state = state.clone();
            let status_bar = status_bar.clone();
            let progress = progress.clone();
            let log_buf = log_buf.clone();
            let install_btn = install_btn.clone();
            let apply_chan_btn = apply_chan_btn.clone();
            let refresh_view = refresh_view.clone();
            glib::spawn_future_local(async move {
                let res = gio::spawn_blocking(move || {
                    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                    run_helper(&refs)
                })
                .await
                .unwrap_or_else(|_| Err("Background task aborted.".to_owned()));

                state.borrow_mut().busy = false;
                progress.set_visible(false);
                apply_chan_btn.set_sensitive(true);
                match res {
                    Ok(out) => {
                        let mut end = log_buf.end_iter();
                        log_buf.insert(&mut end, &out);
                        status_bar.set_label(&format!("{summary}   ·   Completed."));
                    }
                    Err(err) => {
                        let mut end = log_buf.end_iter();
                        log_buf.insert(&mut end, &err);
                        status_bar.set_label(&format!("Error: {}", pkg::error_summary(&err)));
                        install_btn.set_sensitive(state.borrow().has_updates);
                        return;
                    }
                }
                refresh_view();
            });
        })
    };
    *ctx_run_op.borrow_mut() = Some(run_op.clone());

    {
        let op = run_op.clone();
        let chan_dd = chan_dd.clone();
        let url_entry = url_entry.clone();
        let status_bar = status_bar.clone();
        apply_chan_btn.connect_clicked(move |_| {
            let (args, label_msg) = match chan_dd.selected() {
                1 => (
                    vec!["set-channel".to_owned(), "dev".to_owned()],
                    "Switching GYos update channel to Dev (GitHub Pages)…".to_owned(),
                ),
                2 => {
                    let url = url_entry.text().trim().to_owned();
                    if !is_valid_channel_url(&url) {
                        status_bar.set_label("Enter a valid http:// or https:// local server URL.");
                        return;
                    }
                    (
                        vec!["set-channel".to_owned(), "local".to_owned(), url.clone()],
                        format!("Switching GYos update channel to Local ({url})…"),
                    )
                }
                _ => (
                    vec!["set-channel".to_owned(), "stable".to_owned()],
                    "Switching GYos update channel to Stable (GitHub Pages)…".to_owned(),
                ),
            };
            op(args, label_msg);
        });
    }

    {
        let op = run_op.clone();
        button(&bar, "Check for updates", move || {
            op(
                vec!["refresh".to_owned()],
                "Checking Debian, GYos, and Flatpak repositories for updates…".to_owned(),
            );
        });
    }
    {
        let op = run_op.clone();
        install_btn.connect_clicked(move |_| {
            op(
                vec!["upgrade".to_owned()],
                "Installing available system and application updates…".to_owned(),
            );
        });
        bar.append(&install_btn);
    }
    button(&bar, "Open Software", || {
        let _ = spawn("software", None);
    });

    refresh_view();
}

fn update_row(pkg: &UpgradablePkg) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    card.add_css_class("card");

    let left = gtk::Box::new(gtk::Orientation::Vertical, 4);
    left.set_hexpand(true);

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let name = label(&pkg.name);
    name.add_css_class("section");
    name.set_hexpand(false);
    top.append(&name);
    if pkg.is_gyos {
        top.append(&pill("GYos", "pill-accent"));
    } else {
        top.append(&pill(pkg.source.label(), ""));
    }
    if pkg.is_security {
        top.append(&pill("Security", "pill-warn"));
    }
    left.append(&top);

    let versions = label(&format!(
        "{}  ->  {}   ·   {}",
        pkg.current_version, pkg.candidate_version, pkg.origin
    ));
    versions.add_css_class("muted");
    left.append(&versions);
    card.append(&left);
    card
}
