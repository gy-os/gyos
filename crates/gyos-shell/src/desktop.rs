use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn desktop_dir() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Desktop)
        .unwrap_or_else(|| glib::home_dir().join("Desktop"))
}

fn create_unique_entry(dir: &Path, base: &str, ext: &str, folder: bool) {
    let _ = fs::create_dir_all(dir);
    for idx in 0..100 {
        let name = if idx == 0 {
            format!("{base}{ext}")
        } else {
            format!("{base} {}{ext}", idx + 1)
        };
        let path = dir.join(&name);
        if !path.exists() {
            if folder {
                let _ = fs::create_dir(&path);
            } else {
                let _ = fs::write(&path, "");
            }
            break;
        }
    }
}

type MenuAction<'a> = (&'a str, Box<dyn Fn()>);

fn show_menu(anchor: &impl IsA<gtk::Widget>, x: f64, y: f64, actions: Vec<MenuAction<'_>>) {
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
    for (title, cb) in actions {
        let btn = gtk::Button::with_label(title);
        let p = pop.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(pop) = p.upgrade() {
                pop.popdown();
            }
            cb();
        });
        box_.append(&btn);
    }
    pop.set_child(Some(&box_));
    pop.connect_closed(|p| p.unparent());
    pop.popup();
}

pub fn bind_desktop(app: &gtk::Application, prefs: &gio::Settings) {
    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .decorated(false)
        .build();
    win.init_layer_shell();
    win.set_layer(Layer::Bottom);
    win.set_namespace(Some("gyos-desktop-icons"));
    win.add_css_class("panel-window");
    win.set_exclusive_zone(-1);
    win.set_keyboard_mode(KeyboardMode::None);
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        win.set_anchor(edge, true);
    }

    let canvas = gtk::Box::new(gtk::Orientation::Vertical, 0);
    canvas.set_hexpand(true);
    canvas.set_vexpand(true);
    canvas.set_margin_top(20);
    canvas.set_margin_start(20);
    canvas.set_margin_end(20);
    canvas.set_margin_bottom(20);

    let flow = gtk::FlowBox::new();
    flow.set_orientation(gtk::Orientation::Vertical);
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_column_spacing(14);
    flow.set_row_spacing(14);
    flow.set_max_children_per_line(8);
    flow.set_halign(gtk::Align::Start);
    flow.set_valign(gtk::Align::Start);
    canvas.append(&flow);
    win.set_child(Some(&canvas));

    let populate: Rc<dyn Fn()> = {
        let flow = flow.clone();
        let prefs = prefs.clone();
        Rc::new(move || {
            while let Some(child) = flow.first_child() {
                flow.remove(&child);
            }
            if !prefs.boolean("show-desktop-icons") {
                return;
            }
            if let Some(installer) = gio::DesktopAppInfo::new("org.gyos.installer.desktop") {
                let icon = installer
                    .icon()
                    .map(|g| gtk::Image::from_gicon(&g))
                    .unwrap_or_else(|| gtk::Image::from_icon_name("org.gyos.installer"));
                let btn = make_tile(&installer.display_name(), icon, "Install GYos onto this computer");
                btn.connect_clicked(move |b| {
                    let ctx = b.display().app_launch_context();
                    let _ = installer.launch(&[], Some(&ctx));
                });
                flow.insert(&btn, -1);
            }

            let dir = desktop_dir();
            let _ = fs::create_dir_all(&dir);
            let Ok(read_dir) = fs::read_dir(&dir) else {
                return;
            };
            let mut paths: Vec<PathBuf> = read_dir.flatten().map(|e| e.path()).collect();
            paths.sort();

            for path in paths {
                let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if fname.starts_with('.') {
                    continue;
                }
                if path.extension().and_then(|s| s.to_str()) == Some("desktop") {
                    if let Some(info) = gio::DesktopAppInfo::from_filename(&path) {
                        let icon = info
                            .icon()
                            .map(|g| gtk::Image::from_gicon(&g))
                            .unwrap_or_else(|| gtk::Image::from_icon_name("application-x-executable"));
                        let label_name = info.display_name().to_string();
                        let btn = make_tile(&label_name, icon, &label_name);
                        let launch_info = info.clone();
                        btn.connect_clicked(move |b| {
                            let ctx = b.display().app_launch_context();
                            let _ = launch_info.launch(&[], Some(&ctx));
                        });
                        attach_tile_context(&btn, path.clone(), info, dir.clone());
                        flow.insert(&btn, -1);
                    }
                    continue;
                }

                let is_dir = path.is_dir();
                let icon_name = if is_dir { "folder" } else { "text-x-generic" };
                let btn = make_tile(fname, gtk::Image::from_icon_name(icon_name), fname);
                let p_open = path.clone();
                btn.connect_clicked(move |_| {
                    open_path(&p_open);
                });
                let p_ctx = path.clone();
                let dir_ctx = dir.clone();
                let rmb = gtk::GestureClick::builder().button(3).build();
                let btn_weak = btn.downgrade();
                rmb.connect_pressed(move |g, _, x, y| {
                    g.set_state(gtk::EventSequenceState::Claimed);
                    let Some(w) = btn_weak.upgrade() else { return };
                    let p1 = p_ctx.clone();
                    let p2 = p_ctx.clone();
                    let _d = dir_ctx.clone();
                    show_menu(
                        &w,
                        x,
                        y,
                        vec![
                            ("Open", Box::new(move || open_path(&p1))),
                            (
                                "Delete",
                                Box::new(move || {
                                    if p2.is_dir() {
                                        let _ = fs::remove_dir_all(&p2);
                                    } else {
                                        let _ = fs::remove_file(&p2);
                                    }
                                }),
                            ),
                        ],
                    );
                });
                btn.add_controller(rmb);
                flow.insert(&btn, -1);
            }
        })
    };

    // Empty desktop right-click menu
    let bg_rmb = gtk::GestureClick::builder().button(3).build();
    let canvas_weak = canvas.downgrade();
    let refresh_cb = populate.clone();
    bg_rmb.connect_pressed(move |_, _, x, y| {
        let Some(w) = canvas_weak.upgrade() else { return };
        let dir1 = desktop_dir();
        let dir2 = dir1.clone();
        let dir3 = dir1.clone();
        let r1 = refresh_cb.clone();
        let r2 = refresh_cb.clone();
        let r3 = refresh_cb.clone();
        show_menu(
            &w,
            x,
            y,
            vec![
                (
                    "New Folder",
                    Box::new(move || {
                        create_unique_entry(&dir1, "New Folder", "", true);
                        r1();
                    }),
                ),
                (
                    "New Text File",
                    Box::new(move || {
                        create_unique_entry(&dir2, "New Document", ".txt", false);
                        r2();
                    }),
                ),
                (
                    "Open Terminal Here",
                    Box::new(move || {
                        let _ = gio::Subprocess::newv(
                            &[
                                "xfce4-terminal".as_ref(),
                                "--working-directory".as_ref(),
                                dir3.as_os_str(),
                            ],
                            gio::SubprocessFlags::NONE,
                        );
                    }),
                ),
                (
                    "Display Settings",
                    Box::new(|| {
                        let _ = gio::Subprocess::newv(
                            &["gyos-apps".as_ref(), "settings".as_ref(), "display".as_ref()],
                            gio::SubprocessFlags::NONE,
                        );
                    }),
                ),
                (
                    "Personalize",
                    Box::new(|| {
                        let _ = gio::Subprocess::newv(
                            &[
                                "gyos-apps".as_ref(),
                                "settings".as_ref(),
                                "personalization".as_ref(),
                            ],
                            gio::SubprocessFlags::NONE,
                        );
                    }),
                ),
                ("Refresh Desktop", Box::new(move || r3())),
            ],
        );
    });
    canvas.add_controller(bg_rmb);

    let gdir = gio::File::for_path(desktop_dir());
    if let Ok(monitor) = gdir.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    {
        let p = populate.clone();
        monitor.connect_changed(move |_, _, _, _| p());
        win.connect_destroy(move |_| {
            let _ = &monitor;
        });
    }
    prefs.connect_changed(Some("show-desktop-icons"), {
        let p = populate.clone();
        move |_, _| p()
    });

    populate();
    win.present();
}

fn make_tile(title: &str, icon: gtk::Image, tip: &str) -> gtk::Button {
    icon.set_pixel_size(44);
    let caption = gtk::Label::builder()
        .label(title)
        .justify(gtk::Justification::Center)
        .max_width_chars(12)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_halign(gtk::Align::Center);
    content.append(&icon);
    content.append(&caption);
    let btn = gtk::Button::builder()
        .child(&content)
        .tooltip_text(tip)
        .build();
    btn.add_css_class("desktop-shortcut");
    btn
}

fn open_path(path: &Path) {
    if path.is_dir() {
        let _ = gio::Subprocess::newv(
            &["thunar".as_ref(), path.as_os_str()],
            gio::SubprocessFlags::NONE,
        );
    } else {
        let uri = glib::filename_to_uri(path, None)
            .map(|u| u.to_string())
            .unwrap_or_else(|_| path.to_string_lossy().into_owned());
        let _ = gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE);
    }
}

fn attach_tile_context(
    btn: &gtk::Button,
    path: PathBuf,
    info: gio::DesktopAppInfo,
    _dir: PathBuf,
) {
    let rmb = gtk::GestureClick::builder().button(3).build();
    let btn_weak = btn.downgrade();
    rmb.connect_pressed(move |g, _, x, y| {
        g.set_state(gtk::EventSequenceState::Claimed);
        let Some(w) = btn_weak.upgrade() else { return };
        let info_open = info.clone();
        let w_open = w.clone();
        let p_rm = path.clone();
        show_menu(
            &w,
            x,
            y,
            vec![
                (
                    "Open",
                    Box::new(move || {
                        let ctx = w_open.display().app_launch_context();
                        let _ = info_open.launch(&[], Some(&ctx));
                    }),
                ),
                (
                    "Remove from Desktop",
                    Box::new(move || {
                        let _ = fs::remove_file(&p_rm);
                    }),
                ),
            ],
        );
    });
    btn.add_controller(rmb);
}
