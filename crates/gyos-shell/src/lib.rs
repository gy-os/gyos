//! Appearance shared by the shell and each standalone GTK application.
pub mod wallpaper;
use gtk::{gio, glib, prelude::*};

pub const STYLE_KEYS: &[&str] = &[
    "appearance",
    "accent",
    "high-contrast",
    "large-text",
    "reduce-motion",
];
pub const ACCENTS: [(&str, &str, &str, &str); 9] = [
    ("Rose", "rose", "#ff8ba9", "#b61e4e"),
    ("Mono", "mono", "#ededed", "#18181b"),
    ("Blue", "blue", "#60a5fa", "#005cc5"),
    ("Emerald", "emerald", "#5eead4", "#00684f"),
    ("Violet", "violet", "#c4b5fd", "#5b21b6"),
    ("Amber", "amber", "#fcd34d", "#944400"),
    ("Sky", "sky", "#9cddf5", "#00608a"),
    ("Mint", "mint", "#70e2be", "#00684f"),
    ("Iris", "iris", "#c2adff", "#6338b7"),
];

fn dark_mode(mode: &str, system: &str) -> bool {
    match mode {
        "system" => system == "prefer-dark",
        "light" => false,
        _ => true,
    }
}

fn palette(dark: bool, contrast: bool, accent: &str) -> String {
    let colors = match (dark, contrast) {
        (true, false) => [
            "#11131b", "#10121a", "#181b24", "#14161e", "#212530", "#2b303d", "#f4f5fa", "#b0b6c6",
            "#383d49", "#292d39",
        ],
        (false, false) => [
            "#f4f5f8", "#fbfcff", "#ffffff", "#f7f8fb", "#ffffff", "#e9ebf1", "#191c26", "#545965",
            "#d4d4d8", "#e4e4e7",
        ],
        (true, true) => [
            "#000000", "#000000", "#000000", "#000000", "#111111", "#353535", "#ffffff", "#ffffff",
            "#ffffff", "#ffffff",
        ],
        (false, true) => [
            "#ffffff", "#ffffff", "#ffffff", "#ffffff", "#ffffff", "#dedede", "#000000", "#000000",
            "#000000", "#000000",
        ],
    };
    let mut css = String::new();
    for (name, value) in [
        "canvas", "bar", "surface", "header", "control", "hover", "ink", "quiet", "outline",
        "divider",
    ]
    .into_iter()
    .zip(colors)
    {
        css.push_str(&format!("@define-color gy_{name} {value};\n"));
    }
    let (_, _, night, day) = ACCENTS
        .iter()
        .find(|a| a.1 == accent)
        .unwrap_or(&ACCENTS[0]);
    let (active, fg) = match (dark, contrast) {
        (true, true) => ("#ffee00", "#000000"),
        (false, true) => ("#002c87", "#ffffff"),
        (true, false) => (*night, "#0a1a26"),
        (false, false) => (*day, "#ffffff"),
    };
    css.push_str(&format!(
        "@define-color gy_accent {active};\n@define-color gy_on_accent {fg};\n"
    ));
    css
}

pub fn install(
    window: &gtk::ApplicationWindow,
    prefs: &gio::Settings,
    css: &'static str,
    shell: bool,
) {
    let provider = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &WidgetExt::display(window),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let system = gio::Settings::new("org.gnome.desktop.interface");
    let apply = move |prefs: &gio::Settings, system: &gio::Settings| {
        let dark = dark_mode(&prefs.string("appearance"), &system.string("color-scheme"));
        let large = prefs.boolean("large-text");
        let contrast = prefs.boolean("high-contrast");
        let animate = !prefs.boolean("reduce-motion") && system.boolean("enable-animations");
        let mut style = palette(dark, contrast, &prefs.string("accent"));
        if shell {
            notifications(&style, large);
        }
        style.push_str(include_str!("common.css"));
        style.push_str(css);
        if large {
            style.push_str(".workspace, .launcher, .taskbar, .panel {font-size: 120%;}");
        }
        if contrast {
            style.push_str(".launcher, .panel, .taskbar .dock {background: @gy_surface;} .taskbar button, .panel button, .launcher row:selected, .workspace row:selected, .workspace .card {border:1px solid @gy_ink;}");
        }
        if !animate {
            style.push_str("* { transition: none; animation: none; }");
        }
        if let Some(settings) = gtk::Settings::default() {
            settings.set_property("gtk-enable-animations", animate);
            settings.set_property("gtk-application-prefer-dark-theme", dark);
        }
        provider.load_from_data(&style);
    };
    let apply = std::rc::Rc::new(apply);
    apply(prefs, &system);
    prefs.connect_changed(None, {
        let system = system.clone();
        let apply = apply.clone();
        move |prefs, key| {
            if STYLE_KEYS.contains(&key) {
                apply(prefs, &system)
            }
        }
    });
    let weak = prefs.downgrade();
    system.connect_changed(None, move |system, key| {
        if matches!(key, "color-scheme" | "enable-animations")
            && let Some(prefs) = weak.upgrade()
        {
            apply(&prefs, system);
        }
    });
    // Retain the preference subscriptions even in apps with no settings widgets.
    let prefs = prefs.clone();
    window.connect_destroy(move |_| {
        let _ = &prefs;
    });
}

fn notifications(colors: &str, large: bool) {
    let path = glib::user_runtime_dir().join("gyos-notifications.css");
    let mut css = format!("@import url(\"file:///etc/xdg/swaync/style.css\");\n{colors}");
    css.push_str(include_str!("notifications.css"));
    if large {
        css.push_str(".control-center, .notification {font-size: 120%;}");
    }
    if let Err(e) = std::fs::write(path, css) {
        eprintln!("Notification theme: {e}");
        return;
    }
    let _ = gio::Subprocess::newv(
        &["swaync-client".as_ref(), "-sw".as_ref(), "-rs".as_ref()],
        gio::SubprocessFlags::NONE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_follows_desktop_preference() {
        assert!(dark_mode("system", "prefer-dark"));
        assert!(!dark_mode("system", "default"));
        assert!(!dark_mode("light", "prefer-dark"));
        assert!(dark_mode("dark", "prefer-light"));
    }
    #[test]
    fn accent_text_contrast() {
        fn luminance(c: &str) -> f64 {
            [1, 3, 5]
                .iter()
                .zip([0.2126, 0.7152, 0.0722])
                .map(|(i, k)| {
                    let x = u8::from_str_radix(&c[*i..*i + 2], 16).unwrap() as f64 / 255.;
                    k * if x <= 0.04045 {
                        x / 12.92
                    } else {
                        ((x + 0.055) / 1.055).powf(2.4)
                    }
                })
                .sum()
        }
        for (_, _, night, day) in ACCENTS {
            for (fg, bg) in [("#0a1a26", night), ("#ffffff", day)] {
                let a = luminance(fg);
                let b = luminance(bg);
                assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
            }
        }
    }
}
