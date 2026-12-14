use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

const CATEGORIES: &[&str] = &[
    "All",
    "System",
    "Utilities",
    "Internet",
    "Graphics",
    "Development",
    "Audio & Video",
];

const HIDDEN_DESKTOP_IDS: &[&str] = &[
    "foot.desktop",
    "foot-server.desktop",
    "footclient.desktop",
    "thunar-settings.desktop",
    "xfce4-terminal.desktop",
    "org.xfce.mousepad.desktop",
    "thunar.desktop",
    "gyos-apps.desktop",
];

#[derive(Clone)]
pub struct Launcher {
    pub window: gtk::ApplicationWindow,
    search: gtk::SearchEntry,
    populate: Rc<dyn Fn()>,
}

fn desktop_dir() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Desktop)
        .unwrap_or_else(|| glib::home_dir().join("Desktop"))
}

fn is_hidden_app(info: &gio::DesktopAppInfo) -> bool {
    if !info.should_show() {
        return true;
    }
    let Some(id) = info.id() else {
        return false;
    };
    let lower = id.to_ascii_lowercase();
    HIDDEN_DESKTOP_IDS.iter().any(|h| *h == lower)
}

fn matches_category(info: &gio::DesktopAppInfo, category: &str) -> bool {
    if category == "All" {
        return true;
    }
    let cats = info
        .categories()
        .map(|s| s.to_string())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match category {
        "System" => cats.contains("system") || cats.contains("settings"),
        "Utilities" => cats.contains("utility") || cats.contains("accessories"),
        "Internet" => cats.contains("network") || cats.contains("webbrowser") || cats.contains("email"),
        "Graphics" => cats.contains("graphics") || cats.contains("photography"),
        "Development" => cats.contains("development") || cats.contains("ide"),
        "Audio & Video" => {
            cats.contains("audiovideo") || cats.contains("audio") || cats.contains("video")
        }
        _ => true,
    }
}

fn toggle_pin(prefs: &gio::Settings, desktop_id: &str) {
    let current: Vec<String> = prefs.strv("pinned-apps").into_iter().map(|s| s.to_string()).collect();
    let updated: Vec<String> = if current.iter().any(|id| id == desktop_id) {
        current.into_iter().filter(|id| id != desktop_id).collect()
    } else {
        let mut next = current;
        next.push(desktop_id.to_owned());
        next
    };
    let refs: Vec<&str> = updated.iter().map(String::as_str).collect();
    let _ = prefs.set_strv("pinned-apps", refs);
}

fn add_to_desktop(info: &gio::DesktopAppInfo) {
    let dir = desktop_dir();
    let _ = fs::create_dir_all(&dir);
    let file_name = info
        .id()
        .map(|s| s.to_string())
        .unwrap_or_else(|| "application.desktop".to_owned());
    let dest = dir.join(file_name);

    let copied = info
        .filename()
        .and_then(|src| fs::copy(src, &dest).ok())
        .is_some();
    if !copied {
        let name = info.display_name();
        let comment = info
            .description()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let icon = info
            .string("Icon")
            .map(|s| s.to_string())
            .unwrap_or_else(|| "application-x-executable".to_owned());
        let exec = info
            .commandline()
            .or_else(|| info.executable().to_str().map(|s| s.into()))
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        if exec.is_empty() {
            return;
        }
        let body = format!(
            "[Desktop Entry]\nType=Application\nName={name}\nComment={comment}\nIcon={icon}\nExec={exec}\nTerminal=false\n"
        );
        if fs::write(&dest, body).is_err() {
            return;
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&dest) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&dest, perms);
        }
    }
}

fn spawn_detached(program: &str, args: &[&str]) {
    if let Err(e) = Command::new(program).args(args).spawn() {
        eprintln!("Failed to run {program}: {e}");
    }
}

fn show_row_menu(
    anchor: &impl IsA<gtk::Widget>,
    x: f64,
    y: f64,
    info: gio::DesktopAppInfo,
    prefs: gio::Settings,
    win_weak: glib::WeakRef<gtk::ApplicationWindow>,
) {
    let pop = gtk::Popover::builder()
        .has_arrow(false)
        .autohide(true)
        .build();
    pop.set_parent(anchor);
    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));

    let menu = gtk::Box::new(gtk::Orientation::Vertical, 4);
    menu.set_margin_top(4);
    menu.set_margin_bottom(4);
    menu.set_margin_start(4);
    menu.set_margin_end(4);

    let open_btn = gtk::Button::with_label("Open");
    {
        let info = info.clone();
        let p = pop.downgrade();
        let w = win_weak.clone();
        open_btn.connect_clicked(move |b| {
            if let Some(pop) = p.upgrade() {
                pop.popdown();
            }
            let ctx = b.display().app_launch_context();
            let _ = info.launch(&[], Some(&ctx));
            if let Some(win) = w.upgrade() {
                win.set_visible(false);
            }
        });
    }
    menu.append(&open_btn);

    if let Some(id) = info.id() {
        let id_str = id.to_string();
        let is_pinned = prefs
            .strv("pinned-apps")
            .iter()
            .any(|p| p.as_str() == id_str);
        let pin_btn = gtk::Button::with_label(if is_pinned {
            "Unpin from taskbar"
        } else {
            "Pin to taskbar"
        });
        let p = pop.downgrade();
        let prefs_c = prefs.clone();
        pin_btn.connect_clicked(move |_| {
            if let Some(pop) = p.upgrade() {
                pop.popdown();
            }
            toggle_pin(&prefs_c, &id_str);
        });
        menu.append(&pin_btn);
    }

    let desk_btn = gtk::Button::with_label("Add to Desktop");
    {
        let info = info.clone();
        let p = pop.downgrade();
        desk_btn.connect_clicked(move |_| {
            if let Some(pop) = p.upgrade() {
                pop.popdown();
            }
            add_to_desktop(&info);
        });
    }
    menu.append(&desk_btn);

    pop.set_child(Some(&menu));
    pop.connect_closed(|p| p.unparent());
    pop.popup();
}

fn power_button(
    icon_name: &str,
    label_text: Option<&str>,
    tooltip: &str,
    action: impl Fn() + 'static,
) -> gtk::Button {
    let btn = gtk::Button::new();
    btn.set_tooltip_text(Some(tooltip));
    btn.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&gtk::Image::from_icon_name(icon_name));
    if let Some(text) = label_text {
        row.append(&gtk::Label::new(Some(text)));
    }
    btn.set_child(Some(&row));
    btn.connect_clicked(move |_| action());
    btn
}

impl Launcher {
    pub fn new(app: &gtk::Application, bottom_margin: i32, prefs: &gio::Settings) -> Self {
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .decorated(false)
            .default_width(612)
            .default_height(540)
            .visible(false)
            .build();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("gyos-launcher"));
        window.add_css_class("panel-window");
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        window.set_anchor(Edge::Bottom, true);
        window.set_exclusive_zone(-1);
        window.set_margin(Edge::Bottom, bottom_margin);

        let sync_align = |win: &gtk::ApplicationWindow, p: &gio::Settings| {
            let align_left = p.string("taskbar-align") == "left";
            win.set_anchor(Edge::Left, align_left);
            win.set_margin(Edge::Left, if align_left { 8 } else { 0 });
        };
        sync_align(&window, prefs);
        {
            let w = window.downgrade();
            prefs.connect_changed(Some("taskbar-align"), move |p, _| {
                if let Some(win) = w.upgrade() {
                    sync_align(&win, p);
                }
            });
        }

        Self::content(window,prefs)
    }

    fn content(window: gtk::ApplicationWindow,prefs: &gio::Settings) -> Self {
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 10);
        box_.add_css_class("launcher");
        window.set_child(Some(&gyos_shell::wallpaper::glass(&box_, prefs)));

        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Search applications..."));
        box_.append(&search);

        let pinned = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let heading = gtk::Label::builder().label("Pinned").xalign(0.).build();
        heading.add_css_class("section");
        pinned.append(&heading);
        let grid = gtk::Grid::builder().column_homogeneous(true).column_spacing(4).build();
        pinned.append(&grid);
        box_.append(&pinned);
        let update_pins = {
            let grid = grid.downgrade();
            let weak = window.downgrade();
            move |prefs: &gio::Settings, _: &str| {
                let Some(grid) = grid.upgrade() else { return };
                while let Some(tile) = grid.first_child() { grid.remove(&tile); }
                for (i, info) in prefs.strv("pinned-apps").iter()
                    .filter_map(|id| gio::DesktopAppInfo::new(id))
                    .take(12).enumerate() {
                    let tile = gtk::Button::new();
                    tile.add_css_class("pin");
                    tile.set_tooltip_text(Some(&info.display_name()));
                    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
                    let icon = info.icon().map(|g| gtk::Image::from_gicon(&g))
                        .unwrap_or_else(|| gtk::Image::from_icon_name("application-x-executable"));
                    icon.set_pixel_size(40);
                    content.append(&icon);
                    let name = match info.id().as_deref() {
                        Some("org.gyos.browser.desktop") => "Files".to_owned(),
                        Some("org.gyos.monitor.desktop") => "Monitor".to_owned(),
                        Some("org.gyos.editor.desktop") => "Editor".to_owned(),
                        _ => info.display_name().to_string(),
                    };
                    content.append(&gtk::Label::builder().label(name)
                        .ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(10).build());
                    tile.set_child(Some(&content));
                    let w = weak.clone();
                    tile.connect_clicked(move |b| {
                        if info.launch(&[], Some(&b.display().app_launch_context())).is_ok()
                            && let Some(win) = w.upgrade() { win.hide(); }
                    });
                    grid.attach(&tile, i as i32 % 6, i as i32 / 6, 1, 1);
                }
            }
        };
        update_pins(prefs, "");
        prefs.connect_changed(Some("pinned-apps"), update_pins);

        let active_category = Rc::new(RefCell::new(String::from("All")));
        let cat_bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let cat_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .child(&cat_bar)
            .build();
        box_.append(&cat_scroll);

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.set_activate_on_single_click(true);
        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&list)
            .build();
        box_.append(&scroll);

        let populate: Rc<dyn Fn()> = {
            let list = list.clone();
            let search = search.clone();
            let active_category = active_category.clone();
            let prefs = prefs.clone();
            let win_weak = window.downgrade();
            Rc::new(move || {
                while let Some(child) = list.first_child() {
                    list.remove(&child);
                }
                let q = search.text().trim().to_ascii_lowercase();
                let cat = active_category.borrow().clone();
                pinned.set_visible(q.is_empty() && cat == "All" && grid.first_child().is_some());
                let mut apps: Vec<gio::DesktopAppInfo> = gio::AppInfo::all()
                    .into_iter()
                    .filter_map(|app| app.downcast::<gio::DesktopAppInfo>().ok())
                    .filter(|info| !is_hidden_app(info))
                    .filter(|info| matches_category(info, &cat))
                    .filter(|info| {
                        q.is_empty()
                            || info.display_name().to_ascii_lowercase().contains(&q)
                            || info
                                .description()
                                .is_some_and(|d| d.to_ascii_lowercase().contains(&q))
                            || info
                                .id()
                                .is_some_and(|id| id.to_ascii_lowercase().contains(&q))
                    })
                    .collect();
                apps.sort_by_key(|a| a.display_name().to_ascii_lowercase());

                for info in apps {
                    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                    let icon = info
                        .icon()
                        .map(|g| gtk::Image::from_gicon(&g))
                        .unwrap_or_else(|| gtk::Image::from_icon_name("application-x-executable"));
                    icon.set_pixel_size(28);
                    row.append(&icon);

                    let labels = gtk::Box::new(gtk::Orientation::Vertical, 1);
                    labels.set_hexpand(true);
                    let title = gtk::Label::new(Some(&info.display_name()));
                    title.set_xalign(0.);
                    labels.append(&title);
                    if let Some(desc) = info.description() {
                        let sub = gtk::Label::new(Some(&desc));
                        sub.set_xalign(0.);
                        sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
                        sub.add_css_class("muted");
                        labels.append(&sub);
                    }
                    row.append(&labels);

                    let item = gtk::ListBoxRow::new();
                    item.set_child(Some(&row));

                    // Right-click context menu on application item
                    let rmb = gtk::GestureClick::builder().button(3).build();
                    let item_weak = item.downgrade();
                    let info_c = info.clone();
                    let prefs_c = prefs.clone();
                    let w_c = win_weak.clone();
                    rmb.connect_pressed(move |g, _, x, y| {
                        g.set_state(gtk::EventSequenceState::Claimed);
                        if let Some(widget) = item_weak.upgrade() {
                            show_row_menu(&widget, x, y, info_c.clone(), prefs_c.clone(), w_c.clone());
                        }
                    });
                    item.add_controller(rmb);

                    unsafe {
                        item.set_data("app", info);
                    }
                    list.append(&item);
                }
                if let Some(first) = list.row_at_index(0) {
                    list.select_row(Some(&first));
                }
            })
        };

        // Category pills
        let mut group_head: Option<gtk::ToggleButton> = None;
        for &cat in CATEGORIES {
            let pill = gtk::ToggleButton::with_label(cat);
            pill.add_css_class("cat-pill");
            if let Some(head) = &group_head {
                pill.set_group(Some(head));
            } else {
                pill.set_active(true);
                group_head = Some(pill.clone());
            }
            let active_cat = active_category.clone();
            let pop = populate.clone();
            pill.connect_toggled(move |btn| {
                if btn.is_active() {
                    *active_cat.borrow_mut() = cat.to_owned();
                    pop();
                }
            });
            cat_bar.append(&pill);
        }

        // Power bar at the bottom of Start menu
        let power_bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        power_bar.add_css_class("power-bar");

        let user_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        user_box.set_hexpand(true);
        user_box.set_valign(gtk::Align::Center);
        user_box.append(&gtk::Image::from_icon_name("avatar-default-symbolic"));
        let display_user = glib::real_name();
        let fallback_user = glib::user_name();
        let user_str = {
            let real = display_user.to_string_lossy();
            if real.trim().is_empty() || real == "Unknown" {
                fallback_user.to_string_lossy().into_owned()
            } else {
                real.into_owned()
            }
        };
        let user_lbl = gtk::Label::new(Some(&user_str));
        user_lbl.set_xalign(0.);
        user_box.append(&user_lbl);
        power_bar.append(&user_box);

        let win_weak = window.downgrade();
        power_bar.append(&power_button(
            "preferences-system-symbolic",
            None,
            "Settings",
            {
                let w = win_weak.clone();
                move || {
                    spawn_detached("gyos-apps", &["settings"]);
                    if let Some(win) = w.upgrade() {
                        win.set_visible(false);
                    }
                }
            },
        ));
        power_bar.append(&power_button(
            "system-lock-screen-symbolic",
            Some("Lock"),
            "Lock screen",
            {
                let w = win_weak.clone();
                move || {
                    if let Some(win) = w.upgrade() {
                        win.set_visible(false);
                    }
                    spawn_detached("swaylock", &["-f", "-c", "0a0a0a"]);
                }
            },
        ));
        power_bar.append(&power_button(
            "system-log-out-symbolic",
            None,
            "Log out",
            {
                let w = win_weak.clone();
                move || {
                    if let Some(win) = w.upgrade() {
                        win.set_visible(false);
                    }
                    spawn_detached("labwc", &["--exit"]);
                }
            },
        ));
        power_bar.append(&power_button(
            "system-reboot-symbolic",
            None,
            "Restart",
            {
                let w = win_weak.clone();
                move || {
                    if let Some(win) = w.upgrade() {
                        win.set_visible(false);
                    }
                    spawn_detached("systemctl", &["reboot"]);
                }
            },
        ));
        power_bar.append(&power_button(
            "system-shutdown-symbolic",
            None,
            "Shut down",
            {
                let w = win_weak;
                move || {
                    if let Some(win) = w.upgrade() {
                        win.set_visible(false);
                    }
                    spawn_detached("systemctl", &["poweroff"]);
                }
            },
        ));
        box_.append(&power_bar);

        let launch = {
            let window = window.clone();
            move |row: &gtk::ListBoxRow| {
                let info = unsafe { row.data::<gio::DesktopAppInfo>("app") }
                    .map(|p| unsafe { p.as_ref().clone() });
                if let Some(info) = info {
                    let context = row.display().app_launch_context();
                    if let Err(e) = info.launch(&[], Some(&context)) {
                        eprintln!("{}: {e}", info.display_name());
                    }
                    window.set_visible(false);
                }
            }
        };

        list.connect_row_activated({
            let launch = launch.clone();
            move |_, row| launch(row)
        });
        search.connect_search_changed({
            let populate = populate.clone();
            move |_| populate()
        });
        search.connect_activate({
            let list = list.clone();
            move |_| {
                if let Some(row) = list.selected_row().or_else(|| list.row_at_index(0)) {
                    launch(&row);
                }
            }
        });

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed({
            let window = window.clone();
            let list = list.clone();
            move |_, key, _, _| {
                if key == gdk::Key::Escape {
                    window.set_visible(false);
                    return glib::Propagation::Stop;
                }
                if matches!(key, gdk::Key::Down | gdk::Key::Up) {
                    list.grab_focus();
                    return glib::Propagation::Proceed;
                }
                glib::Propagation::Proceed
            }
        });
        window.add_controller(keys);

        Self {
            window,
            search,
            populate,
        }
    }

    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    pub fn toggle(&self) {
        let show = !self.window.is_visible();
        if show {
            self.search.set_text("");
            (self.populate)();
        }
        self.window.set_visible(show);
        if show {
            self.search.grab_focus();
        }
    }
}

#[test]
#[ignore = "Visible GTK session with isolated GSettings and compiled schemas"]
fn preview_start() {
    gtk::init().unwrap();
    let app = gtk::Application::builder().application_id("org.gyos.StartPreview")
        .flags(gio::ApplicationFlags::NON_UNIQUE).build();
    app.register(gio::Cancellable::NONE).unwrap();
    let prefs=gio::Settings::new("org.gyos.Desktop");
    let win=gtk::ApplicationWindow::builder().application(&app).title("GYos Start")
        .default_width(612).default_height(540).build();
    gyos_shell::install(&win,&prefs,include_str!("shell.css"),false);
    let menu=Launcher::content(win.clone(),&prefs);
    win.child().unwrap().set_can_target(false);
    menu.toggle();
    let ctx=glib::MainContext::default();
    ctx.block_on(glib::timeout_future(std::time::Duration::from_secs(2)));
    let root=win.child().unwrap();
    let paintable=gtk::WidgetPaintable::new(Some(&root));
    let snapshot=gtk::Snapshot::new();
    paintable.snapshot(&snapshot,root.width() as f64,root.height() as f64);
    let texture=win.renderer().unwrap().render_texture(&snapshot.to_node().unwrap(),None);
    texture.save_to_png(format!("{}/start.png",std::env::var("GYOS_PREVIEW").unwrap())).unwrap();
    win.close();

    prefs.set_string("taskbar-align", "left").unwrap();
    let panel = gtk::ApplicationWindow::builder().application(&app)
        .title("GYos Taskbar preview").default_width(1050).default_height(crate::bar_height(&prefs)).build();
    gyos_shell::install(&panel, &prefs, include_str!("shell.css"), false);
    let (bar, tasks, tray, _, clock) = crate::taskbar_widgets(&prefs);
    for (id, name) in [("files", "Files"), ("terminal", "Terminal"), ("software", "App Store"), ("settings", "Settings")] {
        let icon = gtk::Image::from_icon_name(&format!("org.gyos.{id}"));
        icon.set_pixel_size(crate::taskbar::icon_size(&prefs));
        tasks.append(&crate::taskbar::make_task_button(icon, Some(name), name, name, id != "settings", id == "software"));
    }
    for icon in ["network-wired-symbolic", "audio-volume-high-symbolic", "preferences-system-symbolic", "preferences-system-notifications-symbolic"] {
        tray.append(&gtk::Button::from_icon_name(icon));
    }
    tray.append(&gtk::Button::builder().child(&clock).build());
    panel.set_child(Some(&bar));
    panel.present();
    ctx.block_on(glib::timeout_future(std::time::Duration::from_secs(1)));
    let image = gtk::WidgetPaintable::new(Some(&panel));
    let snapshot = gtk::Snapshot::new();
    image.snapshot(&snapshot, panel.width() as f64, panel.height() as f64);
    let texture = panel.renderer().unwrap().render_texture(&snapshot.to_node().unwrap(), None);
    texture.save_to_png(format!("{}/taskbar.png", std::env::var("GYOS_PREVIEW").unwrap())).unwrap();
    panel.close();
}
