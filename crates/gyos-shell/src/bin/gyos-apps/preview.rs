use super::*;

#[test]
#[ignore = "Visible GTK session with isolated GSettings and compiled schemas"]
fn preview() {
    gtk::init().unwrap();
    let app = gtk::Application::builder()
        .application_id("org.gyos.Preview")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    let prefs = gio::Settings::new("org.gyos.Desktop");
    let dir = std::env::var("GYOS_PREVIEW").unwrap();
    for mode in [
        "network", "personal", "software", "monitor", "files", "bloom",
    ] {
        if let Ok(only)=std::env::var("GYOS_PREVIEW_ONLY") && mode!=only {continue;}
        prefs
            .set_string(
                "appearance",
                if mode == "files" || mode == "personal" {
                    "light"
                } else {
                    "dark"
                },
            )
            .unwrap();
        let win = Window::builder()
            .application(&app)
            .title(format!("GYos preview · {mode}"))
            .default_width(940)
            .default_height(620)
            .build();
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("workspace");
        win.set_child(Some(&root));
        gyos_shell::install(&win, &prefs, include_str!("apps.css"), false);
        if mode == "bloom" {
            gyos_shell::install(&win, &prefs, include_str!("../../shell.css"), false);
            root.append(&gyos_shell::wallpaper::scene("bloom"));
        } else if mode == "software" {
            software::build(&win, &root, None);
        } else if mode == "monitor" {
            monitor::build(&root);
        } else if mode == "files" {
            files::build(
                &win,
                &root,
                &prefs,
                Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").canonicalize().unwrap()),
            );
        } else {
            settings::build(&win, &root, &prefs, Some(mode));
        }
        root.set_can_target(false);
        root.set_focusable(false);
        win.present();
        let ctx = glib::MainContext::default();
        ctx.block_on(glib::timeout_future(std::time::Duration::from_millis(
            if mode == "monitor" { 3200 } else { 1800 },
        )));
        let image = gtk::WidgetPaintable::new(Some(&root));
        let snapshot = gtk::Snapshot::new();
        image.snapshot(&snapshot, root.width() as f64, root.height() as f64);
        let texture = win
            .renderer()
            .unwrap()
            .render_texture(&snapshot.to_node().unwrap(), None);
        texture.save_to_png(format!("{dir}/{mode}.png")).unwrap();
        println!("{} {} x {}", mode, root.width(), root.height());
        win.close();
    }
}
