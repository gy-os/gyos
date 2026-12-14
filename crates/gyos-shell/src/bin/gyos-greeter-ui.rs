//! Native GTK4 greetd login screen for GYos with automatic local user discovery.
use gtk::{gio, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::process::Command;
use std::rc::Rc;

const GREETER_CSS: &str = r#"
window.greeter-root {
  background-color: #050505;
  background-image: radial-gradient(circle at 50% 25%, rgba(255,255,255,0.06), transparent 62%);
  color: #fafafa;
}
.greeter-clock {
  font-size: 48px;
  font-weight: 700;
  color: #fafafa;
  font-variant-numeric: tabular-nums;
}
.greeter-date {
  font-size: 14px;
  color: #a1a1aa;
}
.greeter-card {
  background-color: #111111;
  border: 1px solid #27272a;
  border-radius: 14px;
  padding: 28px 30px;
  min-width: 360px;
}
.greeter-title {
  font-size: 18px;
  font-weight: 700;
  color: #fafafa;
}
.greeter-muted {
  color: #a1a1aa;
  font-size: 13px;
}
.greeter-error {
  color: #f87171;
  font-size: 13px;
}
.greeter-user-pill {
  background-color: #171717;
  color: #d4d4d8;
  border: 1px solid #27272a;
  border-radius: 999px;
  padding: 6px 14px;
}
.greeter-user-pill:hover {
  background-color: #242424;
  border-color: #52525b;
}
.greeter-user-pill:checked {
  background-image: none;
  background-color: #fafafa;
  color: #0a0a0a;
  border-color: #fafafa;
  font-weight: 700;
}
.greeter-entry {
  background-color: #171717;
  color: #fafafa;
  border: 1px solid #27272a;
  border-radius: 8px;
  padding: 9px 12px;
}
.greeter-entry:focus-within {
  border-color: #fafafa;
}
.greeter-primary {
  background-image: none;
  background-color: #fafafa;
  color: #0a0a0a;
  border: 1px solid #fafafa;
  border-radius: 8px;
  padding: 9px 18px;
  font-weight: 700;
}
.greeter-primary:hover {
  background-image: none;
  background-color: #e4e4e7;
}
.greeter-subtle {
  background-color: #171717;
  color: #d4d4d8;
  border: 1px solid #27272a;
  border-radius: 8px;
  padding: 6px 12px;
}
.greeter-subtle:hover {
  background-color: #242424;
  border-color: #52525b;
}
.greeter-corner dropdown > button {
  background-color: #111111;
  color: #a1a1aa;
  border: 1px solid #27272a;
  border-radius: 8px;
  padding: 5px 10px;
}
.greeter-corner dropdown popover > contents {
  background-color: #111111;
  color: #fafafa;
  border: 1px solid #27272a;
}
.greeter-root button { border: none; box-shadow: none; background-image: none; }
.greeter-root button:focus-visible { outline: 2px solid #fafafa; }
"#;

#[derive(Clone, Debug, PartialEq, Eq)]
struct UserAccount {
    username: String,
    display_name: String,
}

fn parse_passwd_users(passwd_content: &str) -> Vec<UserAccount> {
    let mut users = Vec::new();
    for line in passwd_content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split(':').collect();
        if cols.len() < 7 {
            continue;
        }
        let username = cols[0].trim();
        let Ok(uid) = cols[2].trim().parse::<u32>() else {
            continue;
        };
        let shell = cols[6].trim();
        if !(1000..65534).contains(&uid) {
            continue;
        }
        if shell.ends_with("/nologin") || shell.ends_with("/false") || shell.is_empty() {
            continue;
        }
        let gecos = cols[4].split(',').next().unwrap_or("").trim();
        let display_name = if gecos.is_empty() {
            username.to_owned()
        } else {
            gecos.to_owned()
        };
        users.push(UserAccount {
            username: username.to_owned(),
            display_name,
        });
    }
    users
}

fn load_sessions() -> Vec<String> {
    let mut list = Vec::new();
    if let Ok(content) = fs::read_to_string("/etc/greetd/environments") {
        for line in content.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                list.push(trimmed.to_owned());
            }
        }
    }
    if list.is_empty() {
        list.push("/usr/local/bin/gyos-session".to_owned());
    }
    list
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let start = json.find(&needle)?;
    let rest = &json[start + needle.len()..];
    let colon = rest.find(':')?;
    let mut chars = rest[colon + 1..].trim_start().chars();
    if chars.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in chars {
        if escaped {
            match ch {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn greetd_roundtrip(stream: &mut UnixStream, payload: &str) -> Result<String, String> {
    let bytes = payload.as_bytes();
    let len = u32::try_from(bytes.len()).map_err(|_| "Payload too large".to_owned())?;
    stream
        .write_all(&len.to_le_bytes())
        .map_err(|e| format!("IPC write failed: {e}"))?;
    stream
        .write_all(bytes)
        .map_err(|e| format!("IPC write failed: {e}"))?;

    let mut len_buf = [0u8; 4];
    stream
        .read_exact(&mut len_buf)
        .map_err(|e| format!("IPC read failed: {e}"))?;
    let resp_len = u32::from_le_bytes(len_buf) as usize;
    if resp_len > 1_048_576 {
        return Err("Unexpected greetd response length".to_owned());
    }
    let mut buf = vec![0u8; resp_len];
    stream
        .read_exact(&mut buf)
        .map_err(|e| format!("IPC read failed: {e}"))?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn perform_greetd_login(username: &str, password: &str, session_cmd: &str) -> Result<(), String> {
    let sock_path = std::env::var("GREETD_SOCK")
        .map_err(|_| "Preview mode: greetd socket is not connected.".to_owned())?;
    let mut stream =
        UnixStream::connect(&sock_path).map_err(|e| format!("Unable to reach greetd: {e}"))?;

    let create_req = format!(
        "{{\"type\":\"create_session\",\"username\":{}}}",
        escape_json(username)
    );
    let mut resp = greetd_roundtrip(&mut stream, &create_req)?;

    loop {
        let kind = extract_json_string(&resp, "type").unwrap_or_default();
        match kind.as_str() {
            "success" => break,
            "auth_message" => {
                let msg_type = extract_json_string(&resp, "auth_message_type").unwrap_or_default();
                let answer = if msg_type == "secret" || msg_type == "visible" {
                    Some(password.to_owned())
                } else {
                    None
                };
                let post_req = match answer {
                    Some(val) => format!(
                        "{{\"type\":\"post_auth_message_response\",\"response\":{}}}",
                        escape_json(&val)
                    ),
                    None => "{\"type\":\"post_auth_message_response\"}".to_owned(),
                };
                resp = greetd_roundtrip(&mut stream, &post_req)?;
            }
            "error" => {
                let desc = extract_json_string(&resp, "description")
                    .unwrap_or_else(|| "Authentication failed.".to_owned());
                let _ = greetd_roundtrip(&mut stream, "{\"type\":\"cancel_session\"}");
                return Err(desc);
            }
            _ => {
                let _ = greetd_roundtrip(&mut stream, "{\"type\":\"cancel_session\"}");
                return Err("Unexpected response from greetd.".to_owned());
            }
        }
    }

    let start_req = format!(
        "{{\"type\":\"start_session\",\"cmd\":[{}]}}",
        escape_json(session_cmd)
    );
    let start_resp = greetd_roundtrip(&mut stream, &start_req)?;
    if extract_json_string(&start_resp, "type").as_deref() == Some("success") {
        Ok(())
    } else {
        let desc = extract_json_string(&start_resp, "description")
            .unwrap_or_else(|| "Unable to start desktop session.".to_owned());
        Err(desc)
    }
}

fn main() -> glib::ExitCode {
    let preview = std::env::args().any(|a| a == "--preview");
    let app = gtk::Application::builder()
        .application_id("org.gyos.Greeter")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(move |app| build_ui(app, preview));
    app.run_with_args(&["gyos-greeter-ui"])
}

fn build_ui(app: &gtk::Application, preview: bool) {
    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .title("GYos Login")
        .decorated(false)
        .default_width(1280)
        .default_height(800)
        .build();
    win.add_css_class("greeter-root");
    if !preview {
        win.fullscreen();
    }

    let provider = gtk::CssProvider::new();
    provider.load_from_data(GREETER_CSS);
    gtk::style_context_add_provider_for_display(
        &WidgetExt::display(&win),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    let users = fs::read_to_string("/etc/passwd")
        .ok()
        .map(|raw| parse_passwd_users(&raw))
        .unwrap_or_default();
    let sessions = load_sessions();

    let outer = gtk::Box::new(gtk::Orientation::Vertical, 12);
    outer.set_margin_top(36);
    outer.set_margin_bottom(24);
    outer.set_margin_start(32);
    outer.set_margin_end(32);
    win.set_child(Some(&outer));

    // Clock header
    let clock_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    clock_box.set_halign(gtk::Align::Center);
    let clock_label = gtk::Label::new(None);
    clock_label.add_css_class("greeter-clock");
    let date_label = gtk::Label::new(None);
    date_label.add_css_class("greeter-date");
    clock_box.append(&clock_label);
    clock_box.append(&date_label);
    outer.append(&clock_box);

    let update_clock = {
        let c = clock_label.clone();
        let d = date_label.clone();
        move || {
            if let Ok(now) = glib::DateTime::now_local() {
                if let Ok(t) = now.format("%H:%M") {
                    c.set_label(&t);
                }
                if let Ok(ds) = now.format("%A, %d %B %Y") {
                    d.set_label(&ds);
                }
            }
        }
    };
    update_clock();
    glib::timeout_add_seconds_local(15, move || {
        update_clock();
        glib::ControlFlow::Continue
    });

    // Centered login card
    let center_box = gtk::Box::new(gtk::Orientation::Vertical, 16);
    center_box.set_valign(gtk::Align::Center);
    center_box.set_halign(gtk::Align::Center);
    center_box.set_vexpand(true);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 14);
    card.add_css_class("greeter-card");

    let logo = gtk::Image::from_icon_name("org.gyos.logo");
    logo.set_pixel_size(56);
    logo.set_halign(gtk::Align::Center);
    card.append(&logo);

    let heading = gtk::Label::new(Some("Sign in to GYos"));
    heading.add_css_class("greeter-title");
    card.append(&heading);

    let selected_user = Rc::new(RefCell::new(
        users
            .first()
            .map(|u| u.username.clone())
            .unwrap_or_default(),
    ));
    let other_mode = Rc::new(Cell::new(users.is_empty()));

    let pills_flow = gtk::FlowBox::new();
    pills_flow.set_selection_mode(gtk::SelectionMode::None);
    pills_flow.set_halign(gtk::Align::Center);
    pills_flow.set_row_spacing(6);
    pills_flow.set_column_spacing(8);
    card.append(&pills_flow);

    let user_entry = gtk::Entry::builder()
        .placeholder_text("Username")
        .visible(users.is_empty())
        .build();
    user_entry.add_css_class("greeter-entry");
    card.append(&user_entry);

    let pass_entry = gtk::PasswordEntry::builder()
        .placeholder_text("Password")
        .show_peek_icon(true)
        .build();
    pass_entry.add_css_class("greeter-entry");
    card.append(&pass_entry);

    let status_label = gtk::Label::new(Some(""));
    status_label.add_css_class("greeter-error");
    status_label.set_wrap(true);
    card.append(&status_label);

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let switch_btn = gtk::Button::with_label("Other user");
    switch_btn.add_css_class("greeter-subtle");
    switch_btn.set_visible(!users.is_empty());
    let login_btn = gtk::Button::with_label("Sign in");
    login_btn.add_css_class("greeter-primary");
    login_btn.set_hexpand(true);
    actions.append(&switch_btn);
    actions.append(&login_btn);
    card.append(&actions);

    center_box.append(&card);
    outer.append(&center_box);

    // Populate user pills
    let pill_buttons: Rc<RefCell<Vec<(String, gtk::ToggleButton)>>> =
        Rc::new(RefCell::new(Vec::new()));
    for (idx, account) in users.iter().enumerate() {
        let label = if account.display_name == account.username {
            account.username.clone()
        } else {
            format!("{} ({})", account.display_name, account.username)
        };
        let btn = gtk::ToggleButton::with_label(&label);
        btn.add_css_class("greeter-user-pill");
        if idx == 0 {
            btn.set_active(true);
        }
        pills_flow.insert(&btn, -1);
        pill_buttons
            .borrow_mut()
            .push((account.username.clone(), btn.clone()));

        let uname = account.username.clone();
        let selected_user = selected_user.clone();
        let other_mode = other_mode.clone();
        let user_entry = user_entry.clone();
        let pass_entry = pass_entry.clone();
        let status_label = status_label.clone();
        let all_pills = pill_buttons.clone();
        btn.connect_toggled(move |this| {
            if !this.is_active() {
                return;
            }
            for (name, other) in all_pills.borrow().iter() {
                if name != &uname {
                    other.set_active(false);
                }
            }
            *selected_user.borrow_mut() = uname.clone();
            other_mode.set(false);
            user_entry.set_visible(false);
            status_label.set_label("");
            pass_entry.grab_focus();
        });
    }

    {
        let other_mode = other_mode.clone();
        let user_entry = user_entry.clone();
        let pass_entry = pass_entry.clone();
        let pill_buttons = pill_buttons.clone();
        let status_label = status_label.clone();
        switch_btn.connect_clicked(move |btn| {
            let next = !other_mode.get();
            other_mode.set(next);
            user_entry.set_visible(next);
            status_label.set_label("");
            if next {
                for (_, p) in pill_buttons.borrow().iter() {
                    p.set_active(false);
                }
                btn.set_label("Saved users");
                user_entry.set_text("");
                user_entry.grab_focus();
            } else {
                btn.set_label("Other user");
                if let Some((_, first)) = pill_buttons.borrow().first() {
                    first.set_active(true);
                }
                pass_entry.grab_focus();
            }
        });
    }

    // Bottom corner: discreet session dropdown + power buttons
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    footer.add_css_class("greeter-corner");
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    footer.append(&spacer);

    let session_refs: Vec<&str> = sessions.iter().map(String::as_str).collect();
    let session_dropdown = gtk::DropDown::from_strings(&session_refs);
    session_dropdown.set_selected(0);
    session_dropdown.set_tooltip_text(Some("Desktop session"));
    footer.append(&session_dropdown);

    let restart_btn = gtk::Button::with_label("Restart");
    restart_btn.add_css_class("greeter-subtle");
    restart_btn.connect_clicked(move |_| {
        if !preview {
            let _ = Command::new("systemctl").arg("reboot").spawn();
        }
    });
    let shutdown_btn = gtk::Button::with_label("Shut down");
    shutdown_btn.add_css_class("greeter-subtle");
    shutdown_btn.connect_clicked(move |_| {
        if !preview {
            let _ = Command::new("systemctl").arg("poweroff").spawn();
        }
    });
    footer.append(&restart_btn);
    footer.append(&shutdown_btn);
    outer.append(&footer);

    let busy = Rc::new(Cell::new(false));
    let submit_login: Rc<dyn Fn()> = {
        let busy = busy.clone();
        let selected_user = selected_user.clone();
        let other_mode = other_mode.clone();
        let user_entry = user_entry.clone();
        let pass_entry = pass_entry.clone();
        let status_label = status_label.clone();
        let login_btn = login_btn.clone();
        let sessions = sessions.clone();
        let session_dropdown = session_dropdown.clone();
        let win = win.downgrade();
        Rc::new(move || {
            if busy.get() {
                return;
            }
            let username = if other_mode.get() {
                user_entry.text().trim().to_owned()
            } else {
                selected_user.borrow().clone()
            };
            if username.is_empty() {
                status_label.set_label("Select or enter a username.");
                return;
            }
            let password = pass_entry.text().to_string();
            let idx = session_dropdown.selected() as usize;
            let session_cmd = sessions
                .get(idx)
                .cloned()
                .unwrap_or_else(|| "/usr/local/bin/gyos-session".to_owned());

            busy.set(true);
            login_btn.set_sensitive(false);
            status_label.set_label("");
            let busy = busy.clone();
            let pass_entry = pass_entry.clone();
            let status_label = status_label.clone();
            let login_btn = login_btn.clone();
            let win = win.clone();
            glib::spawn_future_local(async move {
                let res = gio::spawn_blocking(move || {
                    perform_greetd_login(&username, &password, &session_cmd)
                })
                .await
                .unwrap_or_else(|_| Err("Login task failed.".to_owned()));

                busy.set(false);
                login_btn.set_sensitive(true);
                match res {
                    Ok(()) => {
                        if let Some(w) = win.upgrade() {
                            w.close();
                        }
                    }
                    Err(msg) => {
                        pass_entry.set_text("");
                        pass_entry.grab_focus();
                        status_label.set_label(&msg);
                    }
                }
            });
        })
    };

    {
        let submit = submit_login.clone();
        login_btn.connect_clicked(move |_| submit());
    }
    {
        let submit = submit_login.clone();
        pass_entry.connect_activate(move |_| submit());
    }
    {
        let pass_entry = pass_entry.clone();
        user_entry.connect_activate(move |_| {
            pass_entry.grab_focus();
        });
    }

    win.present();
    if other_mode.get() {
        user_entry.grab_focus();
    } else {
        pass_entry.grab_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_login_users_from_passwd() {
        let sample = "\
root:x:0:0:root:/root:/bin/bash
daemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin
_greetd:x:108:114::/run/greetd:/usr/sbin/nologin
nobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin
jonas:x:1000:1000:Jonas Test,,,:/home/jonas:/bin/bash
alice:x:1001:1001::/home/alice:/bin/zsh
";
        let users = parse_passwd_users(sample);
        assert_eq!(
            users,
            vec![
                UserAccount {
                    username: "jonas".to_owned(),
                    display_name: "Jonas Test".to_owned(),
                },
                UserAccount {
                    username: "alice".to_owned(),
                    display_name: "alice".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn extracts_and_escapes_greetd_json() {
        assert_eq!(escape_json("a\"b\\c"), "\"a\\\"b\\\\c\"");
        let msg = r#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password: "}"#;
        assert_eq!(extract_json_string(msg, "type").as_deref(), Some("auth_message"));
        assert_eq!(
            extract_json_string(msg, "auth_message_type").as_deref(),
            Some("secret")
        );
    }
}
