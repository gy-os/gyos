use super::*;
use std::{
    cell::{Cell, RefCell},
    fs,
    rc::Rc,
};

struct Browser {
    dir: RefCell<PathBuf>,
    paths: RefCell<Vec<PathBuf>>,
    history: RefCell<Vec<PathBuf>>,
    list: gtk::ListBox,
    path: gtk::Entry,
    search: gtk::SearchEntry,
    status: gtk::Label,
    prefs: gio::Settings,
    generation: Cell<u64>,
}

impl Browser {
    fn navigate(self: &Rc<Self>, path: PathBuf, remember: bool) {
        let next = self.generation.get() + 1;
        self.generation.set(next);
        let b = self.clone();
        let hidden = self.prefs.boolean("hidden-files");
        let query = self.search.text().to_lowercase();
        let target = path.clone();
        self.status.set_label("Loading…");
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                let mut entries = Vec::new();
                for entry in fs::read_dir(target)? {
                    let entry = entry?;
                    let name = entry.file_name().to_string_lossy().to_string();
                    if !hidden && name.starts_with('.') {
                        continue;
                    }
                    entries.push((!entry.path().is_dir(), name.to_lowercase(), entry.path()));
                }
                entries.sort();
                Ok::<_, std::io::Error>(entries)
            })
            .await;
            if next != b.generation.get() {
                return;
            }
            let entries = match result {
                Ok(Ok(e)) => e,
                Ok(Err(e)) => {
                    b.status.set_label(&e.to_string());
                    return;
                }
                Err(_) => {
                    b.status.set_label("Cannot read this folder.");
                    return;
                }
            };
            let previous = b.dir.replace(path.clone());
            if previous != path {
                if remember {
                    b.history.borrow_mut().push(previous);
                }
                b.search.set_text("");
                b.list.set_filter_func(|_| true);
            }
            b.path.set_text(&path.to_string_lossy());
            while let Some(c) = b.list.first_child() {
                b.list.remove(&c);
            }
            let mut paths = b.paths.borrow_mut();
            paths.clear();
            for (file, _, path) in entries {
                let r = row();
                r.append(&gtk::Image::from_icon_name(if file {
                    "text-x-generic-symbolic"
                } else {
                    "org.gyos.files"
                }));
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                r.append(&label(&name));
                let kind = gtk::Label::new(Some(if file { "File" } else { "Folder" }));
                kind.add_css_class("muted");
                r.append(&kind);
                b.list.append(&r);
                paths.push(path);
            }
            b.status.set_label(&format!("{} items", paths.len()));
            drop(paths);
            if !query.is_empty() || !b.search.text().is_empty() {
                b.filter();
            }
        });
    }
    fn filter(&self) {
        let text = self.search.text().to_lowercase();
        let matches: Vec<_> = self
            .paths
            .borrow()
            .iter()
            .map(|p| {
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase()
                    .contains(&text)
            })
            .collect();
        self.list
            .set_filter_func(move |r| matches.get(r.index() as usize).copied().unwrap_or(false));
    }
    fn refresh(self: &Rc<Self>) {
        let path = self.dir.borrow().clone();
        self.navigate(path, false);
    }
    fn open(self: &Rc<Self>, path: PathBuf) {
        if path.is_dir() {
            self.navigate(path, true);
            return;
        }
        if !path.is_file() {
            self.status.set_label("Choose a regular file or folder.");
            return;
        }
        let (mime, _) = gio::content_type_guess(Some(&path), None);
        let result = if mime.starts_with("text/") || mime == "application/json" {
            spawn("editor", Some(&path))
        } else if mime.starts_with("image/") {
            spawn("photos", Some(&path))
        } else {
            gio::AppInfo::launch_default_for_uri(
                &gio::File::for_path(path).uri(),
                None::<&gio::AppLaunchContext>,
            )
        };
        if let Err(e) = result {
            self.status.set_label(&e.to_string());
        }
    }
    fn name(self: &Rc<Self>, win: &Window, rename: bool) {
        let old = if rename {
            let Some(r) = self.list.selected_row() else {
                self.status.set_label("Select an item first.");
                return;
            };
            self.paths.borrow().get(r.index() as usize).cloned()
        } else {
            None
        };
        let dialog = gtk::Dialog::with_buttons(
            Some(if rename { "Rename" } else { "New folder" }),
            Some(win),
            gtk::DialogFlags::MODAL,
            &[
                ("Cancel", gtk::ResponseType::Cancel),
                ("OK", gtk::ResponseType::Accept),
            ],
        );
        let entry = gtk::Entry::builder()
            .activates_default(true)
            .width_chars(32)
            .build();
        if let Some(p) = &old {
            entry.set_text(&p.file_name().unwrap_or_default().to_string_lossy());
        }
        dialog.set_default_response(gtk::ResponseType::Accept);
        dialog.content_area().append(&entry);
        let b = self.clone();
        dialog.connect_response(move |d, response| {
            if response == gtk::ResponseType::Accept {
                let name = entry.text();
                if name.is_empty() || name.contains('/') || matches!(name.as_str(), "." | "..") {
                    b.status.set_label("Enter a single file or folder name.");
                } else {
                    let dest = b.dir.borrow().join(name.as_str());
                    let result = if let Some(old) = &old {
                        gio::File::for_path(old)
                            .move_(
                                &gio::File::for_path(dest),
                                gio::FileCopyFlags::NOFOLLOW_SYMLINKS,
                                gio::Cancellable::NONE,
                                None,
                            )
                            .map_err(|e| e.to_string())
                    } else {
                        fs::create_dir(dest).map_err(|e| e.to_string())
                    };
                    match result {
                        Ok(()) => b.refresh(),
                        Err(e) => b.status.set_label(&e),
                    }
                }
            }
            d.close();
        });
        dialog.present();
    }
}

pub fn build(win: &Window, root: &gtk::Box, prefs: &gio::Settings, path: Option<PathBuf>) {
    let bar = toolbar(root, "Files");
    let nav = row();
    nav.add_css_class("toolbar");
    root.append(&nav);
    let list = gtk::ListBox::new();
    list.set_activate_on_single_click(false);
    let layout = row();
    root.append(&layout);
    let places = gtk::Box::new(gtk::Orientation::Vertical, 4);
    places.add_css_class("places");
    places.set_hexpand(false);
    layout.append(&gtk::ScrolledWindow::builder().child(&places)
        .hscrollbar_policy(gtk::PolicyType::Never).hexpand(false).propagate_natural_width(true).build());
    scroll(&layout, &list);
    let b = Rc::new(Browser {
        dir: RefCell::new(glib::home_dir()),
        paths: RefCell::new(vec![]),
        history: RefCell::new(vec![]),
        list,
        path: gtk::Entry::builder().hexpand(true).build(),
        search: gtk::SearchEntry::builder()
            .placeholder_text("Search this folder")
            .build(),
        status: status(root),
        prefs: prefs.clone(),
        generation: Cell::new(0),
    });
    for (name, icon, path) in [
        ("Home", "user-home-symbolic", Some(glib::home_dir())),
        ("Desktop", "user-desktop-symbolic", glib::user_special_dir(glib::UserDirectory::Desktop)),
        ("Documents", "folder-documents-symbolic", glib::user_special_dir(glib::UserDirectory::Documents)),
        ("Downloads", "folder-download-symbolic", glib::user_special_dir(glib::UserDirectory::Downloads)),
        ("Pictures", "folder-pictures-symbolic", glib::user_special_dir(glib::UserDirectory::Pictures)),
        ("Music", "folder-music-symbolic", glib::user_special_dir(glib::UserDirectory::Music)),
        ("File system", "drive-harddisk-symbolic", Some(PathBuf::from("/"))),
    ] {
        let Some(path) = path else { continue };
        let link = gtk::Button::new();
        let content = row();
        content.append(&gtk::Image::from_icon_name(icon));
        content.append(&label(name));
        link.set_child(Some(&content));
        let browser = b.clone();
        link.connect_clicked(move |_| browser.navigate(path.clone(), true));
        places.append(&link);
    }
    let browser = b.clone();
    button(&places, "Open in Thunar", move || {
        if let Err(e) = std::process::Command::new("thunar").arg(&*browser.dir.borrow()).spawn() {
            browser.status.set_label(&e.to_string());
        }
    });
    nav.append(&b.path);
    nav.append(&b.search);
    let weak = Rc::downgrade(&b);
    b.list.connect_row_activated(move |_, r| {
        if let Some(b) = weak.upgrade() {
            let path = b.paths.borrow().get(r.index() as usize).cloned();
            if let Some(p) = path {
                b.open(p);
            }
        }
    });
    let weak = Rc::downgrade(&b);
    b.path.connect_activate(move |entry| {
        if let Some(b) = weak.upgrade() {
            let p = b.dir.borrow().join(entry.text().as_str());
            b.open(p);
        }
    });
    let weak = Rc::downgrade(&b);
    b.search.connect_search_changed(move |_| {
        if let Some(b) = weak.upgrade() {
            b.filter();
        }
    });
    let weak = Rc::downgrade(&b);
    prefs.connect_changed(Some("hidden-files"), move |_, _| {
        if let Some(b) = weak.upgrade() {
            b.refresh();
        }
    });
    button(&bar, "Back", {
        let b = b.clone();
        move || {
            let prev = b.history.borrow_mut().pop();
            if let Some(p) = prev {
                b.navigate(p, false);
            }
        }
    });
    button(&bar, "Up", {
        let b = b.clone();
        move || {
            let dir = b.dir.borrow().clone();
            if let Some(p) = dir.parent() {
                b.navigate(p.to_owned(), true);
            }
        }
    });
    button(&bar, "Home", {
        let b = b.clone();
        move || b.navigate(glib::home_dir(), true)
    });
    for (name, rename) in [("New folder", false), ("Rename", true)] {
        let weak = win.downgrade();
        let b = b.clone();
        button(&bar, name, move || {
            if let Some(w) = weak.upgrade() {
                b.name(&w, rename);
            }
        });
    }
    button(&bar, "Refresh", {
        let b = b.clone();
        move || b.refresh()
    });
    shortcut(win, "refresh", &["F5"], {
        let b = b.clone();
        move || b.refresh()
    });
    shortcut(win, "location", &["<Ctrl>l"], {
        let entry = b.path.clone();
        move || {
            entry.grab_focus();
        }
    });
    shortcut(win, "hidden", &["<Ctrl>h"], {
        let p = prefs.clone();
        move || {
            let _ = p.set_boolean("hidden-files", !p.boolean("hidden-files"));
        }
    });
    b.navigate(path.unwrap_or_else(glib::home_dir), false);
}
