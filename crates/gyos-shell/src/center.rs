use crate::launcher::Launcher;
use gtk::{gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::process::Command;

#[derive(Clone)]
pub struct Panels {
    start: Launcher,
    volume: gtk::ApplicationWindow,
    controls: gtk::ApplicationWindow,
    calendar: gtk::ApplicationWindow,
    pub clock: gtk::Button,
}

impl Panels {
    pub fn new(
        app: &gtk::Application,
        bar: &gtk::Box,
        clock: &gtk::Label,
        margin: i32,
        prefs: &gio::Settings,
    ) -> Self {
        let background = gtk::ApplicationWindow::builder()
            .application(app)
            .decorated(false)
            .build();
        background.init_layer_shell();
        background.set_layer(Layer::Background);
        background.set_namespace(Some("gyos-background"));
        background.set_exclusive_zone(-1);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            background.set_anchor(edge, true);
        }
        gyos_shell::wallpaper::bind(&background, prefs);
        background.present();

        crate::desktop::bind_desktop(app, prefs);

        let volume = crate::audio::build_mixer(app, margin, prefs);
        let (controls, body) = popup(app, "Quick settings", margin, prefs);
        settings(&controls, &body, prefs);
        let (calendar, body) = popup(app, "Calendar", margin, prefs);
        let dates = gtk::Calendar::new();
        body.append(&dates);
        calendar.connect_show(move |_| {
            if let Ok(now) = glib::DateTime::now_local() {
                dates.select_day(&now);
            }
        });
        let clock = gtk::Button::builder()
            .child(clock)
            .tooltip_text("Calendar (Super+C)")
            .build();
        let panels = Self {
            start: Launcher::new(app, margin, prefs),
            volume,
            controls,
            calendar,
            clock,
        };
        let network = gtk::Button::builder()
            .icon_name("network-wired-symbolic")
            .tooltip_text("Network & internet")
            .build();
        let menus = panels.clone();
        network.connect_clicked(move |_| {
            menus.toggle("network");
            let _ = Command::new("gyos-apps").args(["settings","network"]).spawn();
        });
        bar.append(&network);
        for (icon, tip, action) in [
            (
                "audio-volume-high-symbolic",
                "Volume mixer (Super+V)",
                "toggle-volume",
            ),
            (
                "preferences-system-symbolic",
                "Quick settings (Super+A)",
                "toggle-controls",
            ),
            (
                "preferences-system-notifications-symbolic",
                "Notifications (Super+N)",
                "toggle-notifications",
            ),
        ] {
            let button = gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(tip)
                .build();
            button.update_property(&[gtk::accessible::Property::Label(tip)]);
            button.connect_clicked({
                let panels = panels.clone();
                move |_| panels.toggle(action)
            });
            bar.append(&button);
        }
        let cal = panels.calendar.clone();
        let controls = panels.controls.clone();
        let volume = panels.volume.clone();
        let start = panels.start.clone();
        panels.clock.connect_clicked(move |_| {
            start.hide();
            volume.hide();
            controls.hide();
            notifications("-cp");
            toggle_window(&cal);
        });
        panels
    }

    pub fn toggle(&self, action: &str) {
        if action != "toggle-launcher" {
            self.start.hide();
        }
        if action != "toggle-volume" {
            self.volume.hide();
        }
        if action != "toggle-controls" {
            self.controls.hide();
        }
        if action != "toggle-calendar" {
            self.calendar.hide();
        }
        if action != "toggle-notifications" {
            notifications("-cp");
        }
        match action {
            "toggle-launcher" => self.start.toggle(),
            "toggle-volume" => toggle_window(&self.volume),
            "toggle-controls" => toggle_window(&self.controls),
            "toggle-calendar" => toggle_window(&self.calendar),
            "toggle-notifications" => notifications("-t"),
            _ => {}
        }
    }
}

fn toggle_window(window: &gtk::ApplicationWindow) {
    if window.is_visible() {
        window.hide()
    } else {
        window.present()
    }
}

fn notifications(flag: &str) {
    if let Err(error) = gio::Subprocess::newv(
        &["swaync-client".as_ref(), flag.as_ref()],
        gio::SubprocessFlags::NONE,
    ) {
        eprintln!("Notification center: {error}");
    }
}

fn popup(app: &gtk::Application, title: &str, margin: i32, prefs: &gio::Settings) -> (gtk::ApplicationWindow, gtk::Box) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .decorated(false)
        .title(title)
        .default_width(354)
        .hide_on_close(true)
        .build();
    window.init_layer_shell();
    window.set_namespace(Some("gyos-panel"));
    window.add_css_class("panel-window");
    window.set_layer(Layer::Overlay);
    window.set_exclusive_zone(-1);
    window.set_anchor(Edge::Right, true);
    window.set_anchor(Edge::Bottom, true);
    window.set_margin(Edge::Right, 12);
    window.set_margin(Edge::Bottom, margin);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("panel");
    window.set_child(Some(&gyos_shell::wallpaper::glass(&body, prefs)));
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let label = gtk::Label::builder()
        .label(title)
        .xalign(0.)
        .hexpand(true)
        .build();
    label.add_css_class("heading");
    header.append(&label);
    let close = gtk::Button::builder()
        .icon_name("window-close-symbolic")
        .tooltip_text("Close (Esc)")
        .build();
    let weak = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            window.hide();
        }
    });
    header.append(&close);
    body.append(&header);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            if let Some(window) = weak.upgrade() {
                window.hide();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
    (window, body)
}

fn output(args: &[&str]) -> Option<String> {
    let out = Command::new("timeout").arg("4").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn volume_label(value: &str) -> Option<String> {
    let n = value
        .strip_prefix("Volume: ")?
        .split_whitespace()
        .next()?
        .parse::<f32>()
        .ok()?;
    Some(format!(
        "Volume  {:.0}%{}",
        100. * n,
        if value.contains("[MUTED]") {
            " · Muted"
        } else {
            ""
        }
    ))
}

fn settings(window: &gtk::ApplicationWindow, body: &gtk::Box, prefs: &gio::Settings) {
    let network = gtk::Label::builder()
        .xalign(0.)
        .selectable(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(36)
        .build();
    let audio = gtk::Label::builder().xalign(0.).build();
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let dnd = gtk::Button::with_label("Do not disturb");
    let adapter = gtk::Button::new();
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    line.append(&gtk::Image::from_icon_name("network-wired-symbolic"));
    network.set_selectable(false);
    network.set_hexpand(true);
    line.append(&network);
    line.append(&gtk::Image::from_icon_name("go-next-symbolic"));
    adapter.set_child(Some(&line));
    adapter.set_tooltip_text(Some("Network & internet"));
    let weak = window.downgrade();
    adapter.connect_clicked(move |_| {
        if Command::new("gyos-apps").args(["settings", "network"]).spawn().is_ok()
            && let Some(win) = weak.upgrade() { win.hide(); }
    });
    body.append(&adapter);
    body.append(&audio);
    body.append(&buttons);
    body.append(&dnd);
    let refresh = std::rc::Rc::new({
        let buttons = buttons.downgrade();
        let dnd = dnd.downgrade();
        move |action: Vec<&'static str>| {
            let Some(buttons) = buttons.upgrade() else {
                return;
            };
            let Some(dnd) = dnd.upgrade() else { return };
            buttons.set_sensitive(false);
            dnd.set_sensitive(false);
            let audio = audio.clone();
            let network = network.clone();
            glib::spawn_future_local(async move {
                let Ok((ip, volume, quiet, success)) = gio::spawn_blocking(move || {
                    let ok = action.is_empty() || output(&action).is_some();
                    (
                        output(&["hostname", "-I"]),
                        output(&["wpctl", "get-volume", "@DEFAULT_AUDIO_SINK@"]),
                        output(&["swaync-client", "-D"]),
                        ok,
                    )
                })
                .await
                else {
                    return;
                };
                let addr = ip
                    .as_deref()
                    .and_then(|v| v.split_whitespace().next())
                    .unwrap_or("No address");
                network.set_label(&format!("Network   {addr}"));
                let vol = volume.as_deref().and_then(volume_label);
                audio.set_label(vol.as_deref().unwrap_or("No audio output"));
                buttons.set_sensitive(vol.is_some());
                dnd.set_label(match quiet.as_deref() {
                    Some("true") => "Do not disturb · On",
                    Some("false") => "Do not disturb · Off",
                    _ => "Notifications unavailable",
                });
                dnd.set_sensitive(matches!(quiet.as_deref(), Some("true" | "false")));
                if !success {
                    network.set_label("Could not apply the requested change");
                }
            });
        }
    });
    for (name, args) in [
        (
            "− 5%",
            vec!["wpctl", "set-volume", "@DEFAULT_AUDIO_SINK@", "5%-"],
        ),
        (
            "Mute",
            vec!["wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"],
        ),
        (
            "+ 5%",
            vec![
                "wpctl",
                "set-volume",
                "-l",
                "1.0",
                "@DEFAULT_AUDIO_SINK@",
                "5%+",
            ],
        ),
    ] {
        let button = gtk::Button::with_label(name);
        button.set_hexpand(true);
        let refresh = refresh.clone();
        button.connect_clicked(move |_| refresh(args.clone()));
        buttons.append(&button);
    }
    dnd.connect_clicked({
        let refresh = refresh.clone();
        move |_| refresh(vec!["swaync-client", "-d"])
    });
    window.connect_show(move |_| refresh(vec![]));
    body.append(
        &gtk::Label::builder()
            .label("Desktop background")
            .xalign(0.)
            .build(),
    );
    let wall_grid = gtk::FlowBox::new();
    wall_grid.set_selection_mode(gtk::SelectionMode::None);
    wall_grid.set_max_children_per_line(3);
    wall_grid.set_column_spacing(6);
    wall_grid.set_row_spacing(6);
    wall_grid.set_homogeneous(true);
    for (label, class) in gyos_shell::wallpaper::SCENES {
        let b = gtk::Button::with_label(label);
        b.add_css_class(class);
        let prefs = prefs.clone();
        b.connect_clicked(move |_| {
            let _ = prefs.set_string("background", class);
            prefs.reset("wallpaper");
        });
        wall_grid.insert(&b, -1);
    }
    body.append(&wall_grid);

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let disp = gtk::Button::with_label("Display settings");
    disp.set_hexpand(true);
    let weak_d = window.downgrade();
    disp.connect_clicked(move |_| {
        if let Some(window) = weak_d.upgrade() {
            window.hide();
        }
        if let Err(e) = gio::Subprocess::newv(
            &["gyos-apps".as_ref(), "settings".as_ref(), "display".as_ref()],
            gio::SubprocessFlags::NONE,
        ) {
            eprintln!("Settings: {e}");
        }
    });
    actions.append(&disp);

    let all = gtk::Button::with_label("All settings");
    all.set_hexpand(true);
    let weak = window.downgrade();
    all.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            window.hide();
        }
        if let Err(e) = gio::Subprocess::newv(
            &["gyos-apps".as_ref(), "settings".as_ref()],
            gio::SubprocessFlags::NONE,
        ) {
            eprintln!("Settings: {e}");
        }
    });
    actions.append(&all);
    body.append(&actions);
}

#[cfg(test)]
mod tests {
    #[test]
    fn wireplumber_output() {
        assert_eq!(
            super::volume_label("Volume: 0.42 [MUTED]").as_deref(),
            Some("Volume  42% · Muted")
        );
        assert_eq!(
            super::volume_label("Volume: 1.00").as_deref(),
            Some("Volume  100%")
        );
        assert!(super::volume_label("unavailable").is_none());
    }
}
