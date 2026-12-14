use super::*;
use std::{cell::RefCell, rc::Rc};

async fn choose(win: &Window, save: bool) -> Option<PathBuf> {
    let dialog = gtk::FileChooserNative::new(
        Some(if save { "Save As" } else { "Open" }),
        Some(win),
        if save {
            gtk::FileChooserAction::Save
        } else {
            gtk::FileChooserAction::Open
        },
        None,
        None,
    );
    if save {
        dialog.set_current_name("Untitled.txt");
    }
    if dialog.run_future().await != gtk::ResponseType::Accept {
        return None;
    }
    dialog.file()?.path()
}

fn open_button(win: &Window, bar: &gtk::Box, mode: &'static str, status: &gtk::Label) {
    let weak = win.downgrade();
    let status = status.clone();
    let open = move || {
        let Some(win) = weak.upgrade() else { return };
        let status = status.clone();
        glib::spawn_future_local(async move {
            if let Some(path) = choose(&win, false).await
                && let Err(e) = spawn(mode, Some(&path))
            {
                status.set_label(&e.to_string());
            }
        });
    };
    button(bar, "Open", open.clone());
    shortcut(win, "open", &["<Ctrl>o"], open);
}

#[derive(Default)]
struct Document {
    path: Option<PathBuf>,
    etag: Option<glib::GString>,
}
impl Document {
    fn load(path: PathBuf) -> Result<(Self, String), String> {
        let meta = path.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
            return Err("Open a regular text file up to 8 MiB.".into());
        }
        let (bytes, etag) = gio::File::for_path(&path)
            .load_contents(gio::Cancellable::NONE)
            .map_err(|e| e.to_string())?;
        let text = std::str::from_utf8(&bytes).map_err(|_| "Only UTF-8 text is supported.")?;
        if text.contains('\0') {
            return Err("This file contains binary data.".into());
        }
        Ok((
            Self {
                path: Some(path),
                etag,
            },
            text.to_owned(),
        ))
    }
    fn save(&mut self, path: PathBuf, text: &str) -> Result<(), glib::Error> {
        let expected = if self.path.as_ref() == Some(&path) {
            self.etag.as_deref()
        } else {
            None
        };
        let tag = gio::File::for_path(&path).replace_contents(
            text.as_bytes(),
            expected,
            false,
            gio::FileCreateFlags::NONE,
            gio::Cancellable::NONE,
        )?;
        self.path = Some(path);
        self.etag = tag;
        Ok(())
    }
}

pub fn editor(win: &Window, root: &gtk::Box, prefs: &gio::Settings, path: Option<PathBuf>) {
    let bar = toolbar(root, "Text Editor");
    let view = gtk::TextView::builder()
        .monospace(true)
        .left_margin(18)
        .right_margin(18)
        .top_margin(16)
        .bottom_margin(16)
        .build();
    scroll(root, &view);
    let status = status(root);
    let buffer = view.buffer();
    let mut doc = Document::default();
    if let Some(path) = path {
        match Document::load(path) {
            Ok((loaded, text)) => {
                status.set_label(&loaded.path.as_ref().unwrap().to_string_lossy());
                doc = loaded;
                buffer.set_text(&text);
            }
            Err(e) => status.set_label(&format!("Open failed — {e}")),
        }
    } else {
        status.set_label("Untitled   ·   UTF-8");
    }
    buffer.set_modified(false);
    let document = Rc::new(RefCell::new(doc));
    let title = {
        let document = document.clone();
        let weak = win.downgrade();
        move |buf: &gtk::TextBuffer| {
            if let Some(win) = weak.upgrade() {
                let doc = document.borrow();
                let name = doc
                    .path
                    .as_deref()
                    .and_then(Path::file_name)
                    .unwrap_or("Untitled".as_ref())
                    .to_string_lossy();
                win.set_title(Some(&format!(
                    "{}{name} — Text Editor",
                    if buf.is_modified() { "*" } else { "" }
                )));
            }
        }
    };
    title(&buffer);
    buffer.connect_modified_changed(title.clone());
    button(&bar, "New", || {
        let _ = spawn("editor", None);
    });
    open_button(win, &bar, "editor", &status);
    for (name, save_as, accel, id) in [
        ("Save", false, "<Ctrl>s", "save"),
        ("Save As", true, "<Ctrl><Shift>s", "save-as"),
    ] {
        let weak = win.downgrade();
        let document = document.clone();
        let buffer = buffer.clone();
        let status = status.clone();
        let title = title.clone();
        let save = move || {
            let Some(win) = weak.upgrade() else { return };
            let document = document.clone();
            let buffer = buffer.clone();
            let status = status.clone();
            let title = title.clone();
            glib::spawn_future_local(async move {
                let current = document.borrow().path.clone();
                let path = if save_as || current.is_none() {
                    choose(&win, true).await
                } else {
                    current
                };
                let Some(path) = path else { return };
                let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
                let result = document.borrow_mut().save(path.clone(), &text);
                match result {
                    Ok(()) => {
                        buffer.set_modified(false);
                        title(&buffer);
                        status.set_label(&format!("Saved   ·   {}", path.display()));
                    }
                    Err(e) => status.set_label(&format!("Could not save — {e}")),
                }
            });
        };
        button(&bar, name, save.clone());
        shortcut(win, id, &[accel], save);
    }
    let wrap = gtk::CheckButton::with_label("Wrap");
    bar.append(&wrap);
    prefs.bind("wrap-lines", &wrap, "active").build();
    let apply = {
        let view = view.clone();
        move |b: &gtk::CheckButton| {
            view.set_wrap_mode(if b.is_active() {
                gtk::WrapMode::WordChar
            } else {
                gtk::WrapMode::None
            })
        }
    };
    apply(&wrap);
    wrap.connect_toggled(apply);
    win.connect_close_request(move |win| {
        if !buffer.is_modified() {
            return glib::Propagation::Proceed;
        }
        let dialog = gtk::MessageDialog::builder()
            .transient_for(win)
            .modal(true)
            .text("Discard unsaved changes?")
            .secondary_text("Choose Cancel to return to the editor and save your work.")
            .build();
        dialog.add_buttons(&[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Discard", gtk::ResponseType::Reject),
        ]);
        dialog.set_default_response(gtk::ResponseType::Cancel);
        let win = win.clone();
        let buffer = buffer.clone();
        dialog.connect_response(move |d, r| {
            d.close();
            if r == gtk::ResponseType::Reject {
                buffer.set_modified(false);
                win.close();
            }
        });
        dialog.present();
        glib::Propagation::Stop
    });
    view.grab_focus();
}

pub fn viewer(win: &Window, root: &gtk::Box, path: Option<PathBuf>) {
    let bar = toolbar(root, "Image Viewer");
    let picture = gtk::Picture::new();
    picture.set_can_shrink(true);
    scroll(root, &picture);
    let status = status(root);
    open_button(win, &bar, "photos", &status);
    let Some(path) = path else {
        status.set_label("Choose Open to view a local image.");
        return;
    };
    if !path.is_file() {
        status.set_label("Select a regular image file.");
        return;
    }
    match gtk::gdk::Texture::from_file(&gio::File::for_path(&path)) {
        Ok(image) => {
            picture.set_paintable(Some(&image));
            status.set_label(&format!(
                "{} × {} px   ·   {}",
                image.width(),
                image.height(),
                path.display()
            ));
            button(&bar, "Actual size", {
                let p = picture.clone();
                move || p.set_can_shrink(false)
            });
            button(&bar, "Fit", move || picture.set_can_shrink(true));
        }
        Err(e) => status.set_label(&format!("Cannot display this image — {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_round_trip_and_external_edit() {
        let (file, stream) = gio::File::new_tmp(Some("gyos-editor-XXXXXX")).unwrap();
        stream.close(gio::Cancellable::NONE).unwrap();
        let path = file.path().unwrap();
        let mut doc = Document::default();
        doc.save(path.clone(), "Hello ✓").unwrap();
        let (mut loaded, text) = Document::load(path.clone()).unwrap();
        assert_eq!(text, "Hello ✓");
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&path, "Changed elsewhere").unwrap();
        assert!(loaded.save(path.clone(), "Overwrite").is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "Changed elsewhere");
        file.delete(gio::Cancellable::NONE).unwrap();
    }
}
