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
        "network", "personal", "software", "updates", "monitor", "files", "bloom", "activity",
    ] {
        if let Ok(only) = std::env::var("GYOS_PREVIEW_ONLY")
            && mode != only
        {
            continue;
        }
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
        if mode == "activity" {
            toolbar(&root, "System Updates");
            let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
            body.add_css_class("page");
            body.set_vexpand(true);
            let heading = label("Preview · Simulated package events");
            heading.add_css_class("heading");
            body.append(&heading);
            root.append(&body);
            let panel = activity::Activity::new(&root);
            glib::spawn_future_local(async move {
                let fixture = "echo 'dlstatus:1:35:Retrieving file 1 of 2'
sleep 0.4
echo 'dlstatus:2:100:Retrieving file 2 of 2'
sleep 0.4
echo 'pmstatus:gyos-shell:42:Unpacking gyos-shell'
sleep 2
echo 'E: Failed to fetch archive' >&2
exit 100";
                panel
                    .run_command(
                        &["sh".as_ref(), "-c".as_ref(), fixture.as_ref()],
                        "Installing GYos system updates…",
                    )
                    .await;
            });
        } else if mode == "bloom" {
            gyos_shell::install(&win, &prefs, include_str!("../../shell.css"), false);
            root.append(&gyos_shell::wallpaper::scene("bloom"));
        } else if mode == "updates" {
            updates::build(&root);
        } else if mode == "software" {
            software::build(&win, &root, None);
        } else if mode == "monitor" {
            monitor::build(&root);
        } else if mode == "files" {
            files::build(
                &win,
                &root,
                &prefs,
                Some(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../docs")
                        .canonicalize()
                        .unwrap(),
                ),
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
        if mode == "activity" {
            ctx.block_on(glib::timeout_future(std::time::Duration::from_secs(2)));
            let snapshot = gtk::Snapshot::new();
            image.snapshot(&snapshot, root.width() as f64, root.height() as f64);
            win.renderer()
                .unwrap()
                .render_texture(&snapshot.to_node().unwrap(), None)
                .save_to_png(format!("{dir}/activity-error.png"))
                .unwrap();
        }
        println!("{} {} x {}", mode, root.width(), root.height());
        win.close();
    }
}
