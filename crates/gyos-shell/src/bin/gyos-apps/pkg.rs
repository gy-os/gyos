use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::UNIX_EPOCH;

pub const HELPER_PATH: &str = "/usr/local/libexec/gyos-pkg-helper";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourceKind {
    Apt,
    Flatpak,
}

impl SourceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Apt => "APT",
            Self::Flatpak => "Flatpak",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CatalogEntry {
    pub id: String,
    pub title: String,
    pub category: String,
    pub summary: String,
    pub source: SourceKind,
    pub remote: String,
    pub version: String,
    pub installed: bool,
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AptSource {
    pub origin_file: String,
    pub kind: String,
    pub uri: String,
    pub suites: String,
    pub components: String,
    pub signed_by: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatpakRemote {
    pub name: String,
    pub url: String,
    pub options: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpgradablePkg {
    pub name: String,
    pub current_version: String,
    pub candidate_version: String,
    pub origin: String,
    pub is_security: bool,
    pub is_gyos: bool,
    pub source: SourceKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateChannelConfig {
    pub channel: String,
    pub uri: String,
}

pub struct CuratedSpec {
    pub package: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub summary: &'static str,
}

pub const CATEGORIES: &[&str] = &[
    "All",
    "Internet",
    "Productivity",
    "Graphics & Media",
    "Development",
    "Utilities",
    "Games",
    "Education",
    "Flatpak",
];

pub const CURATED_APPS: &[CuratedSpec] = &[
    CuratedSpec {
        package: "firefox-esr",
        title: "Firefox ESR",
        category: "Internet",
        summary: "Mozilla web browser with extended support releases",
    },
    CuratedSpec {
        package: "thunderbird",
        title: "Thunderbird",
        category: "Internet",
        summary: "Email, calendar, and feed client",
    },
    CuratedSpec {
        package: "transmission-gtk",
        title: "Transmission",
        category: "Internet",
        summary: "Lightweight BitTorrent client",
    },
    CuratedSpec {
        package: "libreoffice-writer",
        title: "LibreOffice Writer",
        category: "Productivity",
        summary: "Word processor compatible with OpenDocument and DOCX",
    },
    CuratedSpec {
        package: "libreoffice-calc",
        title: "LibreOffice Calc",
        category: "Productivity",
        summary: "Spreadsheet editor and data analysis tool",
    },
    CuratedSpec {
        package: "evince",
        title: "Document Viewer",
        category: "Productivity",
        summary: "PDF, PostScript, and DjVu document reader",
    },
    CuratedSpec {
        package: "gimp",
        title: "GIMP",
        category: "Graphics & Media",
        summary: "GNU Image Manipulation Program for raster editing",
    },
    CuratedSpec {
        package: "inkscape",
        title: "Inkscape",
        category: "Graphics & Media",
        summary: "Vector graphics editor for SVG illustration and UI design",
    },
    CuratedSpec {
        package: "vlc",
        title: "VLC Media Player",
        category: "Graphics & Media",
        summary: "Cross-format audio and video media player",
    },
    CuratedSpec {
        package: "audacity",
        title: "Audacity",
        category: "Graphics & Media",
        summary: "Multi-track audio editor and recorder",
    },
    CuratedSpec {
        package: "git",
        title: "Git",
        category: "Development",
        summary: "Fast distributed version control system",
    },
    CuratedSpec {
        package: "neovim",
        title: "Neovim",
        category: "Development",
        summary: "Extensible terminal text editor",
    },
    CuratedSpec {
        package: "build-essential",
        title: "Build Essential",
        category: "Development",
        summary: "GCC, G++, make, and standard C/C++ build headers",
    },
    CuratedSpec {
        package: "python3",
        title: "Python 3",
        category: "Development",
        summary: "Python 3 interpreter and standard library",
    },
    CuratedSpec {
        package: "gnome-calculator",
        title: "Calculator",
        category: "Utilities",
        summary: "Desktop calculator with scientific and programming modes",
    },
    CuratedSpec {
        package: "btop",
        title: "btop",
        category: "Utilities",
        summary: "Interactive terminal resource monitor",
    },
    CuratedSpec {
        package: "htop",
        title: "htop",
        category: "Utilities",
        summary: "Interactive process viewer for the terminal",
    },
];

pub fn is_valid_apt_package(name: &str) -> bool {
    let bytes = name.as_bytes();
    if !(2..=128).contains(&bytes.len()) {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes.iter().all(|&b| {
        b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.')
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebMetadata {
    pub package: String,
    pub version: String,
    pub architecture: String,
    pub description: String,
}

pub fn is_valid_deb_path(path: &str) -> bool {
    !path.is_empty()
        && path.starts_with('/')
        && path.ends_with(".deb")
        && !path.contains("..")
        && !path.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r')
}

pub fn parse_deb_metadata(raw: &str) -> Result<DebMetadata, String> {
    let mut lines = raw.lines();
    let package = lines.next().unwrap_or("").trim().to_owned();
    let version = lines.next().unwrap_or("").trim().to_owned();
    let architecture = lines.next().unwrap_or("").trim().to_owned();
    let description = lines
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if package.is_empty() {
        return Err("Unable to read package metadata from .deb file.".to_owned());
    }
    Ok(DebMetadata {
        package,
        version,
        architecture,
        description,
    })
}

pub fn inspect_deb_file(path: &Path) -> Result<DebMetadata, String> {
    let path_str = path
        .to_str()
        .ok_or_else(|| "Selected .deb path is not valid UTF-8.".to_owned())?;
    if !is_valid_deb_path(path_str) {
        return Err("Please select an absolute .deb package path.".to_owned());
    }
    if !path.is_file() {
        return Err(format!("Package file not found: {path_str}"));
    }
    let out = Command::new("dpkg-deb")
        .args([
            "--show",
            "--showformat=${Package}\n${Version}\n${Architecture}\n${Description}",
            path_str,
        ])
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("Failed to invoke dpkg-deb: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(if err.is_empty() {
            "Invalid Debian package (.deb) archive.".to_owned()
        } else {
            err
        });
    }
    parse_deb_metadata(&String::from_utf8_lossy(&out.stdout))
}

pub fn is_valid_channel_url(url: &str) -> bool {
    if !(url.starts_with("http://") || url.starts_with("https://")) || url.contains("..") {
        return false;
    }
    let after_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or("");
    let (host, path) = match after_scheme.split_once('/') {
        Some((h, p)) => (h, p),
        None => (after_scheme, ""),
    };
    !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'~' | b'/' | b'-'))
}

pub fn parse_update_channel(content: &str) -> UpdateChannelConfig {
    let mut uri = String::new();
    let mut suite = String::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("URIs:") {
            uri = val.trim().to_owned();
        } else if let Some(val) = trimmed.strip_prefix("Suites:") {
            suite = val.trim().to_owned();
        }
    }
    let channel = if suite == "trixie-dev" {
        if uri == "https://gy-os.github.io/gyos" || uri.is_empty() {
            "dev"
        } else {
            "local"
        }
    } else if !uri.is_empty() && uri != "https://gy-os.github.io/gyos" {
        "local"
    } else {
        "stable"
    };
    UpdateChannelConfig {
        channel: channel.to_owned(),
        uri: if uri.is_empty() {
            "https://gy-os.github.io/gyos".to_owned()
        } else {
            uri
        },
    }
}

pub fn read_update_channel() -> UpdateChannelConfig {
    match fs::read_to_string("/etc/apt/sources.list.d/gyos.sources") {
        Ok(raw) => parse_update_channel(&raw),
        Err(_) => UpdateChannelConfig {
            channel: "stable".to_owned(),
            uri: "https://gy-os.github.io/gyos".to_owned(),
        },
    }
}

pub fn is_valid_flatpak_id(id: &str) -> bool {
    let segments: Vec<&str> = id.split('.').collect();
    if segments.len() < 3 {
        return false;
    }
    segments.iter().all(|seg| {
        !seg.is_empty()
            && seg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

pub fn is_protected_package(name: &str) -> bool {
    matches!(
        name,
        "gyos-shell"
            | "gyos-desktop"
            | "systemd"
            | "systemd-sysv"
            | "base-files"
            | "libc6"
            | "apt"
            | "dpkg"
            | "bash"
            | "dash"
            | "coreutils"
            | "sudo"
            | "polkitd"
            | "pkexec"
            | "labwc"
            | "greetd"
            | "gtkgreet"
            | "network-manager"
            | "iwd"
            | "iwgtk"
            | "iproute2"
            | "systemd-resolved"
            | "dbus"
            | "dbus-daemon"
            | "grub-common"
            | "grub2-common"
            | "grub-pc-bin"
            | "grub-efi-amd64-bin"
            | "initramfs-tools"
            | "libgtk-4-1"
            | "mate-polkit"
            | "flatpak"
            | "xdg-desktop-portal"
            | "xdg-desktop-portal-gtk"
            | "nftables"
            | "zram-tools"
            | "thunar"
            | "xfce4-terminal"
            | "wlr-randr"
            | "swaylock"
    ) || name.starts_with("linux-image-")
        || name.starts_with("mesa-")
}

pub fn is_live_session() -> bool {
    Path::new("/run/live/medium").exists()
}

pub fn reboot_required() -> bool {
    Path::new("/var/run/reboot-required").exists()
}

pub fn apt_lists_available() -> bool {
    let Ok(entries) = fs::read_dir("/var/lib/apt/lists") else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        name.contains("_Packages")
    })
}

pub fn last_refresh_summary() -> String {
    let Ok(meta) = fs::metadata("/var/lib/apt/lists") else {
        return "Never refreshed".to_owned();
    };
    let Ok(modified) = meta.modified() else {
        return "Unknown".to_owned();
    };
    let Ok(elapsed) = modified.elapsed() else {
        return "Recently refreshed".to_owned();
    };
    let secs = elapsed.as_secs();
    if secs < 60 {
        return "Just now".to_owned();
    }
    if secs < 3600 {
        return format!("{} min ago", secs / 60);
    }
    if secs < 86400 {
        return format!("{} hr ago", secs / 3600);
    }
    if let Ok(since_epoch) = modified.duration_since(UNIX_EPOCH) {
        return format!("{} days ago (epoch {})", secs / 86400, since_epoch.as_secs());
    }
    format!("{} days ago", secs / 86400)
}

fn cmd_stdout(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

pub fn installed_apt_packages() -> HashMap<String, (String, String)> {
    let mut map = HashMap::new();
    let Some(raw) = cmd_stdout(
        "dpkg-query",
        &["-W", "-f=${db:Status-Status}\t${Package}\t${Version}\t${binary:Summary}\n"],
    ) else {
        return map;
    };
    for line in raw.lines() {
        let Some(line) = line.strip_prefix("installed\t") else { continue };
        let mut parts = line.splitn(3, '\t');
        if let (Some(name), Some(ver), Some(summary)) = (parts.next(), parts.next(), parts.next())
            && !name.is_empty()
        {
            map.insert(name.to_owned(), (ver.to_owned(), summary.to_owned()));
        }
    }
    map
}

pub fn manual_apt_packages() -> HashSet<String> {
    let Some(raw) = cmd_stdout("apt-mark", &["showmanual"]) else {
        return HashSet::new();
    };
    raw.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

mod discovery;
pub use discovery::package_details;

pub fn browse_catalog(category: &str, query: &str) -> Vec<CatalogEntry> {
    let installed = installed_apt_packages();
    let needle = query.trim().to_ascii_lowercase();
    let mut results = Vec::new();
    let mut seen_apt = HashSet::new();

    let uninstalled_pkgs: Vec<&str> = CURATED_APPS
        .iter()
        .map(|s| s.package)
        .filter(|pkg| !installed.contains_key(*pkg))
        .collect();
    let candidates = apt_candidate_versions(&uninstalled_pkgs);

    for spec in CURATED_APPS {
        if category != "All" && spec.category != category {
            continue;
        }
        let matches = needle.is_empty()
            || spec.package.contains(&needle)
            || spec.title.to_ascii_lowercase().contains(&needle)
            || spec.summary.to_ascii_lowercase().contains(&needle);
        if !matches {
            continue;
        }
        let (version, is_inst) = match installed.get(spec.package) {
            Some((v, _)) => (v.clone(), true),
            None => (
                candidates.get(spec.package).cloned().unwrap_or_default(),
                false,
            ),
        };
        seen_apt.insert(spec.package.to_owned());
        results.push(CatalogEntry {
            id: spec.package.to_owned(),
            title: spec.title.to_owned(),
            category: spec.category.to_owned(),
            summary: spec.summary.to_owned(),
            source: SourceKind::Apt,
            remote: "Debian Trixie".to_owned(),
            version,
            installed: is_inst,
            protected: is_protected_package(spec.package),
        });
    }

    if category != "Flatpak" {
        for app in discovery::desktop_apps().iter() {
            if (category != "All" && category != app.category)
                || (!needle.is_empty() && !app.id.contains(&needle)
                    && !app.summary.to_ascii_lowercase().contains(&needle))
                || !seen_apt.insert(app.id.clone())
            {
                continue;
            }
            let mut item = app.clone();
            if let Some((version, _)) = installed.get(&item.id) {
                item.installed = true;
                item.version.clone_from(version);
            }
            results.push(item);
        }
    }

    if category == "All" && !needle.is_empty() {
        let pattern = needle.chars().fold(String::new(), |mut pattern, c| {
            if r"\.^$*+?()[]{}|".contains(c) {
                pattern.push('\\');
            }
            pattern.push(c);
            pattern
        });
        if let Some(raw) = cmd_stdout("apt-cache", &["search", "--names-only", "--", &pattern]) {
            for (pkg, summary) in parse_apt_cache_search(&raw) {
                if seen_apt.contains(&pkg) || !is_valid_apt_package(&pkg) {
                    continue;
                }
                seen_apt.insert(pkg.clone());
                let (version, is_inst) = match installed.get(&pkg) {
                    Some((v, _)) => (v.clone(), true),
                    None => (String::new(), false),
                };
                results.push(CatalogEntry {
                    id: pkg.clone(),
                    title: pkg.clone(),
                    category: "Debian APT".to_owned(),
                    summary,
                    source: SourceKind::Apt,
                    remote: "Debian Trixie".to_owned(),
                    version,
                    installed: is_inst,
                    protected: is_protected_package(&pkg),
                });
            }
        }
    }

    if category == "Flatpak" || (category == "All" && !needle.is_empty()) {
        let remotes = list_flatpak_remotes();
        if !remotes.is_empty() {
            let installed_fp: HashSet<String> = list_installed_flatpaks()
                .into_iter()
                .map(|app| app.id)
                .collect();
            let columns = "--columns=application,name,description,version,origin";
            if let Some(raw) = cmd_stdout("flatpak", &["remote-ls", "--system", "--cached", "--app", columns]) {
                for mut app in parse_flatpak_search(&raw) {
                    if needle.is_empty() || [&app.title, &app.id, &app.summary].iter()
                        .any(|s| s.to_ascii_lowercase().contains(&needle)) {
                        app.installed = installed_fp.contains(&app.id);
                        results.push(app);
                    }
                }
            }
        }
    }

    if !needle.is_empty() {
        results.sort_by_cached_key(|app| {
            let name = app.title.to_ascii_lowercase();
            (app.id != needle && name != needle, !app.id.starts_with(&needle) && !name.starts_with(&needle))
        });
    }
    results
}

pub fn installed_software(filter: &str) -> Vec<CatalogEntry> {
    let installed = installed_apt_packages();
    let manual = manual_apt_packages();
    let needle = filter.trim().to_ascii_lowercase();
    let mut entries = Vec::new();

    for app in list_installed_flatpaks() {
        if needle.is_empty()
            || app.id.to_ascii_lowercase().contains(&needle)
            || app.title.to_ascii_lowercase().contains(&needle)
        {
            entries.push(app);
        }
    }

    let mut names: Vec<String> = manual.into_iter().collect();
    names.sort();
    for name in names {
        let Some((version, summary)) = installed.get(&name) else {
            continue;
        };
        if !needle.is_empty()
            && !name.contains(&needle)
            && !summary.to_ascii_lowercase().contains(&needle)
        {
            continue;
        }
        entries.push(CatalogEntry {
            id: name.clone(),
            title: name.clone(),
            category: if is_protected_package(&name) {
                "Core system".to_owned()
            } else {
                "Debian APT".to_owned()
            },
            summary: summary.clone(),
            source: SourceKind::Apt,
            remote: "Installed".to_owned(),
            version: version.clone(),
            installed: true,
            protected: is_protected_package(&name),
        });
    }

    entries
}

fn apt_candidate_versions(pkgs: &[&str]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if pkgs.is_empty() {
        return map;
    }
    let mut args = Vec::with_capacity(pkgs.len() + 1);
    args.push("policy");
    args.extend_from_slice(pkgs);
    let Some(raw) = cmd_stdout("apt-cache", &args) else {
        return map;
    };
    parse_apt_policy_candidates(&raw, &mut map);
    map
}

pub fn parse_apt_policy_candidates(raw: &str, out: &mut HashMap<String, String>) {
    let mut current: Option<String> = None;
    for line in raw.lines() {
        if !line.starts_with(' ')
            && let Some(pkg) = line.strip_suffix(':')
        {
            current = Some(pkg.trim().to_owned());
            continue;
        }
        if let (Some(pkg), Some(ver)) = (current.as_ref(), line.trim().strip_prefix("Candidate:")) {
            let ver = ver.trim();
            if ver != "(none)" && !ver.is_empty() {
                out.insert(pkg.clone(), ver.to_owned());
            }
        }
    }
}

pub fn parse_apt_cache_search(raw: &str) -> Vec<(String, String)> {
    raw.lines()
        .filter_map(|line| {
            let (pkg, desc) = line.split_once(" - ")?;
            Some((pkg.trim().to_owned(), desc.trim().to_owned()))
        })
        .collect()
}

pub fn list_apt_sources() -> Vec<AptSource> {
    let mut sources = Vec::new();
    if let Ok(content) = fs::read_to_string("/etc/apt/sources.list") {
        sources.extend(parse_sources_text("/etc/apt/sources.list", &content));
    }
    if let Ok(entries) = fs::read_dir("/etc/apt/sources.list.d") {
        let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if ext != "list" && ext != "sources" {
                continue;
            }
            if let Ok(content) = fs::read_to_string(&path) {
                let label = path.to_string_lossy().into_owned();
                sources.extend(parse_sources_text(&label, &content));
            }
        }
    }
    sources
}

pub fn parse_sources_text(origin_file: &str, content: &str) -> Vec<AptSource> {
    if origin_file.ends_with(".sources") || content.contains("\nURIs:") || content.starts_with("Types:")
    {
        return parse_deb822_sources(origin_file, content);
    }
    let mut out = Vec::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((kind, rest)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        if kind != "deb" && kind != "deb-src" {
            continue;
        }
        let mut rest = rest.trim();
        let mut signed_by = String::new();
        if rest.starts_with('[')
            && let Some(end) = rest.find(']')
        {
            let opts = &rest[1..end];
            for token in opts.split_whitespace() {
                if let Some(key) = token.strip_prefix("signed-by=") {
                    signed_by = key.to_owned();
                }
            }
            rest = rest[end + 1..].trim();
        }
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if parts.len() < 2 {
            continue;
        }
        out.push(AptSource {
            origin_file: origin_file.to_owned(),
            kind: kind.to_owned(),
            uri: parts[0].to_owned(),
            suites: parts[1].to_owned(),
            components: parts[2..].join(" "),
            signed_by: if signed_by.is_empty() {
                "Debian archive keyring".to_owned()
            } else {
                signed_by
            },
            enabled: true,
        });
    }
    out
}

fn parse_deb822_sources(origin_file: &str, content: &str) -> Vec<AptSource> {
    let mut out = Vec::new();
    for stanza in content.split("\n\n") {
        let mut kind = String::new();
        let mut uri = String::new();
        let mut suites = String::new();
        let mut components = String::new();
        let mut signed_by = String::new();
        let mut enabled = true;
        for line in stanza.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once(':') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "Types" => kind = v.to_owned(),
                "URIs" => uri = v.to_owned(),
                "Suites" => suites = v.to_owned(),
                "Components" => components = v.to_owned(),
                "Signed-By" => signed_by = v.to_owned(),
                "Enabled" => enabled = v.eq_ignore_ascii_case("yes") || v.eq_ignore_ascii_case("true"),
                _ => {}
            }
        }
        if !uri.is_empty() && !suites.is_empty() {
            out.push(AptSource {
                origin_file: origin_file.to_owned(),
                kind: if kind.is_empty() {
                    "deb".to_owned()
                } else {
                    kind
                },
                uri,
                suites,
                components,
                signed_by: if signed_by.is_empty() {
                    "System keyring".to_owned()
                } else {
                    signed_by
                },
                enabled,
            });
        }
    }
    out
}

pub fn list_flatpak_remotes() -> Vec<FlatpakRemote> {
    let Some(raw) = cmd_stdout("flatpak", &["remotes", "--system", "--columns=name,url,options"]) else {
        return Vec::new();
    };
    parse_flatpak_remotes(&raw)
}

pub fn parse_flatpak_remotes(raw: &str) -> Vec<FlatpakRemote> {
    raw.lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split('\t').collect();
            let name = cols.first()?.trim();
            if name.is_empty() {
                return None;
            }
            Some(FlatpakRemote {
                name: (*name).to_owned(),
                url: cols.get(1).map(|s| s.trim()).unwrap_or("").to_owned(),
                options: cols.get(2).map(|s| s.trim()).unwrap_or("").to_owned(),
            })
        })
        .collect()
}

pub fn list_installed_flatpaks() -> Vec<CatalogEntry> {
    let Some(raw) = cmd_stdout(
        "flatpak",
        &["list", "--system", "--app", "--columns=application,name,version,origin"],
    ) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split('\t').collect();
            let id = cols.first()?.trim();
            if !is_valid_flatpak_id(id) {
                return None;
            }
            Some(CatalogEntry {
                id: (*id).to_owned(),
                title: cols
                    .get(1)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(id)
                    .to_owned(),
                category: "Flatpak".to_owned(),
                summary: format!(
                    "Sandboxed Flatpak application from {}",
                    cols.get(3).map(|s| s.trim()).unwrap_or("system remote")
                ),
                source: SourceKind::Flatpak,
                remote: cols.get(3).map(|s| s.trim()).unwrap_or("").to_owned(),
                version: cols.get(2).map(|s| s.trim()).unwrap_or("").to_owned(),
                installed: true,
                protected: false,
            })
        })
        .collect()
}

pub fn parse_flatpak_search(raw: &str) -> Vec<CatalogEntry> {
    raw.lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split('\t').collect();
            let id = cols.first()?.trim();
            if !is_valid_flatpak_id(id) {
                return None;
            }
            let title = cols
                .get(1)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or(id);
            let summary = cols.get(2).map(|s| s.trim()).unwrap_or("Flatpak application");
            let version = cols.get(3).map(|s| s.trim()).unwrap_or("");
            let remote = cols
                .get(4)
                .map(|s| s.split(',').next().unwrap_or("").trim())
                .unwrap_or("flathub");
            Some(CatalogEntry {
                id: (*id).to_owned(),
                title: title.to_owned(),
                category: "Flatpak".to_owned(),
                summary: summary.to_owned(),
                source: SourceKind::Flatpak,
                remote: remote.to_owned(),
                version: version.to_owned(),
                installed: false,
                protected: false,
            })
        })
        .collect()
}

fn check_output(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program).args(args).env("LC_ALL","C").output()
        .map_err(|e| format!("{program}: {e}"))?;
    if !output.status.success() {
        return Err(format!("{program}: {}", error_summary(&String::from_utf8_lossy(&output.stderr))));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn list_pending_updates() -> Result<Vec<UpgradablePkg>, String> {
    let raw = check_output("apt-get", &["-s", "--with-new-pkgs", "-o", "Debug::NoLocking=true", "upgrade"])?;
    Ok(parse_apt_upgradable(&raw))
}

pub fn parse_apt_upgradable(raw: &str) -> Vec<UpgradablePkg> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let Some(rest) = line.strip_prefix("Inst ") else {
            continue;
        };
        let Some((name, after_name)) = rest.split_once(' ') else {
            continue;
        };
        let after_name = after_name.trim_start();
        let (current_version, paren_part) = if let Some(stripped) = after_name.strip_prefix('[')
            && let Some((cur, rem)) = stripped.split_once(']')
        {
            (cur.trim().to_owned(), rem.trim_start())
        } else {
            ("new".to_owned(), after_name)
        };
        let Some(inner) = paren_part
            .strip_prefix('(')
            .and_then(|s| s.rsplit_once(')').map(|(record, _)| record))
        else {
            continue;
        };
        let mut tokens = inner.split_whitespace();
        let candidate_version = tokens.next().unwrap_or("").to_owned();
        let rest_tokens: Vec<&str> = tokens.collect();
        let origin = rest_tokens
            .iter()
            .take_while(|t| !t.starts_with('['))
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        let pkg_name = name.trim().to_owned();
        let origin_lower = origin.to_ascii_lowercase();
        let is_security = origin_lower.contains("security");
        let is_gyos = pkg_name.starts_with("gyos-") || origin.contains("GYos");
        out.push(UpgradablePkg {
            name: pkg_name,
            current_version,
            candidate_version,
            origin: if origin.is_empty() {
                "Debian".to_owned()
            } else {
                origin
            },
            is_security,
            is_gyos,
            source: SourceKind::Apt,
        });
    }
    out
}

pub fn error_summary(output: &str) -> &str {
    let mut lines = output.lines().map(str::trim).filter(|s| !s.is_empty());
    lines.clone().find_map(|s| s.strip_prefix("E: "))
        .or_else(|| lines.next_back())
        .unwrap_or("Package operation failed.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_trailing_apt_dependency_markers() {
        let list = parse_apt_upgradable("Inst gyos-desktop [1.2.1] (1.3.1 GYos:trixie [amd64]) []");
        assert_eq!(list.len(), 1);
        assert!(list[0].is_gyos);
        assert_eq!(list[0].candidate_version, "1.3.1");
    }

    #[test]
    fn reports_the_apt_cause_before_generic_advice() {
        assert_eq!(error_summary("Reading lists…\nE: Failed to fetch archive\nE: Try again\n"), "Failed to fetch archive");
        assert_eq!(error_summary("Authentication cancelled.\n"), "Authentication cancelled.");
        assert!(CURATED_APPS.iter().any(|app| app.package == "firefox-esr"));
    }

    #[test]
    fn validates_apt_package_names() {
        assert!(is_valid_apt_package("firefox-esr"));
        assert!(is_valid_apt_package("g++"));
        assert!(is_valid_apt_package("libgtk-4-1"));
        assert!(!is_valid_apt_package("a"));
        assert!(!is_valid_apt_package("-bad"));
        assert!(!is_valid_apt_package("BadCaps"));
        assert!(!is_valid_apt_package("htop;rm -rf /"));
    }

    #[test]
    fn validates_flatpak_ids() {
        assert!(is_valid_flatpak_id("org.mozilla.firefox"));
        assert!(is_valid_flatpak_id("org.gimp.GIMP"));
        assert!(!is_valid_flatpak_id("only.two"));
        assert!(!is_valid_flatpak_id("org..empty"));
        assert!(!is_valid_flatpak_id("org.bad/id.App"));
    }

    #[test]
    fn protects_core_packages() {
        assert!(is_protected_package("gyos-shell"));
        assert!(is_protected_package("systemd"));
        assert!(is_protected_package("linux-image-6.12.0-amd64"));
        assert!(is_protected_package("mesa-vulkan-drivers"));
        assert!(!is_protected_package("htop"));
        assert!(!is_protected_package("firefox-esr"));
    }

    #[test]
    fn parses_classic_and_deb822_sources() {
        let classic = r#"
# comment
deb [signed-by=/usr/share/keyrings/debian-archive-keyring.gpg] https://deb.debian.org/debian trixie main
deb https://deb.debian.org/debian-security trixie-security main
"#;
        let parsed = parse_sources_text("/etc/apt/sources.list.d/zz-sources.list", classic);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].uri, "https://deb.debian.org/debian");
        assert_eq!(parsed[0].suites, "trixie");
        assert_eq!(parsed[0].components, "main");
        assert_eq!(
            parsed[0].signed_by,
            "/usr/share/keyrings/debian-archive-keyring.gpg"
        );
        assert_eq!(parsed[1].suites, "trixie-security");

        let deb822 = "\
Types: deb
URIs: https://deb.debian.org/debian
Suites: trixie trixie-updates
Components: main
Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg
Enabled: yes
";
        let parsed822 = parse_sources_text("/etc/apt/sources.list.d/debian.sources", deb822);
        assert_eq!(parsed822.len(), 1);
        assert_eq!(parsed822[0].suites, "trixie trixie-updates");
        assert!(parsed822[0].enabled);
    }

    #[test]
    fn parses_apt_upgradable_simulation_output() {
        let sim = "\
Reading package lists...
Building dependency tree...
Inst gyos-shell [1.2.0] (1.2.1 GYos:trixie [amd64])
Inst openssl [3.5.0-1] (3.5.1-1+deb13u1 Debian-Security:13/stable-security [amd64])
Inst htop [3.3.0-5] (3.4.1-1 Debian:13.8/stable [amd64])
Conf openssl (3.5.1-1+deb13u1 Debian-Security:13/stable-security [amd64])
";
        let updates = parse_apt_upgradable(sim);
        assert_eq!(updates.len(), 3);
        assert_eq!(updates[0].name, "gyos-shell");
        assert!(updates[0].is_gyos);
        assert!(!updates[0].is_security);
        assert_eq!(updates[1].name, "openssl");
        assert_eq!(updates[1].current_version, "3.5.0-1");
        assert_eq!(updates[1].candidate_version, "3.5.1-1+deb13u1");
        assert!(updates[1].is_security);
        assert!(!updates[1].is_gyos);
        assert_eq!(updates[2].name, "htop");
        assert!(!updates[2].is_security);
    }

    #[test]
    fn parses_update_channels_and_validates_urls() {
        assert!(is_valid_channel_url("http://10.0.2.2:8088"));
        assert!(is_valid_channel_url("https://gy-os.github.io/gyos"));
        assert!(!is_valid_channel_url("http://bad;rm -rf /"));
        assert!(!is_valid_channel_url("ftp://example.com"));

        let stable = parse_update_channel(
            "Types: deb\nURIs: https://gy-os.github.io/gyos\nSuites: trixie\nComponents: main\n",
        );
        assert_eq!(stable.channel, "stable");

        let dev = parse_update_channel(
            "Types: deb\nURIs: https://gy-os.github.io/gyos\nSuites: trixie-dev\nComponents: main\n",
        );
        assert_eq!(dev.channel, "dev");

        let local = parse_update_channel(
            "Types: deb\nURIs: http://10.0.2.2:8088\nSuites: trixie-dev\nComponents: main\n",
        );
        assert_eq!(local.channel, "local");
        assert_eq!(local.uri, "http://10.0.2.2:8088");
    }

    #[test]
    fn parses_batch_apt_policy_candidates() {
        let policy = "\
firefox-esr:
  Installed: (none)
  Candidate: 128.10.0esr-1~deb13u1
htop:
  Installed: 3.4.1-1
  Candidate: 3.4.1-1
missing-pkg:
  Installed: (none)
  Candidate: (none)
";
        let mut out = HashMap::new();
        parse_apt_policy_candidates(policy, &mut out);
        assert_eq!(
            out.get("firefox-esr").map(String::as_str),
            Some("128.10.0esr-1~deb13u1")
        );
        assert_eq!(out.get("htop").map(String::as_str), Some("3.4.1-1"));
        assert!(!out.contains_key("missing-pkg"));
    }

    #[test]
    fn validates_and_parses_local_deb_metadata() {
        assert!(is_valid_deb_path("/home/test/Downloads/Discord.deb"));
        assert!(!is_valid_deb_path("Discord.deb"));
        assert!(!is_valid_deb_path("/tmp/../Discord.deb"));
        assert!(!is_valid_deb_path("/tmp/not-a-deb.txt"));

        let parsed = parse_deb_metadata("discord\n1.0.174\namd64\nChat for communities\nExtra line\n")
            .expect("valid deb metadata");
        assert_eq!(parsed.package, "discord");
        assert_eq!(parsed.version, "1.0.174");
        assert_eq!(parsed.architecture, "amd64");
        assert_eq!(parsed.description, "Chat for communities Extra line");
    }
}
