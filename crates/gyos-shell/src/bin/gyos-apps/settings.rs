use super::*;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
struct DisplayMode {
    mode: String,
    label: String,
    current: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DisplayOutput {
    name: String,
    description: String,
    enabled: bool,
    scale: String,
    transform: String,
    modes: Vec<DisplayMode>,
}

fn cmd_stdout(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("timeout")
        .arg("4")
        .arg(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn parse_wlr_randr(raw: &str) -> Vec<DisplayOutput> {
    let mut outputs = Vec::new();
    let mut current: Option<DisplayOutput> = None;
    let mut in_modes = false;

    for line in raw.lines() {
        let indent = line.len() - line.trim_start().len();
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if indent == 0 {
            if let Some(done) = current.take() {
                outputs.push(done);
            }
            let mut parts = trimmed.splitn(2, char::is_whitespace);
            let name = parts.next().unwrap_or("").to_owned();
            let desc = parts
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"')
                .to_owned();
            current = Some(DisplayOutput {
                name,
                description: desc,
                enabled: false,
                scale: "1.0".to_owned(),
                transform: "normal".to_owned(),
                modes: Vec::new(),
            });
            in_modes = false;
            continue;
        }

        let Some(out) = current.as_mut() else {
            continue;
        };
        if trimmed.starts_with("Enabled:") {
            out.enabled = trimmed.contains("yes");
            in_modes = false;
        } else if trimmed == "Modes:" {
            in_modes = true;
        } else if let Some(val) = trimmed.strip_prefix("Transform:") {
            out.transform = val.trim().to_owned();
            in_modes = false;
        } else if let Some(val) = trimmed.strip_prefix("Scale:") {
            out.scale = val.trim().to_owned();
            in_modes = false;
        } else if trimmed.starts_with("Position:") || trimmed.starts_with("Make:") {
            in_modes = false;
        } else if in_modes && trimmed.contains("px,") {
            let is_cur = trimmed.contains("current");
            let res = trimmed.split_whitespace().next().unwrap_or("");
            let hz = trimmed
                .split("px,")
                .nth(1)
                .and_then(|rest| rest.split("Hz").next())
                .map(str::trim)
                .unwrap_or("");
            if !res.is_empty() && !hz.is_empty() {
                let mode_arg = format!("{res}@{hz}Hz");
                let label = if trimmed.contains("preferred") {
                    format!("{res} @ {hz} Hz (Recommended)")
                } else {
                    format!("{res} @ {hz} Hz")
                };
                if !out.modes.iter().any(|m| m.mode == mode_arg) {
                    out.modes.push(DisplayMode {
                        mode: mode_arg,
                        label,
                        current: is_cur,
                    });
                }
            }
        }
    }
    if let Some(done) = current {
        outputs.push(done);
    }
    outputs
}

fn display_config_path() -> PathBuf {
    glib::user_config_dir().join("gyos").join("display.sh")
}

fn save_display_command(output: &str, mode: &str, scale: &str, transform: &str) -> Result<(), String> {
    let path = display_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let script = format!(
        "#!/bin/sh\nwlr-randr --output '{}' --mode '{}' --scale '{}' --transform '{}'\n",
        output.replace('\'', ""),
        mode.replace('\'', ""),
        scale.replace('\'', ""),
        transform.replace('\'', "")
    );
    fs::write(&path, script).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&path, perms);
        }
    }
    Ok(())
}

fn card(body: &gtk::Box, title: &str) -> gtk::Box {
    let r = row();
    r.add_css_class("card");
    r.append(&label(title));
    body.append(&r);
    r
}

fn switch(body: &gtk::Box, prefs: &gio::Settings, title: &str, key: &str) {
    let control = gtk::Switch::new();
    control.update_property(&[gtk::accessible::Property::Label(title)]);
    prefs.bind(key, &control, "active").build();
    card(body, title).append(&control);
}

fn section(body: &gtk::Box, title: &str) -> gtk::Box {
    let name = label(title);
    name.add_css_class("section");
    body.append(&name);
    let r = row();
    r.set_homogeneous(true);
    body.append(&r);
    r
}

fn choice(
    r: &gtk::Box,
    prefs: &gio::Settings,
    key: &'static str,
    value: &'static str,
    name: &str,
) -> gtk::ToggleButton {
    let b = gtk::ToggleButton::with_label(name);
    b.update_property(&[gtk::accessible::Property::Label(name)]);
    let sync = {
        let weak = b.downgrade();
        move |p: &gio::Settings, _: &str| {
            if let Some(b) = weak.upgrade() {
                let active = p.string(key) == value
                    && (key != "background" || p.string("wallpaper").is_empty());
                b.set_active(active);
            }
        }
    };
    sync(prefs, key);
    prefs.connect_changed(Some(key), sync.clone());
    if key == "background" {
        prefs.connect_changed(Some("wallpaper"), sync.clone());
    }
    let prefs = prefs.clone();
    b.connect_clicked(move |_| {
        if key == "background" {
            prefs.reset("wallpaper");
        }
        if let Err(e) = prefs.set_string(key, value) {
            eprintln!("Preference: {e}");
        }
        sync(&prefs, key);
    });
    r.append(&b);
    b
}

fn personal(win: &Window, stack: &gtk::Stack, prefs: &gio::Settings) {
    let body = page(stack, "personal", "Personalization");
    let modes = section(&body, "Appearance");
    for (name, value) in [("Light", "light"), ("Dark", "dark"), ("System", "system")] {
        let b = choice(&modes, prefs, "appearance", value, name);
        if value == "system" {
            b.set_tooltip_text(Some("Follow the desktop color scheme"));
        }
    }
    let colors = section(&body, "Accent color");
    for (name, value, night, day) in gyos_shell::ACCENTS {
        let b = choice(&colors, prefs, "accent", value, name);
        let sample = row();
        sample.set_halign(gtk::Align::Center);
        let dot = gtk::DrawingArea::builder()
            .content_width(18)
            .content_height(18)
            .build();
        dot.set_draw_func(move |_, cr, w, h| {
            let x = w as f64 / 2.;
            let y = h as f64 / 2.;
            for (shade, start) in [(day, 0.), (night, std::f64::consts::PI)] {
                let c = gtk::gdk::RGBA::parse(shade).unwrap();
                cr.set_source_rgb(c.red().into(), c.green().into(), c.blue().into());
                cr.arc(x, y, 8., start, start + std::f64::consts::PI);
                let _ = cr.fill();
            }
        });
        sample.append(&dot);
        b.set_tooltip_text(Some(name));
        b.set_child(Some(&sample));
    }
    let scenes = section(&body, "Desktop background");
    for (name, key) in gyos_shell::wallpaper::SCENES {
        let b = choice(&scenes, prefs, "background", key, name);
        b.add_css_class("swatch");
        let tile = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let preview = gyos_shell::wallpaper::scene(key);
        preview.set_content_height(82);
        preview.set_vexpand(false);
        tile.append(&preview);
        tile.append(&gtk::Label::new(Some(name)));
        b.set_child(Some(&tile));
    }
    let custom = row();
    body.append(&custom);
    let file = label("");
    file.add_css_class("muted");
    custom.append(&file);
    let update = {
        let weak = file.downgrade();
        move |p: &gio::Settings, _: &str| {
            if let Some(file) = weak.upgrade() {
                let path = p.string("wallpaper");
                if path.is_empty() {
                    file.set_label("Use a local photo instead");
                    file.set_tooltip_text(None);
                } else {
                    file.set_label(
                        &Path::new(path.as_str())
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy(),
                    );
                    file.set_tooltip_text(Some(&path));
                }
            }
        }
    };
    update(prefs, "");
    prefs.connect_changed(Some("wallpaper"), update);
    let weak = win.downgrade();
    button(&custom, "Choose image…", {
        let prefs = prefs.clone();
        move || {
            let Some(win) = weak.upgrade() else { return };
            let file = file.clone();
            let prefs = prefs.clone();
            glib::spawn_future_local(async move {
                let dialog = gtk::FileChooserNative::new(
                    Some("Choose desktop background"),
                    Some(&win),
                    gtk::FileChooserAction::Open,
                    Some("Choose"),
                    Some("Cancel"),
                );
                let filter = gtk::FileFilter::new();
                filter.add_pixbuf_formats();
                filter.set_name(Some("Images"));
                dialog.add_filter(&filter);
                if dialog.run_future().await != gtk::ResponseType::Accept {
                    return;
                }
                let Some(image) = dialog.file() else { return };
                let Some(path) = image.path().filter(|p| p.is_file()) else {
                    file.set_label("Select a local image.");
                    return;
                };
                let Some(path) = path.to_str() else {
                    file.set_label("Choose a UTF-8 file name.");
                    return;
                };
                if let Ok(stream) = image.read_future(glib::Priority::DEFAULT).await
                    && gtk::gdk_pixbuf::Pixbuf::from_stream_at_scale_future(&stream, 128, 128, true)
                        .await
                        .is_ok()
                    && prefs.set_string("wallpaper", path).is_ok()
                {
                    return;
                }
                file.set_label("Unable to use this image.");
            });
        }
    });
    let bottom = row();
    body.append(&bottom);
    let persistence_note = if Path::new("/run/live/medium").exists() {
        "Live session changes reset on restart."
    } else {
        "Appearance preferences are saved for your user account."
    };
    let hint = label(persistence_note);
    hint.add_css_class("muted");
    bottom.append(&hint);
    let prefs = prefs.clone();
    button(&bottom, "Reset appearance", move || {
        for key in ["appearance", "accent", "background", "wallpaper"] {
            prefs.reset(key);
        }
    });
}

fn display_page(stack: &gtk::Stack) {
    let body = page(stack, "display", "Display");
    let header_row = row();
    let status_lbl = label("Detecting Wayland displays via wlr-randr…");
    status_lbl.add_css_class("muted");
    header_row.append(&status_lbl);
    body.append(&header_row);

    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.append(&list);

    let refresh: std::rc::Rc<dyn Fn()> = {
        let list = list.clone();
        let status_lbl = status_lbl.clone();
        std::rc::Rc::new(move || {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let outputs = cmd_stdout("wlr-randr", &[])
                .map(|raw| parse_wlr_randr(&raw))
                .unwrap_or_default();
            if outputs.is_empty() {
                status_lbl.set_label("No Wayland display outputs reported by wlr-randr.");
                return;
            }
            status_lbl.set_label(&format!(
                "Detected {} connected display(s). Changes apply immediately and persist on login.",
                outputs.len()
            ));

            for out in outputs {
                let c = gtk::Box::new(gtk::Orientation::Vertical, 8);
                c.add_css_class("card");

                let head = row();
                let title = label(&format!(
                    "{}{}",
                    out.name,
                    if out.description.is_empty() {
                        String::new()
                    } else {
                        format!("  ·  {}", out.description)
                    }
                ));
                title.add_css_class("section");
                head.append(&title);
                let state_lbl = gtk::Label::new(Some(if out.enabled { "Active" } else { "Disabled" }));
                state_lbl.add_css_class("muted");
                head.append(&state_lbl);
                c.append(&head);

                let mode_labels: Vec<String> = out.modes.iter().map(|m| m.label.clone()).collect();
                let mode_strs: Vec<&str> = mode_labels.iter().map(String::as_str).collect();
                let mode_dd = gtk::DropDown::from_strings(&mode_strs);
                if let Some(cur_idx) = out.modes.iter().position(|m| m.current) {
                    mode_dd.set_selected(cur_idx as u32);
                }

                let scales = ["1.0", "1.25", "1.5", "2.0"];
                let scale_dd = gtk::DropDown::from_strings(&["100% (1.0)", "125% (1.25)", "150% (1.5)", "200% (2.0)"]);
                let cur_scale_idx = scales
                    .iter()
                    .position(|s| out.scale.starts_with(s))
                    .unwrap_or(0);
                scale_dd.set_selected(cur_scale_idx as u32);

                let transforms = ["normal", "90", "180", "270"];
                let tf_dd = gtk::DropDown::from_strings(&["Landscape (normal)", "90°", "180°", "270°"]);
                let cur_tf_idx = transforms
                    .iter()
                    .position(|t| *t == out.transform)
                    .unwrap_or(0);
                tf_dd.set_selected(cur_tf_idx as u32);

                let mode_row = row();
                mode_row.append(&label("Resolution & refresh rate"));
                mode_row.append(&mode_dd);
                c.append(&mode_row);

                let scale_row = row();
                scale_row.append(&label("Scale"));
                scale_row.append(&scale_dd);
                c.append(&scale_row);

                let rot_row = row();
                rot_row.append(&label("Orientation"));
                rot_row.append(&tf_dd);
                c.append(&rot_row);

                let apply_row = row();
                let feedback = label("");
                feedback.add_css_class("muted");
                apply_row.append(&feedback);

                let out_name = out.name.clone();
                let mode_values: Vec<String> = out.modes.iter().map(|m| m.mode.clone()).collect();
                button(&apply_row, "Apply & Save", move || {
                    let Some(mode_arg) = mode_values.get(mode_dd.selected() as usize).cloned() else {
                        feedback.set_label("No valid mode selected.");
                        return;
                    };
                    let scale_arg = scales
                        .get(scale_dd.selected() as usize)
                        .copied()
                        .unwrap_or("1.0");
                    let tf_arg = transforms
                        .get(tf_dd.selected() as usize)
                        .copied()
                        .unwrap_or("normal");
                    let res = Command::new("wlr-randr")
                        .args([
                            "--output",
                            &out_name,
                            "--mode",
                            &mode_arg,
                            "--scale",
                            scale_arg,
                            "--transform",
                            tf_arg,
                        ])
                        .output();
                    match res {
                        Ok(o) if o.status.success() => {
                            if let Err(e) = save_display_command(&out_name, &mode_arg, scale_arg, tf_arg) {
                                feedback.set_label(&format!("Applied, but save failed: {e}"));
                            } else {
                                feedback.set_label(&format!("Applied {mode_arg} ({scale_arg}x) and saved."));
                            }
                        }
                        Ok(o) => {
                            let err = String::from_utf8_lossy(&o.stderr);
                            feedback.set_label(&format!("Failed: {}", err.trim()));
                        }
                        Err(e) => feedback.set_label(&format!("wlr-randr error: {e}")),
                    }
                });
                c.append(&apply_row);
                list.append(&c);
            }
        })
    };

    button(&header_row, "Refresh displays", {
        let refresh = refresh.clone();
        move || refresh()
    });
    refresh();
}

fn sound_page(stack: &gtk::Stack) {
    let body = page(stack, "sound", "Sound");
    let sink_status = label("Reading PipeWire output status…");
    sink_status.add_css_class("muted");
    body.append(&sink_status);

    let slider_row = row();
    slider_row.add_css_class("card");
    slider_row.append(&label("Master output volume"));
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 150.0, 1.0);
    scale.set_hexpand(true);
    scale.set_draw_value(true);
    if let Some(raw) = cmd_stdout("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
        if let Some(val) = raw
            .trim()
            .strip_prefix("Volume:")
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| s.parse::<f64>().ok())
        {
            scale.set_value((val * 100.0).round().clamp(0.0, 150.0));
        }
        sink_status.set_label(raw.trim());
    }
    scale.connect_value_changed(|s| {
        let arg = format!("{:.2}", s.value() / 100.0);
        let _ = Command::new("wpctl")
            .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &arg])
            .spawn();
    });
    slider_row.append(&scale);
    body.append(&slider_row);

    let actions = row();
    button(&actions, "Toggle Mute", || {
        let _ = Command::new("wpctl")
            .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
            .spawn();
    });
    button(&actions, "Volume Mixer popup", || {
        let _ = Command::new("gyos-shell").arg("--toggle-volume").spawn();
    });
    button(&actions, "Full Audio Mixer (pavucontrol)", || {
        let _ = Command::new("pavucontrol").spawn();
    });
    body.append(&actions);
}

fn devices_page(stack: &gtk::Stack) {
    let body = page(stack, "devices", "Devices & Hardware");
    let top = row();
    let hint = label("Live Linux hardware discovery (USB, PCI, Input, Storage)");
    hint.add_css_class("muted");
    top.append(&hint);
    body.append(&top);

    let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.append(&list);

    let populate: std::rc::Rc<dyn Fn()> = {
        let list = list.clone();
        std::rc::Rc::new(move || {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let sections = [
                (
                    "USB devices",
                    cmd_stdout("lsusb", &[]).unwrap_or_else(|| "lsusb unavailable".to_owned()),
                ),
                (
                    "PCI hardware (Graphics, Audio, Network)",
                    cmd_stdout("lspci", &[])
                        .map(|raw| {
                            raw.lines()
                                .filter(|l| {
                                    let low = l.to_ascii_lowercase();
                                    low.contains("vga")
                                        || low.contains("display")
                                        || low.contains("3d")
                                        || low.contains("audio")
                                        || low.contains("network")
                                        || low.contains("ethernet")
                                        || low.contains("nvme")
                                        || low.contains("usb controller")
                                })
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                        .unwrap_or_else(|| "lspci unavailable".to_owned()),
                ),
                (
                    "Input devices (Keyboards & Pointers)",
                    fs::read_to_string("/proc/bus/input/devices")
                        .map(|raw| {
                            raw.lines()
                                .filter_map(|l| l.strip_prefix("N: Name="))
                                .map(|n| n.trim_matches('"'))
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                        .unwrap_or_else(|_| "Unable to read /proc/bus/input/devices".to_owned()),
                ),
                (
                    "Storage drives",
                    cmd_stdout("lsblk", &["-d", "-o", "NAME,SIZE,MODEL,TRAN"])
                        .unwrap_or_else(|| "lsblk unavailable".to_owned()),
                ),
            ];
            for (title, body_text) in sections {
                let c = gtk::Box::new(gtk::Orientation::Vertical, 4);
                c.add_css_class("card");
                let h = label(title);
                h.add_css_class("section");
                c.append(&h);
                let txt = wrapped_label(if body_text.trim().is_empty() {
                    "None detected"
                } else {
                    body_text.trim()
                });
                txt.add_css_class("muted");
                txt.set_selectable(true);
                c.append(&txt);
                list.append(&c);
            }
        })
    };

    button(&top, "Scan hardware", {
        let p = populate.clone();
        move || p()
    });
    populate();
}

pub fn build(win: &Window, root: &gtk::Box, prefs: &gio::Settings, initial_page: Option<&str>) {
    toolbar(root, "Settings");
    let layout = row();
    layout.set_vexpand(true);
    root.append(&layout);
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(160);
    let nav = gtk::Box::new(gtk::Orientation::Vertical, 3);
    nav.add_css_class("places");
    let sidebar = gtk::ScrolledWindow::builder().child(&nav)
        .hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_width(true).build();
    layout.append(&sidebar);
    layout.append(&stack);

    super::network::build(&stack);
    personal(win, &stack, prefs);
    display_page(&stack);
    sound_page(&stack);
    devices_page(&stack);

    let desk = page(&stack, "desktop", "Taskbar & Desktop");
    let align_row = section(&desk, "Taskbar alignment");
    choice(&align_row, prefs, "taskbar-align", "center", "Centered");
    choice(&align_row, prefs, "taskbar-align", "left", "Left");

    let size_row = section(&desk, "Taskbar size");
    choice(&size_row, prefs, "taskbar-size", "compact", "Compact");
    choice(&size_row, prefs, "taskbar-size", "standard", "Standard");
    choice(&size_row, prefs, "taskbar-size", "large", "Large");

    switch(&desk, prefs, "Show window labels on taskbar", "taskbar-labels");
    switch(&desk, prefs, "Show desktop icons", "show-desktop-icons");
    switch(&desk, prefs, "Use a 12-hour clock", "clock-12h");

    let kb_card = card(&desk, "Keyboard layout");
    let kb_codes = ["us", "de", "ch", "at", "fr", "gb"];
    let kb_dd = gtk::DropDown::from_strings(&[
        "English (US)",
        "Deutsch (DE)",
        "Deutsch (CH)",
        "Deutsch (AT)",
        "Français (FR)",
        "English (UK)",
    ]);
    let kb_feedback = gtk::Label::new(Some(""));
    kb_feedback.add_css_class("muted");
    let cur_layout = fs::read_to_string(glib::user_config_dir().join("labwc").join("environment"))
        .ok()
        .and_then(|raw| {
            raw.lines()
                .filter_map(|l| l.strip_prefix("XKB_DEFAULT_LAYOUT="))
                .next_back()
                .map(|s| s.trim().to_owned())
        })
        .unwrap_or_else(|| "us".to_owned());
    if let Some(idx) = kb_codes.iter().position(|c| *c == cur_layout) {
        kb_dd.set_selected(idx as u32);
    }
    kb_card.append(&kb_dd);
    kb_card.append(&kb_feedback);
    button(&kb_card, "Apply layout", move || {
        let code = kb_codes.get(kb_dd.selected() as usize).copied().unwrap_or("us");
        match Command::new("gyos").args(["keyboard", code]).status() {
            Ok(st) if st.success() => kb_feedback.set_label(&format!("Active: {code}")),
            _ => kb_feedback.set_label("Failed to apply layout"),
        }
    });

    let prefs_pin = prefs.clone();
    button(&card(&desk, "Pinned taskbar apps"), "Reset defaults", move || {
        prefs_pin.reset("pinned-apps");
    });

    let access = page(&stack, "access", "Accessibility");
    switch(&access, prefs, "High contrast", "high-contrast");
    switch(&access, prefs, "Larger text (120%)", "large-text");
    switch(&access, prefs, "Reduce motion", "reduce-motion");
    let hint = gtk::Label::builder()
        .label("High contrast overrides the accent color. Use Tab and Shift+Tab to move between controls and Space to activate them.")
        .xalign(0.)
        .wrap(true)
        .build();
    hint.add_css_class("muted");
    access.append(&hint);

    let apps = page(&stack, "apps", "Applications");
    switch(&apps, prefs, "Files   /   Show hidden files", "hidden-files");
    switch(&apps, prefs, "Text Editor   /   Wrap long lines", "wrap-lines");
    button(&card(&apps, "File Manager (Thunar)"), "Open Files", || {
        let _ = Command::new("thunar").spawn();
    });
    button(&card(&apps, "Terminal (xfce4-terminal)"), "Open Terminal", || {
        let _ = Command::new("xfce4-terminal").spawn();
    });
    button(&card(&apps, "Text Editor (Mousepad)"), "Open Editor", || {
        let _ = Command::new("mousepad").spawn();
    });

    let system = page(&stack, "system", "System");
    for (name, flag) in [
        ("Volume mixer", "--toggle-volume"),
        ("Quick settings", "--toggle-controls"),
        ("Notifications and Do not disturb", "--toggle-notifications"),
    ] {
        button(&card(&system, name), "Open", move || {
            if let Err(e) = gio::Subprocess::newv(
                &["gyos-shell".as_ref(), flag.as_ref()],
                gio::SubprocessFlags::NONE,
            ) {
                eprintln!("{e}");
            }
        });
    }
    button(
        &card(&system, "Performance and storage"),
        "System Monitor",
        || {
            let _ = spawn("monitor", None);
        },
    );
    button(
        &card(&system, "Applications and repositories"),
        "Software",
        || {
            let _ = spawn("software", None);
        },
    );
    button(
        &card(&system, "System and security updates"),
        "Software Updater",
        || {
            let _ = spawn("updates", None);
        },
    );

    let about = page(&stack, "about", "About");
    for (k, v) in [
        ("Operating system", format!("GYos {}", env!("CARGO_PKG_VERSION"))),
        (
            "Kernel",
            fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default(),
        ),
        ("Architecture", std::env::consts::ARCH.to_owned()),
        ("User", glib::user_name().to_string_lossy().into_owned()),
        (
            "Session",
            std::env::var("XDG_SESSION_TYPE").unwrap_or_default(),
        ),
    ] {
        card(&about, k).append(&gtk::Label::new(Some(v.trim())));
    }

    stack.set_visible_child_name("system");
    if let Some(target) = initial_page
        && stack.child_by_name(target).is_some()
    {
        stack.set_visible_child_name(target);
    }
    let search = gtk::SearchEntry::builder().placeholder_text("Find a setting").build();
    nav.append(&search);
    let mut group: Option<gtk::ToggleButton> = None;
    let mut links = Vec::new();
    for (id, icon) in [
        ("system","computer-symbolic"), ("network","network-wireless-symbolic"),
        ("display","video-display-symbolic"), ("sound","audio-volume-high-symbolic"),
        ("devices","input-keyboard-symbolic"), ("personal","preferences-desktop-wallpaper-symbolic"),
        ("desktop","view-grid-symbolic"), ("apps","application-x-executable-symbolic"),
        ("access","preferences-desktop-accessibility-symbolic"), ("about","help-about-symbolic"),
    ] {
        let Some(child) = stack.child_by_name(id) else { continue };
        let title = stack.page(&child).title().unwrap_or_default();
        let link = gtk::ToggleButton::new();
        link.set_group(group.as_ref());
        if group.is_none() {group=Some(link.clone());}
        let line = row();
        line.append(&gtk::Image::from_icon_name(icon));
        line.append(&gtk::Label::builder().label(title.as_str()).xalign(0.).hexpand(true).build());
        link.set_child(Some(&line));
        link.set_active(stack.visible_child_name().as_deref()==Some(id));
        let target = stack.clone();
        link.connect_toggled(move |b| if b.is_active(){target.set_visible_child_name(id)});
        nav.append(&link);
        let terms = if id=="network" { "dns adapter ethernet gateway wi-fi ip dhcp" } else { "" };
        links.push((link,format!("{title} {terms}").to_lowercase()));
    }
    search.connect_search_changed(move |s| {
        let needle=s.text().trim().to_lowercase();
        for (link,terms) in &links {link.set_visible(terms.contains(&needle));}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wlr_randr_output() {
        let sample = "\
Virtual-1 \"Red Hat, Inc. QEMU Monitor\"
  Enabled: yes
  Modes:
    1280x800 px, 74.998001 Hz (preferred, current)
    1920x1080 px, 60.000000 Hz
  Position: 0,0
  Transform: normal
  Scale: 1.000000
";
        let outs = parse_wlr_randr(sample);
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].name, "Virtual-1");
        assert!(outs[0].enabled);
        assert_eq!(outs[0].modes.len(), 2);
        assert_eq!(outs[0].modes[0].mode, "1280x800@74.998001Hz");
        assert!(outs[0].modes[0].current);
        assert_eq!(outs[0].modes[1].mode, "1920x1080@60.000000Hz");
        assert_eq!(outs[0].transform, "normal");
    }
}
