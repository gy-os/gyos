use super::*;
use std::{cell::Cell, ffi::OsStr, rc::Rc, time::Instant};

#[derive(Debug, PartialEq)]
struct Event {
    message: String,
    percent: Option<f64>,
    error: bool,
}

fn parse(line: &str) -> Event {
    let mut fields = line.splitn(3, ':');
    let kind = fields.next().unwrap_or_default();
    if matches!(kind, "dlstatus" | "pmstatus" | "pmerror" | "pmconffile")
        && let (Some(name), Some(rest)) = (fields.next(), fields.next())
    {
        // Some dpkg records include an architecture after the package name.
        let mut parts = rest.splitn(3, ':');
        let mut number = parts.next().unwrap_or_default();
        let mut text = rest.split_once(':').map(|p| p.1).unwrap_or_default();
        if number.parse::<f64>().is_err() {
            number = parts.next().unwrap_or_default();
            text = parts.next().unwrap_or_default();
        }
        if let Ok(pct) = number.parse::<f64>()
            && (0.0..=100.0).contains(&pct)
        {
            let phase = match kind {
                "dlstatus" => "Download".to_owned(),
                "pmerror" => format!("Error · {name}"),
                "pmconffile" => format!("Configuration · {name}"),
                _ => format!("Packages · {name}"),
            };
            return Event {
                message: format!("{phase} · {text}"),
                percent: Some(pct),
                error: kind == "pmerror",
            };
        }
    }
    Event {
        message: line.to_owned(),
        percent: None,
        error: line.starts_with("E: ")
            || line.starts_with("error:")
            || line.starts_with("dpkg: error"),
    }
}

fn failure(code: i32, cause: &str) -> String {
    let hint = if code == 126 {
        "Authorization cancelled."
    } else if code == 127 {
        "Could not authorize the operation."
    } else if cause.contains("lock") && cause.contains("dpkg") {
        "Wait for the other package operation to finish, then retry."
    } else if cause.contains("No space left") {
        "Free disk space and retry."
    } else if cause.contains("404") || cause.contains("no installation candidate") {
        "Refresh the package index and check the package source."
    } else if cause.contains("resolve") || cause.contains("fetch") || cause.contains("connect") {
        "Check the connection and DNS, then refresh the package index."
    } else {
        "Review the activity log before retrying."
    };
    format!("{} (exit {code}). {hint}", cause.trim_end_matches('.'))
}

// One pipe preserves the order of diagnostics and progress without blocking GTK.
async fn stream(argv: &[&OsStr], mut report: impl FnMut(&Event)) -> Result<(), String> {
    let process = gio::Subprocess::newv(
        argv,
        gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_MERGE,
    )
    .map_err(|e| format!("Could not start package operation: {e}"))?;
    let pipe = process.stdout_pipe().ok_or("Missing activity stream.")?;
    let mut pending = Vec::new();
    let mut cause = None;
    let mut last = String::new();
    let mut emit = |bytes: &[u8]| {
        let line = String::from_utf8_lossy(bytes).replace('\0', "");
        let line = line.trim();
        if line.is_empty() || line == last {
            return;
        }
        let event = parse(line);
        if event.error && cause.is_none() {
            cause = Some(event.message.clone());
        }
        report(&event);
        last = line.to_owned();
    };
    loop {
        let chunk = pipe
            .read_bytes_future(8192, glib::Priority::DEFAULT)
            .await
            .map_err(|e| e.to_string())?;
        if chunk.is_empty() {
            break;
        }
        for &byte in chunk.as_ref() {
            if matches!(byte, b'\n' | b'\r') || pending.len() >= 16384 {
                emit(&pending);
                pending.clear();
            }
            if !matches!(byte, b'\n' | b'\r') {
                pending.push(byte);
            }
        }
    }
    emit(&pending);
    process.wait_future().await.map_err(|e| e.to_string())?;
    if process.is_successful() {
        return Ok(());
    }
    if !process.has_exited() {
        return Err("The package process stopped unexpectedly. Check the activity log.".into());
    }
    let detail = cause.as_deref().unwrap_or(if last.is_empty() {
        "Package operation failed"
    } else {
        &last
    });
    Err(failure(process.exit_status(), detail))
}

#[derive(Clone)]
pub struct Activity {
    panel: gtk::Box,
    title: gtk::Label,
    time: gtk::Label,
    detail: gtk::Label,
    progress: gtk::ProgressBar,
    log: gtk::TextView,
    expander: gtk::Expander,
    running: Rc<Cell<bool>>,
}

impl Activity {
    pub fn new(root: &gtk::Box) -> Self {
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
        panel.add_css_class("activity");
        panel.set_visible(false);
        root.append(&panel);
        let header = row();
        let title = label("");
        title.add_css_class("section");
        let time = gtk::Label::new(None);
        time.add_css_class("muted");
        header.append(&title);
        header.append(&time);
        let log = gtk::TextView::builder()
            .editable(false)
            .monospace(true)
            .wrap_mode(gtk::WrapMode::WordChar)
            .build();
        log.add_css_class("log-view");
        let buffer = log.buffer();
        let weak = log.downgrade();
        button(&header, "Copy log", move || {
            if let Some(view) = weak.upgrade() {
                WidgetExt::clipboard(&view).set_text(&buffer.text(
                    &buffer.start_iter(),
                    &buffer.end_iter(),
                    false,
                ));
            }
        });
        let close = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text("Dismiss")
            .build();
        let weak = panel.downgrade();
        close.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.hide();
            }
        });
        header.append(&close);
        panel.append(&header);
        let progress = gtk::ProgressBar::new();
        progress
            .bind_property("visible", &close, "visible")
            .invert_boolean()
            .sync_create()
            .build();
        panel.append(&progress);
        let detail = wrapped_label("");
        detail.set_selectable(true);
        detail.set_lines(3);
        detail.set_ellipsize(gtk::pango::EllipsizeMode::End);
        panel.append(&detail);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&log)
            .min_content_height(110)
            .build();
        let expander = gtk::Expander::builder()
            .label("Activity log")
            .child(&scroll)
            .build();
        panel.append(&expander);
        let running = Rc::new(Cell::new(false));
        if let Some(win) = root.root().and_downcast::<Window>() {
            let busy = running.clone();
            win.connect_close_request(move |_| {
                if busy.get() {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            });
        }
        Self {
            panel,
            title,
            time,
            detail,
            progress,
            log,
            expander,
            running,
        }
    }

    fn append(&self, line: &str) {
        let buffer = self.log.buffer();
        buffer.insert(&mut buffer.end_iter(), &format!("{line}\n"));
        if buffer.line_count() > 1200
            && let Some(mut cut) = buffer.iter_at_line(200)
        {
            buffer.delete(&mut buffer.start_iter(), &mut cut);
        }
        self.log
            .scroll_to_iter(&mut buffer.end_iter(), 0., false, 0., 1.);
    }

    pub async fn run(&self, args: &[String], summary: &str) -> bool {
        let mut argv: Vec<&OsStr> = vec![
            "pkexec".as_ref(),
            pkg::HELPER_PATH.as_ref(),
            "--progress".as_ref(),
        ];
        argv.extend(args.iter().map(OsStr::new));
        self.run_command(&argv, summary).await
    }

    pub(super) async fn run_command(&self, argv: &[&OsStr], summary: &str) -> bool {
        self.running.set(true);
        self.panel.show();
        self.panel.remove_css_class("failed");
        self.title.set_label(summary);
        self.title.set_tooltip_text(Some(summary));
        self.detail.set_label("Waiting for authorization…");
        self.detail.set_tooltip_text(None);
        self.time.set_label("0:00");
        self.progress.set_fraction(0.);
        self.progress.show();
        self.expander.set_expanded(true);
        self.log.buffer().set_text("");
        self.append(summary);
        let start = Instant::now();
        let determinate = Rc::new(Cell::new(false));
        let tick = glib::timeout_add_local(std::time::Duration::from_millis(150), {
            let time = self.time.clone();
            let progress = self.progress.clone();
            let known = determinate.clone();
            move || {
                let elapsed = start.elapsed().as_secs();
                time.set_label(&format!("{}:{:02}", elapsed / 60, elapsed % 60));
                if !known.get() {
                    progress.pulse();
                }
                glib::ControlFlow::Continue
            }
        });
        let mut totals = None;
        let result = stream(argv, |event| {
            if event.message.contains(" upgraded, ") && event.message.contains(" newly installed, ")
            {
                totals = Some(event.message.clone());
            }
            determinate.set(event.percent.is_some());
            let text = if let Some(pct) = event.percent {
                self.progress.set_fraction(pct / 100.);
                format!("{pct:.0}%  ·  {}", event.message)
            } else {
                event.message.clone()
            };
            self.detail.set_label(&text);
            self.append(&text);
        })
        .await;
        tick.remove();
        self.progress.hide();
        self.running.set(false);
        let elapsed = start.elapsed().as_secs();
        self.time
            .set_label(&format!("{}:{:02}", elapsed / 60, elapsed % 60));
        let ok = result.is_ok();
        let outcome = match result {
            Ok(()) => totals.unwrap_or_else(|| "Operation completed successfully.".to_owned()),
            Err(e) => {
                self.panel.add_css_class("failed");
                e
            }
        };
        let state = if ok { "Completed" } else { "Operation failed" };
        self.title
            .set_label(&format!("{state}  ·  {}", summary.trim_end_matches('…')));
        self.append(&outcome);
        self.detail.set_label(&outcome);
        self.detail.set_tooltip_text(Some(&outcome));
        self.expander.set_expanded(!ok);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_records() {
        let dl = parse("dlstatus:5:53.9274:Retrieving file 5 of 5");
        assert_eq!(dl.percent, Some(53.9274));
        let pm = parse("pmstatus:gyos-shell:amd64:60.0000:Setting up gyos-shell:amd64");
        assert_eq!(pm.percent, Some(60.));
        assert!(pm.message.contains("Setting up gyos-shell:amd64"));
        assert!(parse("pmerror:pkg:0:broken").error);
        for text in [
            "Get:1 https://example.org",
            "dlstatus:1:NaN:bad",
            "pmstatus:p:110:invalid",
        ] {
            assert_eq!(parse(text).percent, None);
        }
    }

    #[test]
    fn reads_real_apt_simulation_without_installing() {
        let context = glib::MainContext::new();
        let mut lines = Vec::new();
        let result = context.block_on(stream(
            &[
                "apt-get".as_ref(),
                "-s".as_ref(),
                "-o".as_ref(),
                "APT::Status-Fd=1".as_ref(),
                "install".as_ref(),
                "apt".as_ref(),
            ],
            |event| lines.push(event.message.clone()),
        ));
        assert!(result.is_ok(), "{result:?}");
        assert!(!lines.is_empty());
    }

    #[test]
    fn streams_before_exit_and_preserves_first_error() {
        let context = glib::MainContext::new();
        let dir = std::env::var("CARGO_TARGET_DIR")
            .unwrap_or_else(|_| std::env::temp_dir().display().to_string());
        let signal = Path::new(&dir).join(format!("activity-{}", std::process::id()));
        let mut events = vec![];
        let script = r#"printf 'pro'; printf 'gress\r'; n=0
while [ ! -e "$1" ] && [ "$n" -lt 100 ]; do sleep 0.02; n=$((n+1)); done
test -e "$1" || exit 11
printf 'E: Failed to fetch archive\nE: Retry' >&2
exit 100"#;
        let result = context.block_on(stream(
            &[
                "sh".as_ref(),
                "-c".as_ref(),
                script.as_ref(),
                "test".as_ref(),
                signal.as_os_str(),
            ],
            |event| {
                if event.message == "progress" {
                    std::fs::write(&signal, []).unwrap();
                }
                events.push(event.message.clone());
            },
        ));
        let _ = std::fs::remove_file(signal);
        assert_eq!(
            events,
            ["progress", "E: Failed to fetch archive", "E: Retry"]
        );
        let error = result.unwrap_err();
        assert!(
            error.contains("Failed to fetch archive")
                && error.contains("exit 100")
                && error.contains("DNS")
        );
    }
}
