mod audio;
mod center;
mod desktop;
mod launcher;
mod taskbar;
mod tray;

use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::{cell::OnceCell, process::Command, process::ExitCode, rc::Rc};

fn bar_height(prefs: &gio::Settings) -> i32 {
    taskbar::icon_size(prefs) + 24
}

fn main() -> ExitCode {
    let app = gtk::Application::builder()
        .application_id("org.gyos.Shell")
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    app.add_main_option(
        "toggle-launcher",
        glib::Char::from(0u8),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        "Open or close Start",
        None,
    );

    for (name, description) in [
        ("toggle-volume", "Open or close volume mixer"),
        ("toggle-controls", "Open or close quick settings"),
        ("toggle-calendar", "Open or close the calendar"),
        ("toggle-notifications", "Open or close notifications"),
    ] {
        app.add_main_option(
            name,
            glib::Char::from(0u8),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            description,
            None,
        );
    }
    let launcher = Rc::new(OnceCell::new());
    app.connect_activate({
        let launcher = Rc::clone(&launcher);
        move |app| {
            if launcher.get().is_none() {
                match desktop(app) {
                    Ok(menu) => {
                        let _ = launcher.set(menu);
                    }
                    Err(error) => {
                        eprintln!("GYos Shell: {error}");
                        app.quit();
                    }
                }
            }
        }
    });
    app.connect_command_line(move |app, command| {
        app.activate();
        let Some(menu) = launcher.get() else {
            return glib::ExitCode::FAILURE;
        };
        for action in [
            "toggle-launcher",
            "toggle-volume",
            "toggle-controls",
            "toggle-calendar",
            "toggle-notifications",
        ] {
            if command.options_dict().contains(action) {
                menu.toggle(action);
                break;
            }
        }
        glib::ExitCode::SUCCESS
    });
    app.run().into()
}

fn spawn_detached(program: &str, args: &[&str]) {
    if let Err(e) = Command::new(program).args(args).spawn() {
        eprintln!("Failed to run {program}: {e}");
    }
}

fn show_taskbar_menu(anchor: &impl IsA<gtk::Widget>, x: f64, y: f64) {
    let pop = gtk::Popover::builder()
        .has_arrow(false)
        .autohide(true)
        .build();
    pop.set_parent(anchor);
    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));

    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 4);
    box_.set_margin_top(4);
    box_.set_margin_bottom(4);
    box_.set_margin_start(4);
    box_.set_margin_end(4);

    let actions: &[(&str, &str, &[&str])] = &[
        ("Taskbar settings", "gyos-apps", &["settings", "desktop"]),
        ("Display settings", "gyos-apps", &["settings", "display"]),
        ("System Monitor", "gyos-apps", &["monitor"]),
        ("Open Terminal", "xfce4-terminal", &[]),
    ];
    for &(label, prog, args) in actions {
        let btn = gtk::Button::with_label(label);
        let p = pop.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(pop) = p.upgrade() {
                pop.popdown();
            }
            spawn_detached(prog, args);
        });
        box_.append(&btn);
    }

    pop.set_child(Some(&box_));
    pop.connect_closed(|p| p.unparent());
    pop.popup();
}

fn desktop(app: &gtk::Application) -> Result<center::Panels, Box<dyn std::error::Error>> {
    if !gtk4_layer_shell::is_supported() {
        return Err("The Wayland compositor does not support Layer Shell.".into());
    }

    let preferences = gio::Settings::new("org.gyos.Desktop");
    let height = bar_height(&preferences);

    let panel = gtk::ApplicationWindow::builder()
        .application(app)
        .title("GYos Taskbar")
        .decorated(false)
        .default_height(height)
        .build();
    panel.init_layer_shell();
    panel.set_namespace(Some("gyos-taskbar"));
    panel.set_layer(Layer::Top);
    panel.set_keyboard_mode(KeyboardMode::None);
    for edge in [Edge::Left, Edge::Right, Edge::Bottom] {
        panel.set_anchor(edge, true);
    }
    panel.auto_exclusive_zone_enable();
    panel.add_css_class("panel-window");
    gyos_shell::install(&panel, &preferences, include_str!("shell.css"), true);

    let (bar, tasks, right_group, start, clock) = taskbar_widgets(&preferences);
    tray::attach(&right_group);
    let menu = center::Panels::new(app, &right_group, &clock, height + 12, &preferences);
    right_group.append(&menu.clock);
    panel.set_child(Some(&bar));

    let panel_weak = panel.downgrade();
    preferences.connect_changed(Some("taskbar-size"), move |p, _| {
        if let Some(win) = panel_weak.upgrade() {
            win.set_default_height(bar_height(p));
        }
    });

    let rmb = gtk::GestureClick::builder().button(3).build();
    let bar_weak = bar.downgrade();
    rmb.connect_pressed(move |_, _, x, y| {
        if let Some(widget) = bar_weak.upgrade() {
            show_taskbar_menu(&widget, x, y);
        }
    });
    bar.add_controller(rmb);

    taskbar::connect(&tasks, &preferences);
    start.connect_clicked({
        let menu = menu.clone();
        move |_| menu.toggle("toggle-launcher")
    });
    panel.present();
    Ok(menu)
}

fn update_clock(label: &gtk::Label, prefs: &gio::Settings) {
    if let Ok(now) = glib::DateTime::now_local() {
        if let Ok(time) = now.format(if prefs.boolean("clock-12h") {
            "%I:%M %p"
        } else {
            "%H:%M"
        }) {
            label.set_label(&time);
        }
        if let Ok(date) = now.format("%A, %d %B %Y") {
            label.set_tooltip_text(Some(&date));
        }
    }
}

fn taskbar_widgets(preferences: &gio::Settings) -> (gtk::CenterBox, gtk::Box, gtk::Box, gtk::Button, gtk::Label) {
    let bar = gtk::CenterBox::new();
    bar.add_css_class("taskbar");

    let start_icon = gtk::Image::from_icon_name("org.gyos.logo");
    start_icon.set_pixel_size(taskbar::icon_size(preferences));
    preferences.connect_changed(Some("taskbar-size"), {
        let icon = start_icon.clone();
        move |p, _| icon.set_pixel_size(taskbar::icon_size(p))
    });
    let start = gtk::Button::builder()
        .child(&start_icon)
        .tooltip_text("Open Start (Super)")
        .build();
    start.update_property(&[gtk::accessible::Property::Label("Start")]);
    start.add_css_class("start");

    let tasks = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    tasks.set_height_request(taskbar::icon_size(preferences) + 10);
    preferences.connect_changed(Some("taskbar-size"), {
        let tasks = tasks.clone();
        move |p, _| tasks.set_height_request(taskbar::icon_size(p) + 10)
    });
    let task_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .max_content_width(720)
        .child(&tasks)
        .build();

    let center_group = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    center_group.append(&start);
    center_group.append(&task_scroll);

    let right_group = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    right_group.set_margin_start(10);
    right_group.set_height_request(taskbar::icon_size(preferences) + 16);
    preferences.connect_changed(Some("taskbar-size"), {
        let tray = right_group.clone();
        move |p, _| tray.set_height_request(taskbar::icon_size(p) + 16)
    });
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    let adjustment = task_scroll.hadjustment();
    wheel.connect_scroll(move |_, _, dy| {
        adjustment.set_value(adjustment.value() + dy * 64.);
        glib::Propagation::Stop
    });
    task_scroll.add_controller(wheel);
    for group in [&center_group, &right_group] {
        group.add_css_class("dock");
        group.set_valign(gtk::Align::Center);
    }

    let sync_align = {
        let bar = bar.clone();
        let center_group = center_group.clone();

        move |p: &gio::Settings| {
            bar.set_start_widget(None::<&gtk::Widget>);
            bar.set_center_widget(None::<&gtk::Widget>);
            if p.string("taskbar-align") == "left" {
                bar.set_start_widget(Some(&center_group));
            } else {
                bar.set_center_widget(Some(&center_group));
            }
        }
    };
    sync_align(preferences);
    preferences.connect_changed(Some("taskbar-align"), move |p, _| sync_align(p));

    let clock = gtk::Label::new(None);
    clock.add_css_class("clock");
    preferences.connect_changed(Some("clock-12h"), {
        let clock = clock.clone();
        move |prefs, _| update_clock(&clock, prefs)
    });
    update_clock(&clock, preferences);
    glib::timeout_add_seconds_local(10, {
        let clock = clock.downgrade();
        let prefs = preferences.clone();
        move || {
            let Some(clock) = clock.upgrade() else {
                return glib::ControlFlow::Break;
            };
            update_clock(&clock, &prefs);
            glib::ControlFlow::Continue
        }
    });

    bar.set_end_widget(Some(&right_group));
    (bar, tasks, right_group, start, clock)
}
