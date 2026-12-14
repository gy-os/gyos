mod activity;
mod documents;
mod files;
mod monitor;
mod network;
mod pkg;
mod settings;
mod software;
mod updates;
#[cfg(test)]
mod preview;

use gtk::{gio, glib, prelude::*};
use std::path::{Path, PathBuf};
type Window = gtk::ApplicationWindow;

fn main() -> glib::ExitCode {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next().unwrap_or_default();
    let mode = mode.to_string_lossy().to_string();
    let file = args.next().map(PathBuf::from);
    let title = match mode.as_str() {
        "settings" => "Settings",
        "files" => "GYos Files",
        "editor" => "Text Editor",
        "photos" => "Image Viewer",
        "monitor" => "System Monitor",
        "software" => "Software",
        "updates" => "Software Updater",
        _ => {
            eprintln!("Usage: gyos-apps settings|files|editor|photos|monitor|software|updates [FILE]");
            return glib::ExitCode::FAILURE;
        }
    };
    let app = gtk::Application::builder()
        .application_id(format!("org.gyos.{}", if mode=="files" {"browser"} else {&mode}))
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        let win = Window::builder()
            .application(app)
            .title(title)
            .icon_name(format!("org.gyos.{mode}"))
            .default_width(match mode.as_str() {
                "software" => 900,
                "settings" => 940,
                "updates" => 820,
                _ => 800,
            })
            .default_height(match mode.as_str() {
                "software" => 620,
                "settings" => 600,
                "updates" => 580,
                _ => 530,
            })
            .build();
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("workspace");
        win.set_child(Some(&root));
        let prefs = gio::Settings::new("org.gyos.Desktop");
        gyos_shell::install(&win, &prefs, include_str!("apps.css"), false);
        match mode.as_str() {
            "settings" => settings::build(&win, &root, &prefs, file.as_deref().and_then(|p| p.to_str())),
            "files" => files::build(&win, &root, &prefs, file.clone()),
            "editor" => documents::editor(&win, &root, &prefs, file.clone()),
            "photos" => documents::viewer(&win, &root, file.clone()),
            "monitor" => monitor::build(&root),
            "software" => software::build(&win, &root, file.clone()),
            "updates" => updates::build(&root),
            _ => unreachable!(),
        }
        win.present();
    });
    app.run_with_args(&["gyos-apps"])
}

fn row() -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, 8)
}
fn label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build()
}
fn wrapped_label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.)
        .hexpand(true)
        .wrap(true)
        .build()
}
fn toolbar(root: &gtk::Box, name: &str) -> gtk::Box {
    let bar = row();
    bar.add_css_class("toolbar");
    let title = label(name);
    title.add_css_class("title");
    bar.append(&title);
    root.append(&bar);
    bar
}
fn status(root: &gtk::Box) -> gtk::Label {
    let status = label("");
    status.add_css_class("status");
    root.append(&status);
    status
}
fn button(bar: &gtk::Box, text: &str, action: impl Fn() + 'static) {
    let b = gtk::Button::with_label(text);
    b.connect_clicked(move |_| action());
    bar.append(&b);
}
fn scroll(root: &gtk::Box, child: &impl IsA<gtk::Widget>) {
    let s = gtk::ScrolledWindow::builder()
        .child(child)
        .vexpand(true)
        .hexpand(true)
        .build();
    root.append(&s);
}
fn shortcut(win: &Window, name: &str, keys: &[&str], action: impl Fn() + 'static) {
    let a = gio::SimpleAction::new(name, None);
    a.connect_activate(move |_, _| action());
    win.add_action(&a);
    win.application()
        .unwrap()
        .set_accels_for_action(&format!("win.{name}"), keys);
}
fn spawn(mode: &str, file: Option<&Path>) -> Result<(), glib::Error> {
    let mut args = vec![std::ffi::OsStr::new("gyos-apps"), mode.as_ref()];
    if let Some(path) = file {
        args.push(path.as_os_str());
    }
    gio::Subprocess::newv(&args, gio::SubprocessFlags::NONE).map(|_| ())
}
fn page(stack: &gtk::Stack, id: &str, title: &str) -> gtk::Box {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("page");
    let heading = label(title);
    heading.add_css_class("heading");
    body.append(&heading);
    let s = gtk::ScrolledWindow::builder()
        .child(&body)
        .vexpand(true)
        .hexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    stack.add_titled(&s, Some(id), title);
    body
}
