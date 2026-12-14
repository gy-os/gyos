use super::*;
use std::io::{BufRead, BufReader};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

// APT's dump can exceed 100 MB. Keep only the desktop entries and reuse them
// across searches until APT replaces its lists.
pub(super) fn desktop_apps() -> Arc<Vec<CatalogEntry>> {
    type Cache = Option<(SystemTime, Arc<Vec<CatalogEntry>>)>;
    static CACHE: Mutex<Cache> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let stamp = fs::metadata("/var/lib/apt/lists")
        .and_then(|m| m.modified())
        .unwrap_or(UNIX_EPOCH);
    if let Some((last, items)) = &*cache
        && *last == stamp
    {
        return items.clone();
    }
    let Ok(mut child) = Command::new("apt-cache")
        .arg("dumpavail")
        .env("LC_ALL", "C")
        .stdout(Stdio::piped())
        .spawn()
    else {
        return Arc::default();
    };
    let entries = parse_desktop(BufReader::new(child.stdout.take().expect("piped stdout")));
    if let Ok(items) = entries
        && child.wait().is_ok_and(|s| s.success())
    {
        let items = Arc::new(items);
        *cache = Some((stamp, items.clone()));
        return items;
    }
    let _ = child.wait();
    Arc::default()
}

fn parse_desktop(mut reader: impl BufRead) -> std::io::Result<Vec<CatalogEntry>> {
    let mut items = Vec::new();
    let mut record = String::new();
    loop {
        let size = reader.read_line(&mut record)?;
        if size > 1 {
            continue;
        }
        if record.contains("role::program")
            && (record.contains("interface::graphical") || record.contains("interface::x11"))
        {
            let field = |key: &str| {
                record
                    .lines()
                    .find_map(|line| line.strip_prefix(key))
                    .unwrap_or("")
            };
            let id = field("Package: ");
            let section = field("Section: ").rsplit('/').next().unwrap_or("");
            let category = match section {
                "games" => "Games",
                "education" | "science" | "math" | "hamradio" => "Education",
                "net" | "web" | "mail" | "comm" | "news" => "Internet",
                "video" | "sound" | "graphics" | "photography" => "Graphics & Media",
                "editors" | "text" | "office" | "publishing" => "Productivity",
                "devel" | "debug" | "python" | "java" | "electronics" => "Development",
                _ => "Utilities",
            };
            if is_valid_apt_package(id) {
                items.push(CatalogEntry {
                    id: id.into(),
                    title: id.into(),
                    category: category.into(),
                    summary: field("Description: ").into(),
                    source: SourceKind::Apt,
                    remote: "APT".into(),
                    version: field("Version: ").into(),
                    installed: false,
                    protected: is_protected_package(id),
                });
            }
        }
        record.clear();
        if size == 0 {
            break;
        }
    }
    items.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(items)
}

pub fn package_details(item: &CatalogEntry) -> Option<String> {
    if item.source == SourceKind::Flatpak {
        return cmd_stdout(
            "flatpak",
            &["remote-info", "--system", "--", &item.remote, &item.id],
        );
    }
    let raw = cmd_stdout("apt-cache", &["show", "--no-all-versions", "--", &item.id])?;
    let mut lines = raw.lines();
    let mut description = lines
        .find_map(|s| {
            s.strip_prefix("Description: ")
                .or_else(|| s.strip_prefix("Description-en: "))
        })?
        .to_owned();
    for line in lines.map_while(|line| line.strip_prefix(' ')) {
        if line == "." {
            description.push_str("\n\n");
        } else {
            description.push(' ');
            description.push_str(line);
        }
    }
    Some(description)
}

#[test]
fn desktop_catalog_handles_wrapped_tags_and_final_record() {
    let raw = "Package: libfoo\nTag: role::shared-lib\n\nPackage: demo\nSection: contrib/games\nDescription: Play\nTag: interface::graphical,\n role::program";
    let apps = parse_desktop(raw.as_bytes()).unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].category, "Games");
    assert_eq!(apps[0].summary, "Play");
}
