use gtk::{gdk, gio, glib, prelude::*};
use std::{cell::RefCell, rc::Rc};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{wl_registry, wl_seat::WlSeat},
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, State, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

struct Window {
    handle: ZwlrForeignToplevelHandleV1,
    title: String,
    app_id: String,
    active: bool,
    minimized: bool,
}

struct Taskbar {
    bar: gtk::Box,
    prefs: gio::Settings,
    windows: Vec<Window>,
    seat: Option<WlSeat>,
}

fn known_desktop_id(app_id: &str, title: &str) -> Option<&'static str> {
    let lower_id = app_id.to_ascii_lowercase();
    let lower_title = title.to_ascii_lowercase();
    if matches!(lower_id.as_str(), "xfce4-terminal" | "gyos-terminal") {
        return Some("org.gyos.terminal.desktop");
    }
    if lower_id == "thunar" {
        return Some("org.gyos.files.desktop");
    }
    if matches!(lower_id.as_str(), "mousepad" | "org.xfce.mousepad") {
        return Some("org.gyos.editor.desktop");
    }
    if matches!(lower_id.as_str(), "gyos-apps" | "org.gyos.apps") {
        if lower_title == "files" || lower_title == "gyos files" {
            return Some("org.gyos.browser.desktop");
        }
        if lower_title.starts_with("software updater") {
            return Some("org.gyos.updates.desktop");
        }
        if lower_title.starts_with("software") {
            return Some("org.gyos.software.desktop");
        }
        if lower_title.starts_with("system monitor") {
            return Some("org.gyos.monitor.desktop");
        }
        if lower_title.starts_with("photos") {
            return Some("org.gyos.photos.desktop");
        }
        return Some("org.gyos.settings.desktop");
    }
    if lower_id == "calamares" {
        return Some("org.gyos.installer.desktop");
    }
    None
}

fn find_app_info(app_id: &str, title: &str) -> Option<gio::DesktopAppInfo> {
    if let Some(known) = known_desktop_id(app_id, title)
        && let Some(info) = gio::DesktopAppInfo::new(known)
    {
        return Some(info);
    }
    if !app_id.is_empty() {
        if let Some(info) = gio::DesktopAppInfo::new(&format!("{app_id}.desktop")) {
            return Some(info);
        }
        if let Some(info) = gio::DesktopAppInfo::new(app_id) {
            return Some(info);
        }
        let target = app_id.to_ascii_lowercase();
        for app in gio::AppInfo::all() {
            let Ok(info) = app.downcast::<gio::DesktopAppInfo>() else {
                continue;
            };
            if info
                .id()
                .is_some_and(|id| id.trim_end_matches(".desktop").eq_ignore_ascii_case(&target))
                || info
                    .startup_wm_class()
                    .is_some_and(|wm| wm.eq_ignore_ascii_case(&target))
            {
                return Some(info);
            }
        }
    }
    None
}

fn app_icon_widget(info: Option<&gio::DesktopAppInfo>, size: i32) -> gtk::Image {
    let icon = info
        .and_then(|d| d.icon())
        .map(|g| gtk::Image::from_gicon(&g))
        .unwrap_or_else(|| gtk::Image::from_icon_name("application-x-executable"));
    icon.set_pixel_size(size);
    icon
}

fn toggle_pin(prefs: &gio::Settings, desktop_id: &str) {
    let current: Vec<String> = prefs
        .strv("pinned-apps")
        .into_iter()
        .map(|s| s.to_string())
        .collect();
    let updated: Vec<String> = if current.iter().any(|id| id.eq_ignore_ascii_case(desktop_id)) {
        current
            .into_iter()
            .filter(|id| !id.eq_ignore_ascii_case(desktop_id))
            .collect()
    } else {
        let mut next = current;
        next.push(desktop_id.to_owned());
        next
    };
    let refs: Vec<&str> = updated.iter().map(String::as_str).collect();
    let _ = prefs.set_strv("pinned-apps", refs);
}

type MenuAction<'a> = (&'a str, Box<dyn Fn()>);

fn show_task_menu(
    anchor: &impl IsA<gtk::Widget>,
    x: f64,
    y: f64,
    actions: Vec<MenuAction<'_>>,
) {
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

pub fn icon_size(prefs: &gio::Settings) -> i32 {
    match prefs.string("taskbar-size").as_str() {
        "compact" => 20,
        "large" => 28,
        _ => 24,
    }
}

pub fn make_task_button(
    icon: gtk::Image,
    label_text: Option<&str>,
    tooltip: &str,
    accessible_name: &str,
    running: bool,
    active: bool,
) -> gtk::Button {
    let btn = gtk::Button::new();
    btn.add_css_class("task-btn");
    if running {
        btn.add_css_class("running");
    }
    if active {
        btn.add_css_class("active");
    }
    btn.set_tooltip_text(Some(tooltip));
    btn.update_property(&[gtk::accessible::Property::Label(accessible_name)]);

    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    inner.set_halign(gtk::Align::Center);
    inner.set_valign(gtk::Align::Center);
    inner.append(&icon);
    if let Some(text) = label_text {
        btn.add_css_class("labelled");
        let lbl = gtk::Label::new(Some(text));
        lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        lbl.set_max_width_chars(18);
        inner.append(&lbl);
    }
    if running {
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&inner));
        let indicator = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        indicator.add_css_class("indicator");
        indicator.set_halign(gtk::Align::Center);
        indicator.set_valign(gtk::Align::End);
        indicator.set_can_target(false);
        overlay.add_overlay(&indicator);
        btn.set_child(Some(&overlay));
    } else {
        btn.set_child(Some(&inner));
    }
    btn
}

fn bind_running_window(
    btn: &gtk::Button,
    win: &Window,
    seat: Option<WlSeat>,
    app_info: Option<gio::DesktopAppInfo>,
    pinned_id: Option<String>,
    prefs: &gio::Settings,
) {
    let handle = win.handle.clone();
    let active = win.active;
    let seat_click = seat.clone();
    btn.connect_clicked(move |_| {
        if active {
            handle.set_minimized();
        } else if let Some(seat) = &seat_click {
            handle.activate(seat);
        }
    });

    let rmb = gtk::GestureClick::builder().button(3).build();
    let btn_weak = btn.downgrade();
    let handle_c = win.handle.clone();
    let seat_c = seat;
    let is_active = win.active;
    let prefs_c = prefs.clone();
    rmb.connect_pressed(move |g, _, x, y| {
        g.set_state(gtk::EventSequenceState::Claimed);
        let Some(widget) = btn_weak.upgrade() else {
            return;
        };
        let mut items: Vec<MenuAction<'_>> = Vec::new();
        let h_toggle = handle_c.clone();
        if is_active {
            items.push(("Minimize window", Box::new(move || h_toggle.set_minimized())));
        } else if let Some(s) = seat_c.clone() {
            items.push(("Activate window", Box::new(move || h_toggle.activate(&s))));
        }
        if let Some(info) = app_info.clone() {
            let w_for_ctx = widget.clone();
            items.push((
                "New window",
                Box::new(move || {
                    let ctx = w_for_ctx.display().app_launch_context();
                    let _ = info.launch(&[], Some(&ctx));
                }),
            ));
        }
        if let Some(id) = pinned_id.clone() {
            let p = prefs_c.clone();
            items.push((
                "Unpin from taskbar",
                Box::new(move || toggle_pin(&p, &id)),
            ));
        } else if let Some(id) = app_info.as_ref().and_then(|d| d.id()).map(|s| s.to_string()) {
            let p = prefs_c.clone();
            let is_pinned = p.strv("pinned-apps").iter().any(|x| x.eq_ignore_ascii_case(&id));
            items.push((
                if is_pinned {
                    "Unpin from taskbar"
                } else {
                    "Pin to taskbar"
                },
                Box::new(move || toggle_pin(&p, &id)),
            ));
        }
        let h_close = handle_c.clone();
        items.push(("Close window", Box::new(move || h_close.close())));
        show_task_menu(&widget, x, y, items);
    });
    btn.add_controller(rmb);
}

impl Taskbar {
    fn draw(&self) {
        while let Some(child) = self.bar.first_child() {
            self.bar.remove(&child);
        }

        let show_labels = self.prefs.boolean("taskbar-labels");
        let icon_size = icon_size(&self.prefs);
        let pinned: Vec<String> = self
            .prefs
            .strv("pinned-apps")
            .into_iter()
            .map(|s| s.to_string())
            .collect();

        let mut consumed = vec![false; self.windows.len()];

        // Render pinned apps (matched to any open window(s) for that app)
        for pin_id in &pinned {
            let mut matched_indices = Vec::new();
            for (idx, win) in self.windows.iter().enumerate() {
                if consumed[idx] {
                    continue;
                }
                let info = find_app_info(&win.app_id, &win.title);
                let resolved_id = info
                    .as_ref()
                    .and_then(|d| d.id())
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                if resolved_id.eq_ignore_ascii_case(pin_id) {
                    matched_indices.push(idx);
                    consumed[idx] = true;
                }
            }

            let pin_info = gio::DesktopAppInfo::new(pin_id);
            if matched_indices.is_empty() {
                let Some(info) = pin_info else {
                    continue;
                };
                let app_name = info.display_name().to_string();
                let btn = make_task_button(
                    app_icon_widget(Some(&info), icon_size),
                    show_labels.then_some(app_name.as_str()),
                    &app_name,
                    &app_name,
                    false,
                    false,
                );
                let launch_info = info.clone();
                btn.connect_clicked(move |b| {
                    let ctx = b.display().app_launch_context();
                    let _ = launch_info.launch(&[], Some(&ctx));
                });

                let rmb = gtk::GestureClick::builder().button(3).build();
                let btn_weak = btn.downgrade();
                let prefs_c = self.prefs.clone();
                let pin_c = pin_id.clone();
                rmb.connect_pressed(move |g, _, x, y| {
                    g.set_state(gtk::EventSequenceState::Claimed);
                    let Some(w) = btn_weak.upgrade() else {
                        return;
                    };
                    let info_open = info.clone();
                    let w_ctx = w.clone();
                    let p_unpin = prefs_c.clone();
                    let id_unpin = pin_c.clone();
                    show_task_menu(
                        &w,
                        x,
                        y,
                        vec![
                            (
                                "Open",
                                Box::new(move || {
                                    let ctx = w_ctx.display().app_launch_context();
                                    let _ = info_open.launch(&[], Some(&ctx));
                                }),
                            ),
                            (
                                "Unpin from taskbar",
                                Box::new(move || toggle_pin(&p_unpin, &id_unpin)),
                            ),
                        ],
                    );
                });
                btn.add_controller(rmb);
                self.bar.append(&btn);
            } else {
                for idx in matched_indices {
                    let win = &self.windows[idx];
                    let info = pin_info
                        .clone()
                        .or_else(|| find_app_info(&win.app_id, &win.title));
                    let fallback = if win.title.is_empty() {
                        &win.app_id
                    } else {
                        &win.title
                    };
                    let btn = make_task_button(
                        app_icon_widget(info.as_ref(), icon_size),
                        show_labels.then_some(fallback.as_str()),
                        fallback,
                        fallback,
                        true,
                        win.active,
                    );
                    bind_running_window(
                        &btn,
                        win,
                        self.seat.clone(),
                        info,
                        Some(pin_id.clone()),
                        &self.prefs,
                    );
                    self.bar.append(&btn);
                }
            }
        }

        // Render unpinned running windows
        for (idx, win) in self.windows.iter().enumerate() {
            if consumed[idx] {
                continue;
            }
            let info = find_app_info(&win.app_id, &win.title);
            let title = if win.title.is_empty() {
                info.as_ref()
                    .map(|d| d.display_name().to_string())
                    .unwrap_or_else(|| win.app_id.clone())
            } else {
                win.title.clone()
            };
            let btn = make_task_button(
                app_icon_widget(info.as_ref(), icon_size),
                show_labels.then_some(title.as_str()),
                &title,
                &title,
                true,
                win.active,
            );
            bind_running_window(&btn, win, self.seat.clone(), info, None, &self.prefs);
            self.bar.append(&btn);
        }
    }

    fn window_mut(&mut self, handle: &ZwlrForeignToplevelHandleV1) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| &w.handle == handle)
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for Taskbar {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            if interface == "zwlr_foreign_toplevel_manager_v1" {
                registry.bind::<ZwlrForeignToplevelManagerV1, _, _>(name, version.min(3), qh, ());
            } else if interface == "wl_seat" && state.seat.is_none() {
                state.seat = Some(registry.bind::<WlSeat, _, _>(name, version.min(5), qh, ()));
            }
        }
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Taskbar {
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            state.windows.push(Window {
                handle: toplevel,
                title: String::new(),
                app_id: String::new(),
                active: false,
                minimized: false,
            });
        }
    }
    wayland_client::event_created_child!(Taskbar, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ())
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for Taskbar {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_foreign_toplevel_handle_v1::Event::Title { title } => {
                if let Some(w) = state.window_mut(handle) {
                    w.title = title;
                }
            }
            zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => {
                if let Some(w) = state.window_mut(handle) {
                    w.app_id = app_id;
                }
            }
            zwlr_foreign_toplevel_handle_v1::Event::State { state: raw } => {
                if let Some(w) = state.window_mut(handle) {
                    let states: Vec<u32> = raw
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|&c| u32::from_ne_bytes(c))
                        .collect();
                    w.active = states.contains(&(State::Activated as u32));
                    w.minimized = states.contains(&(State::Minimized as u32));
                }
            }
            zwlr_foreign_toplevel_handle_v1::Event::Done => state.draw(),
            zwlr_foreign_toplevel_handle_v1::Event::Closed => {
                state.windows.retain(|w| &w.handle != handle);
                state.draw();
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for Taskbar {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: wayland_client::protocol::wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

pub fn connect(bar: &gtk::Box, prefs: &gio::Settings) {
    let Ok(conn) = Connection::connect_to_env() else {
        return;
    };
    let mut queue = conn.new_event_queue::<Taskbar>();
    conn.display().get_registry(&queue.handle(), ());
    let mut state = Taskbar {
        bar: bar.clone(),
        prefs: prefs.clone(),
        windows: Vec::new(),
        seat: None,
    };
    let _ = queue.roundtrip(&mut state);
    state.draw();

    let state = Rc::new(RefCell::new(state));
    for key in ["pinned-apps", "taskbar-labels", "taskbar-size"] {
        let state_c = state.clone();
        prefs.connect_changed(Some(key), move |_, _| {
            state_c.borrow().draw();
        });
    }

    glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
        let mut s = state.borrow_mut();
        let _ = queue.dispatch_pending(&mut *s);
        if let Some(guard) = conn.prepare_read() {
            let _ = guard.read();
        }
        let _ = queue.dispatch_pending(&mut *s);
        let _ = conn.flush();
        glib::ControlFlow::Continue
    });
}
