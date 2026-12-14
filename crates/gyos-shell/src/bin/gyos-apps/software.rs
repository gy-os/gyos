use super::pkg::{
    self, CATEGORIES, CatalogEntry, SourceKind, apt_lists_available, browse_catalog,
    inspect_deb_file, installed_software, is_live_session, last_refresh_summary,
    list_apt_sources, list_flatpak_remotes,
};
use super::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

struct State {
    category: String,
    browse_query: String,
    installed_query: String,
    busy: bool,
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

pub fn build(win: &Window, root: &gtk::Box, initial_file: Option<PathBuf>) {
    let bar = toolbar(root, "App Store");
    let state = Rc::new(RefCell::new(State {
        category: "All".to_owned(),
        browse_query: String::new(),
        installed_query: String::new(),
        busy: false,
    }));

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

    let discover = gtk::Box::new(gtk::Orientation::Vertical, 0);
    stack.add_titled(&discover, Some("browse"), "Discover");
    let browse_page = gtk::Box::new(gtk::Orientation::Vertical, 10);
    browse_page.add_css_class("page");
    let installed_page = page(&stack, "installed", "Installed");
    let sources_page = page(&stack, "sources", "Sources");

    let activity = activity::Activity::new(root);
    let catalog_status = label("");
    catalog_status.add_css_class("muted");
    catalog_status.set_label("Loading applications…");

    if is_live_session() {
        let note = wrapped_label(
            "Live session: packages installed here stay in RAM until reboot. Install GYos to keep software permanently.",
        );
        note.add_css_class("banner");
        browse_page.append(&note);
    }

    let local_deb_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    local_deb_box.set_visible(initial_file.is_some());
    browse_page.append(&local_deb_box);

    // Browse controls
    let search_bar = row();
    let search = gtk::SearchEntry::new();
    search.set_hexpand(true);
    search.set_placeholder_text(Some("Search apps and packages"));
    search_bar.add_css_class("store-search");
    search_bar.append(&search);
    let cats = gtk::DropDown::from_strings(CATEGORIES);
    cats.set_tooltip_text(Some("Filter by category"));
    search_bar.append(&cats);
    discover.append(&search_bar);
    scroll(&discover, &browse_page);
    let browse_list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    browse_page.append(&browse_list);
    discover.append(&catalog_status);
    catalog_status.add_css_class("status");

    // Installed controls
    let inst_filter = gtk::SearchEntry::new();
    inst_filter.set_hexpand(true);
    inst_filter.set_placeholder_text(Some("Filter installed applications and packages..."));
    installed_page.append(&inst_filter);
    let installed_list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    installed_page.append(&installed_list);

    // Sources controls
    let sources_actions = row();
    sources_page.append(&sources_actions);
    let sources_list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    sources_page.append(&sources_list);

    let ctx = Rc::new(RefCell::new(None::<RefreshFn>));
    type RefreshFn = Rc<dyn Fn()>;

    let run_op: Rc<dyn Fn(Vec<String>, String)> = {
        let state = state.clone();
        let activity = activity.clone();
        let ctx = ctx.clone();
        let layout = layout.clone();
        let bar = bar.clone();
        Rc::new(move |args: Vec<String>, summary: String| {
            if state.borrow().busy { return; }
            state.borrow_mut().busy = true;
            layout.set_sensitive(false);
            bar.set_sensitive(false);
            let layout = layout.clone();
            let bar = bar.clone();
            let state = state.clone();
            let activity = activity.clone();
            let ctx = ctx.clone();
            glib::spawn_future_local(async move {
                activity.run(&args, &summary).await;
                state.borrow_mut().busy = false;
                layout.set_sensitive(true);
                bar.set_sensitive(true);
                if let Some(refresh) = ctx.borrow().as_ref() {
                    refresh();
                }
            });
        })
    };

    let update_apps = gtk::Button::with_label("Update Flatpak apps");
    update_apps.set_visible(false);
    installed_page.insert_child_after(&update_apps, Some(&inst_filter));
    update_apps.connect_clicked({
        let op = run_op.clone();
        move |_| op(vec!["flatpak-update".into()], "Updating Flatpak applications…".into())
    });

    let populate_browse = {
        let generation = Rc::new(std::cell::Cell::new(0_u64));
        let state = state.clone();
        let browse_list = browse_list.clone();
        let run_op = run_op.clone();
        move || {
            let (cat, q) = {
                let st = state.borrow();
                (st.category.clone(), st.browse_query.clone())
            };
            let browse_list = browse_list.clone();
            let catalog_status = catalog_status.clone();
            let generation = generation.clone();
            let home = cat == "All" && q.trim().is_empty();
            let flatpak = cat == "Flatpak";
            catalog_status.set_label("Loading applications…");
            let current = generation.get().wrapping_add(1);
            generation.set(current);
            let run_op = run_op.clone();
            glib::spawn_future_local(async move {
                let (entries, has_lists, refreshed) = gio::spawn_blocking(move || {
                    (
                        browse_catalog(&cat, &q),
                        apt_lists_available(),
                        last_refresh_summary(),
                    )
                })
                .await
                .unwrap_or_default();

                if generation.get() != current { return; }
                clear_box(&browse_list);
                if !has_lists {
                    let hint = wrapped_label(
                        "Package cache index is empty (offline/live build). Click 'Refresh index' when online to search all Debian packages.",
                    );
                    hint.add_css_class("muted");
                    browse_list.append(&hint);
                }
                let total = entries.len();
                if let Some(scroll) = browse_list.ancestor(gtk::ScrolledWindow::static_type())
                    .and_downcast::<gtk::ScrolledWindow>() {
                    scroll.vadjustment().set_value(0.);
                }
                if entries.is_empty() {
                    browse_list.append(&wrapped_label(if flatpak {
                        "No matches. Check your remotes in Sources or refresh the index."
                    } else { "No matches. Try another category or search all packages." }));
                } else {
                    let featured = if home { total.min(6) } else { 0 };
                    if featured > 0 {
                        shelf(&browse_list, "Everyday essentials", &entries[..featured], &run_op);
                    }
                    if total > featured {
                        shelf(&browse_list, if home { "Explore more" } else { "Applications" },
                            &entries[featured..], &run_op);
                    }
                }
                catalog_status.set_label(&format!("{total} results    ·    APT index updated {refreshed}"));
            });
        }
    };

    let populate_installed = {
        let state = state.clone();
        let installed_list = installed_list.clone();
        let run_op = run_op.clone();
        move || {
            let q = state.borrow().installed_query.clone();
            let installed_list = installed_list.clone();
            let run_op = run_op.clone();
            glib::spawn_future_local(async move {
                let items = gio::spawn_blocking(move || installed_software(&q))
                    .await
                    .unwrap_or_default();
                clear_box(&installed_list);
                if items.is_empty() {
                    installed_list.append(&label("No matching installed packages."));
                } else {
                    for item in items.iter().take(120) {
                        installed_list.append(&entry_card(item, &run_op, false));
                    }
                    if items.len() > 120 {
                        let more = label(&format!(
                            "Showing 120 of {} installed packages. Use filter to narrow results.",
                            items.len()
                        ));
                        more.add_css_class("muted");
                        installed_list.append(&more);
                    }
                }
            });
        }
    };

    let populate_sources = {
        let sources_actions = sources_actions.clone();
        let sources_list = sources_list.clone();
        let run_op = run_op.clone();
        move || {
            let update_apps = update_apps.clone();
            let sources_actions = sources_actions.clone();
            let sources_list = sources_list.clone();
            let run_op = run_op.clone();
            glib::spawn_future_local(async move {
                let (apt, remotes) =
                    gio::spawn_blocking(|| (list_apt_sources(), list_flatpak_remotes()))
                        .await
                        .unwrap_or_default();

                update_apps.set_visible(!remotes.is_empty());
                clear_box(&sources_actions);
                let has_flathub = remotes.iter().any(|r| r.name == "flathub");
                let op = run_op.clone();
                if has_flathub {
                    button(&sources_actions, "Remove Flathub remote", move || {
                        op(
                            vec![
                                "flatpak-remove-remote".to_owned(),
                                "flathub".to_owned(),
                            ],
                            "Removing Flathub Flatpak remote…".to_owned(),
                        );
                    });
                } else {
                    button(&sources_actions, "Enable Flathub (Flatpak)", move || {
                        op(
                            vec!["flatpak-add-flathub".to_owned()],
                            "Adding Flathub Flatpak repository…".to_owned(),
                        );
                    });
                }

                clear_box(&sources_list);
                let apt_head = label("APT Repositories (Debian Trixie & GYos)");
                apt_head.add_css_class("section");
                sources_list.append(&apt_head);
                if apt.is_empty() {
                    sources_list.append(&label("No APT sources found."));
                } else {
                    for s in &apt {
                        let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
                        card.add_css_class("card");
                        let top = row();
                        let title = label(&format!("{}   {}   {}", s.kind, s.uri, s.suites));
                        title.add_css_class("section");
                        top.append(&title);
                        top.append(&pill(
                            if s.enabled { "Enabled" } else { "Disabled" },
                            if s.enabled { "pill-accent" } else { "" },
                        ));
                        card.append(&top);
                        let meta = label(&format!(
                            "Components: {}   ·   Key: {}   ·   File: {}",
                            s.components, s.signed_by, s.origin_file
                        ));
                        meta.add_css_class("muted");
                        card.append(&meta);
                        sources_list.append(&card);
                    }
                }

                let fp_head = label("Flatpak Remotes");
                fp_head.add_css_class("section");
                sources_list.append(&fp_head);
                if remotes.is_empty() {
                    let empty = wrapped_label(
                        "No Flatpak remotes configured (Flathub is opt-in and disabled by default).",
                    );
                    empty.add_css_class("muted");
                    sources_list.append(&empty);
                } else {
                    for r in &remotes {
                        let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
                        card.add_css_class("card");
                        let top = row();
                        top.append(&label(&format!("{}   ·   {}", r.name, r.url)));
                        top.append(&pill("System", "pill-accent"));
                        card.append(&top);
                        sources_list.append(&card);
                    }
                }
            });
        }
    };

    let refresh_all: RefreshFn = {
        let pb = populate_browse.clone();
        let pi = populate_installed.clone();
        let ps = populate_sources.clone();
        Rc::new(move || {
            pb();
            pi();
            ps();
        })
    };
    *ctx.borrow_mut() = Some(refresh_all.clone());

    // Toolbar actions
    let selected_deb: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(initial_file));
    let render_local_deb: Rc<dyn Fn()> = {
        let local_deb_box = local_deb_box.clone();
        let selected_deb = selected_deb.clone();
        let run_op = run_op.clone();
        Rc::new(move || {
            clear_box(&local_deb_box);
            local_deb_box.set_visible(selected_deb.borrow().is_some());
            let Some(path) = selected_deb.borrow().clone() else {
                return;
            };
            let card = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            card.add_css_class("card");
            let info = gtk::Box::new(gtk::Orientation::Vertical, 4);
            info.set_hexpand(true);

            match inspect_deb_file(&path) {
                Ok(meta) => {
                    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                    let title = label(&format!("Local package: {}", meta.package));
                    title.add_css_class("section");
                    title.set_hexpand(false);
                    head.append(&title);
                    head.append(&pill(".deb", "pill-accent"));
                    if !meta.version.is_empty() {
                        head.append(&pill(&meta.version, ""));
                    }
                    if !meta.architecture.is_empty() {
                        head.append(&pill(&meta.architecture, ""));
                    }
                    info.append(&head);
                    if !meta.description.is_empty() {
                        let desc = wrapped_label(&meta.description);
                        desc.add_css_class("muted");
                        info.append(&desc);
                    }
                    let path_lbl = label(&path.to_string_lossy());
                    path_lbl.add_css_class("muted");
                    info.append(&path_lbl);
                    card.append(&info);

                    let actions = gtk::Box::new(gtk::Orientation::Vertical, 4);
                    actions.set_valign(gtk::Align::Center);
                    let path_str = path.to_string_lossy().into_owned();
                    let pkg_name = meta.package;
                    let op = run_op.clone();
                    button(&actions, "Install .deb", move || {
                        op(
                            vec!["install-deb".to_owned(), path_str.clone()],
                            format!("Installing {pkg_name} from local .deb package…"),
                        );
                    });
                    let sel = selected_deb.clone();
                    let box_c = local_deb_box.clone();
                    button(&actions, "Dismiss", move || {
                        *sel.borrow_mut() = None;
                        clear_box(&box_c);
                    });
                    card.append(&actions);
                }
                Err(err) => {
                    let title = label("Unable to inspect .deb package");
                    title.add_css_class("section");
                    info.append(&title);
                    let err_lbl = wrapped_label(&err);
                    err_lbl.add_css_class("muted");
                    info.append(&err_lbl);
                    card.append(&info);
                    let sel = selected_deb.clone();
                    let box_c = local_deb_box.clone();
                    button(&card, "Dismiss", move || {
                        *sel.borrow_mut() = None;
                        clear_box(&box_c);
                    });
                }
            }
            local_deb_box.append(&card);
        })
    };

    {
        let weak = win.downgrade();
        let selected_deb = selected_deb.clone();
        let render_local_deb = render_local_deb.clone();
        button(&bar, "Install .deb…", move || {
            let Some(win) = weak.upgrade() else {
                return;
            };
            let selected_deb = selected_deb.clone();
            let render_local_deb = render_local_deb.clone();
            glib::spawn_future_local(async move {
                let dialog = gtk::FileChooserNative::new(
                    Some("Select Debian package (.deb)"),
                    Some(&win),
                    gtk::FileChooserAction::Open,
                    Some("Open"),
                    Some("Cancel"),
                );
                let filter = gtk::FileFilter::new();
                filter.add_pattern("*.deb");
                filter.set_name(Some("Debian packages (*.deb)"));
                dialog.add_filter(&filter);
                if dialog.run_future().await != gtk::ResponseType::Accept {
                    return;
                }
                if let Some(path) = dialog.file().and_then(|f| f.path()) {
                    *selected_deb.borrow_mut() = Some(path);
                    render_local_deb();
                }
            });
        });
    }
    {
        let op = run_op.clone();
        button(&bar, "Refresh index", move || {
            op(
                vec!["refresh".to_owned()],
                "Refreshing APT and Flatpak package metadata…".to_owned(),
            );
        });
    }
    {
        let state = state.clone();
        let pb = populate_browse.clone();
        cats.connect_selected_notify(move |dropdown| {
            if let Some(cat) = CATEGORIES.get(dropdown.selected() as usize) {
                state.borrow_mut().category = (*cat).to_owned();
                pb();
            }
        });
    }
    {
        let state = state.clone();
        let pb = populate_browse.clone();
        search.connect_search_changed(move |entry| {
            state.borrow_mut().browse_query = entry.text().to_string();
            pb();
        });
    }
    {
        let state = state.clone();
        let pi = populate_installed.clone();
        inst_filter.connect_search_changed(move |entry| {
            state.borrow_mut().installed_query = entry.text().to_string();
            pi();
        });
    }

    render_local_deb();
    refresh_all();
}

fn entry_card(item: &CatalogEntry, run_op: &Rc<dyn Fn(Vec<String>, String)>, tile: bool) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    card.add_css_class("card");

    let info = gtk::Box::new(gtk::Orientation::Vertical, 4);
    info.set_hexpand(true);

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = label(&item.title);
    title.add_css_class("section");
    title.set_hexpand(false);
    head.append(&title);
    head.append(&pill(item.source.label(), ""));
    if !item.category.is_empty() {
        head.append(&pill(&item.category, ""));
    }
    if !item.version.is_empty() {
        let ver = label(&item.version);
        ver.add_css_class("muted");
        head.append(&ver);
    }
    if item.installed {
        head.append(&pill("Installed", "pill-accent"));
    }
    info.append(&head);

    let desc = label(&item.summary);
    desc.add_css_class("muted");
    info.append(&desc);
    if tile {
        card.set_orientation(gtk::Orientation::Vertical);
        card.set_width_request(190);
        let fallback = match item.id.as_str() {
            "firefox-esr" => "web-browser-symbolic",
            "thunderbird" => "mail-unread-symbolic",
            "transmission-gtk" => "folder-download-symbolic",
            "libreoffice-calc" => "x-office-spreadsheet-symbolic",
            "vlc" => "video-x-generic-symbolic",
            "audacity" => "audio-x-generic-symbolic",
            "gnome-calculator" => "accessories-calculator-symbolic",
            _ => match item.category.as_str() {
            "Games" => "applications-games-symbolic",
            "Education" => "accessories-dictionary-symbolic",
            "Internet" => "web-browser-symbolic",
            "Productivity" => "x-office-document-symbolic",
            "Development" => "utilities-terminal-symbolic",
            "Graphics & Media" => "image-x-generic-symbolic",
                _ => "application-x-executable-symbolic",
            },
        };
        let theme = gtk::IconTheme::for_display(&card.display());
        let icon = gtk::Image::from_icon_name(if theme.has_icon(&item.id) { &item.id } else { fallback });
        icon.set_pixel_size(28);
        if !theme.has_icon(&item.id) {
            icon.add_css_class("app-mark");
            icon.add_css_class(match item.category.as_str() {
                "Internet" | "Education" => "blue",
                "Productivity" => "green",
                "Graphics & Media" | "Games" => "amber",
                _ => "rose",
            });
        }
        icon.set_valign(gtk::Align::Center);
        let top = row();
        top.append(&icon);
        let name = label(&item.title);
        name.add_css_class("section");
        name.set_max_width_chars(17);
        let meta = label(if item.source == SourceKind::Apt { &item.category } else { "Flatpak" });
        meta.add_css_class("muted");
        meta.set_max_width_chars(17);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.append(&name);
        text.append(&meta);
        top.append(&text);
        card.append(&top);
        let summary = wrapped_label(&item.summary);
        summary.set_lines(2);
        summary.set_ellipsize(gtk::pango::EllipsizeMode::End);
        summary.set_max_width_chars(22);
        summary.set_vexpand(true);
        summary.set_yalign(0.);
        summary.add_css_class("muted");
        card.append(&summary);
        card.set_tooltip_text(Some(&format!("{} · {}\n{}", item.title, item.id, item.summary)));
    } else {
        card.append(&info);
    }

    let action_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    action_box.set_valign(gtk::Align::Center);
    if item.installed && item.protected {
        action_box.append(&pill("Protected", ""));
    } else if item.installed {
        let id = item.id.clone();
        let source = item.source;
        let op = run_op.clone();
        button(&action_box, "Remove", move || {
            let args = match source {
                SourceKind::Apt => vec!["remove".to_owned(), id.clone()],
                SourceKind::Flatpak => vec!["flatpak-remove".to_owned(), id.clone()],
            };
            op(args, format!("Removing {id}…"));
        });
    } else {
        let id = item.id.clone();
        let source = item.source;
        let remote = if item.remote.is_empty() {
            "flathub".to_owned()
        } else {
            item.remote.clone()
        };
        let op = run_op.clone();
        action_box.add_css_class("install");
        button(&action_box, "Install", move || {
            let args = match source {
                SourceKind::Apt => vec!["install".to_owned(), id.clone()],
                SourceKind::Flatpak => {
                    vec!["flatpak-install".to_owned(), remote.clone(), id.clone()]
                }
            };
            op(args, format!("Installing {id}…"));
        });
    }
    if tile {
        let actions = row();
        let details = gtk::Button::with_label("Details");
        let app = item.clone();
        details.connect_clicked(move |btn| {
            if let Some(parent) = btn.root().and_downcast::<gtk::Window>() {
                show_details(&parent, &app);
            }
        });
        actions.append(&details);
        action_box.set_hexpand(true);
        actions.append(&action_box);
        card.append(&actions);
    } else {
        card.append(&action_box);
    }
    card
}

fn shelf(parent: &gtk::Box, title: &str, entries: &[CatalogEntry], op: &Rc<dyn Fn(Vec<String>, String)>) {
    let heading = label(title);
    heading.add_css_class("shelf");
    parent.append(&heading);
    let grid = gtk::FlowBox::builder().homogeneous(true)
        .min_children_per_line(1).max_children_per_line(6)
        .selection_mode(gtk::SelectionMode::None).build();
    grid.add_css_class("catalog");
    parent.append(&grid);
    let more = gtk::Button::new();
    parent.append(&more);
    let entries = entries.to_vec();
    let offset = std::cell::Cell::new(0);
    let op = op.clone();
    more.connect_clicked(move |btn| {
        let end = (offset.get() + 24).min(entries.len());
        for item in &entries[offset.get()..end] {
            grid.insert(&entry_card(item, &op, true), -1);
        }
        offset.set(end);
        btn.set_visible(end < entries.len());
        btn.set_label(&format!("Show more  ·  {end} of {}", entries.len()));
    });
    more.emit_clicked();
}

fn show_details(parent: &gtk::Window, item: &CatalogEntry) {
    let win = gtk::Window::builder().transient_for(parent).modal(true)
        .title("App details").default_width(510).default_height(380).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("workspace");
    body.add_css_class("page");
    win.set_child(Some(&body));
    let name = wrapped_label(&item.title);
    name.add_css_class("heading");
    body.append(&name);
    let meta = wrapped_label(&format!("{}   ·   {}   ·   {}   {}", item.source.label(), item.id,
        item.version, if item.installed { "Installed" } else { "" }));
    meta.set_selectable(true);
    meta.add_css_class("muted");
    body.append(&meta);
    let desc = wrapped_label(&item.summary);
    desc.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    desc.set_selectable(true);
    desc.set_yalign(0.);
    scroll(&body, &desc);
    let close = gtk::Button::with_label("Close");
    close.set_halign(gtk::Align::End);
    close.connect_clicked(glib::clone!(#[weak] win, move |_| win.close()));
    body.append(&close);
    win.present();
    let app = item.clone();
    glib::spawn_future_local(async move {
        if let Ok(Some(text)) = gio::spawn_blocking(move || pkg::package_details(&app)).await {
            desc.set_label(&text);
        }
    });
}
