//! Resolution-independent desktop artwork and local photo backgrounds.
use gtk::{
    cairo::{Context, LinearGradient, RadialGradient},
    gdk_pixbuf::Pixbuf,
    gio, glib,
    prelude::*,
};

pub const SCENES: [(&str, &str); 6] = [
    ("Bloom", "bloom"),
    ("Obsidian", "obsidian"),
    ("Carbon", "carbon"),
    ("Ocean", "ocean"),
    ("Dusk", "dusk"),
    ("Forest", "forest"),
];

fn rgb(hex: u32) -> (f64, f64, f64) {
    (
        ((hex >> 16) & 255) as f64 / 255.,
        ((hex >> 8) & 255) as f64 / 255.,
        (hex & 255) as f64 / 255.,
    )
}
fn fill(cr: &Context, color: u32) {
    let (r, g, b) = rgb(color);
    cr.set_source_rgb(r, g, b);
    let _ = cr.fill();
}
fn gradient(cr: &Context, y: f64, end: f64, colors: &[u32]) {
    let sky = LinearGradient::new(0., y, 0., end);
    for (i, color) in colors.iter().enumerate() {
        let (r, g, b) = rgb(*color);
        sky.add_color_stop_rgb(i as f64 / (colors.len() - 1) as f64, r, g, b);
    }
    let _ = cr.set_source(&sky);
    cr.rectangle(0., y, 1600., end - y);
    let _ = cr.fill();
}

fn draw_vercel(cr: &Context, w: f64, h: f64, carbon: bool) {
    cr.scale(w / 1600., h / 900.);
    if carbon {
        gradient(cr, 0., 900., &[0x111115, 0x18181f, 0x0d0d10]);
    } else {
        gradient(cr, 0., 900., &[0x040405, 0x09090b, 0x050506]);
    }
    // Subtle Vercel architectural radial glow near top center.
    let glow = RadialGradient::new(800., 280., 30., 800., 280., 680.);
    let alpha = if carbon { 0.14 } else { 0.09 };
    glow.add_color_stop_rgba(0., 1., 1., 1., alpha);
    glow.add_color_stop_rgba(1., 1., 1., 1., 0.);
    let _ = cr.set_source(&glow);
    cr.rectangle(0., 0., 1600., 900.);
    let _ = cr.fill();

    // Subtle hairline grid.
    cr.set_source_rgba(1., 1., 1., if carbon { 0.045 } else { 0.032 });
    cr.set_line_width(1.);
    for i in 1..16 {
        let x = i as f64 * 100.;
        cr.move_to(x, 0.);
        cr.line_to(x, 900.);
        let _ = cr.stroke();
    }
    for j in 1..9 {
        let y = j as f64 * 100.;
        cr.move_to(0., y);
        cr.line_to(1600., y);
        let _ = cr.stroke();
    }

    // Minimalist monochrome horizon geometry.
    let layers: &[(u32, f64, f64, f64)] = if carbon {
        &[
            (0x18181d, 610., 540., 600.),
            (0x111115, 680., 640., 690.),
            (0x09090b, 770., 740., 760.),
        ]
    } else {
        &[
            (0x111114, 620., 555., 610.),
            (0x0b0b0d, 700., 655., 695.),
            (0x060607, 780., 748., 770.),
        ]
    };
    for &(color, start, mid, end) in layers {
        cr.move_to(0., start);
        cr.curve_to(420., start - 40., 1080., mid + 40., 1600., end);
        cr.line_to(1600., 900.);
        cr.line_to(0., 900.);
        cr.close_path();
        fill(cr, color);
    }
}

fn draw(cr: &Context, w: f64, h: f64, key: &str) {
    if key == "bloom" {
        cr.scale(w / 1600., h / 900.);
        gradient(cr, 0., 900., &[0x111726, 0x372338, 0x812d52]);
        for (x, y, r, intensity) in [(1040., 480., 680., 0.46), (340., 840., 640., 0.32)] {
            let glow = RadialGradient::new(x, y, 0., x, y, r);
            glow.add_color_stop_rgba(0., 1., 0.32, 0.46, intensity);
            glow.add_color_stop_rgba(1., 0.84, 0.24, 0.39, 0.);
            let _ = cr.set_source(&glow);
            let _ = cr.paint();
        }
        // Curved overlapping sheets, each with a soft rim and shaded reverse.
        for (i, (start, c1, c2, end, hue)) in [
            (760., 780., 140., 540., 0xa84062),
            (610., -180., 1060., 720., 0x642641),
            (960., 940., -200., 370., 0xc95369),
            (790., 290., 1120., 620., 0x923454),
            (1030., 890., 350., 580., 0x502244),
            (750., 510., 1060., 870., 0x391b36),
        ]
        .into_iter()
        .enumerate()
        {
            let (r, g, b) = rgb(hue);
            let brush = LinearGradient::new(0., 300., 1600., 750.);
            for (p, k) in [
                (0., 0.36),
                (0.24, 1.),
                (0.52, 0.28),
                (0.78, 1.08),
                (1., 0.45),
            ] {
                let t = if i % 2 == 0 { p } else { 1. - p };
                brush.add_color_stop_rgb(t, r * k, g * k, b * k + 0.045);
            }
            cr.move_to(-8., start);
            cr.curve_to(500., c1, 1180., c2, 1608., end);
            cr.line_to(1608., 1080.);
            cr.line_to(-8., 1080.);
            cr.close_path();
            let _ = cr.set_source(&brush);
            let _ = cr.fill_preserve();
            for (width, alpha) in [(24., 0.018), (10., 0.04), (4., 0.075), (1.4, 0.32)] {
                cr.set_source_rgba(1., 0.76, 0.8, alpha);
                cr.set_line_width(width);
                let _ = cr.stroke_preserve();
            }
            cr.new_path();
        }
        return;
    }
    if key == "obsidian" || key == "carbon" {
        draw_vercel(cr, w, h, key == "carbon");
        return;
    }
    let (sky, land, sun) = match key {
        "dusk" => (
            [0x211c49, 0x714175, 0xe38383, 0xffcb91],
            [0xa7566b, 0x713660, 0x492c56, 0x251d41, 0x171632],
            0xffedb5,
        ),
        "forest" => (
            [0x0b3542, 0x23726f, 0x8ac0a0, 0xffdf98],
            [0x5d9681, 0x31776e, 0x185759, 0x103943, 0x092530],
            0xfff5c2,
        ),
        _ => (
            [0x0b2046, 0x155482, 0x4aa8bc, 0xc0ebe1],
            [0x5299ae, 0x266d92, 0x16476b, 0x102e52, 0x091c38],
            0xe9fff4,
        ),
    };
    cr.scale(w / 1600., h / 900.);
    gradient(cr, 0., 578., &sky);
    let (r, g, b) = rgb(sun);
    let halo = RadialGradient::new(1180., 346., 32., 1180., 346., 396.);
    halo.add_color_stop_rgba(0., r, g, b, 0.42);
    halo.add_color_stop_rgba(1., r, g, b, 0.);
    let _ = cr.set_source(&halo);
    cr.rectangle(0., 0., 1600., 576.);
    let _ = cr.fill();
    let _ = cr.save();
    cr.translate(1180., 346.);
    cr.scale((h / w) * 1600. / 900., 1.);
    cr.arc(0., 0., 72., 0., std::f64::consts::TAU);
    fill(cr, sun);
    let _ = cr.restore();
    // Offset ridges share a horizon with the reflection below.
    let ridges = [
        [
            321., 282., 340., 238., 330., 370., 411., 380., 423., 361., 427., 452., 392., 410.,
            346., 273., 308.,
        ],
        [
            412., 335., 407., 381., 426., 462., 432., 402., 470., 498., 462., 511., 486., 427.,
            404., 344., 391.,
        ],
        [
            353., 392., 441., 478., 451., 509., 485., 528., 555., 566., 550., 542., 504., 488.,
            438., 453., 386.,
        ],
        [
            430., 458., 494., 511., 540., 577., 577., 577., 577., 577., 577., 577., 574., 548.,
            509., 486., 443.,
        ],
    ];
    for (i, ridge) in ridges.iter().enumerate() {
        cr.move_to(0., 578.);
        for (x, y) in ridge.iter().enumerate() {
            cr.line_to(x as f64 * 100., *y);
        }
        cr.line_to(1600., 578.);
        cr.close_path();
        fill(cr, land[i]);
    }
    gradient(cr, 576., 900., &[sky[2], land[1], land[3]]);
    for n in 0..68 {
        let t = n as f64 / 68.;
        let x = 1180. + (t * 712.).sin() * (18. + t * 94.);
        let width = (0.6 + (t * 422.).cos() * 0.32) * (75. + t * 178.);
        cr.set_source_rgba(r, g, b, (1. - t) * 0.45);
        cr.rectangle(x - width / 2., 576. + t * t * 306., width, 1. + t * 2.);
        let _ = cr.fill();
    }
    for (color, start, mid, end) in [(land[3], 500., 744., 636.), (land[4], 629., 842., 725.)] {
        cr.move_to(0., start);
        cr.curve_to(252., start + 84., 434., mid - 12., 790., mid);
        cr.curve_to(1150., mid + 20., 1390., end + 15., 1600., end);
        cr.line_to(1600., 900.);
        cr.line_to(0., 900.);
        cr.close_path();
        fill(cr, color);
    }
}

pub fn scene(key: &str) -> gtk::DrawingArea {
    let key = key.to_owned();
    let area = gtk::DrawingArea::builder()
        .hexpand(true)
        .vexpand(true)
        .build();
    area.set_draw_func(move |_, cr, w, h| draw(cr, w as f64, h as f64, &key));
    area
}

pub fn bind(window: &gtk::ApplicationWindow, prefs: &gio::Settings) {
    let apply = {
        let weak = window.downgrade();
        move |prefs: &gio::Settings, _: &str| {
            let Some(win) = weak.upgrade() else { return };
            let path = prefs.string("wallpaper").to_string();
            win.set_child(Some(&scene(&prefs.string("background"))));
            if path.is_empty() {
                return;
            }
            let weak = win.downgrade();
            let prefs = prefs.clone();
            glib::spawn_future_local(async move {
                let file = gio::File::for_path(&path);
                let Ok(stream) = file.read_future(glib::Priority::DEFAULT).await else {
                    return;
                };
                let Ok(photo) =
                    Pixbuf::from_stream_at_scale_future(&stream, 3840, 2160, true).await
                else {
                    return;
                };
                if prefs.string("wallpaper").as_str() != path {
                    return;
                }
                let Some(win) = weak.upgrade() else { return };
                let area = gtk::DrawingArea::new();
                area.set_draw_func(move |_, cr, w, h| {
                    let scale =
                        (w as f64 / photo.width() as f64).max(h as f64 / photo.height() as f64);
                    cr.translate(
                        (w as f64 - photo.width() as f64 * scale) / 2.,
                        (h as f64 - photo.height() as f64 * scale) / 2.,
                    );
                    cr.scale(scale, scale);
                    cr.set_source_pixbuf(&photo, 0., 0.);
                    let _ = cr.paint();
                });
                win.set_child(Some(&area));
            });
        }
    };
    apply(prefs, "");
    prefs.connect_changed(Some("background"), apply.clone());
    prefs.connect_changed(Some("wallpaper"), apply);
}

/// Sample wallpaper at low resolution, then interpolate behind the panel.
/// This keeps the software renderer independent of compositor effects.
pub fn glass(body: &gtk::Box, prefs: &gio::Settings) -> gtk::Overlay {
    let overlay = gtk::Overlay::new();
    overlay.add_css_class("glass");
    overlay.set_overflow(gtk::Overflow::Hidden);
    let sample = gtk::DrawingArea::new();
    sample.set_can_target(false);
    sample.set_opacity(0.88);
    overlay.set_child(Some(&sample));
    overlay.add_overlay(body);
    overlay.set_measure_overlay(body, true);
    let weak = sample.downgrade();
    let refresh = move |prefs: &gio::Settings, _: &str| {
        let Some(area) = weak.upgrade() else { return };
        let key = prefs.string("background");
        let path = prefs.string("wallpaper");
        let Ok(surface) = gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, 32, 18)
        else {
            return;
        };
        let Ok(ctx) = Context::new(&surface) else {
            return;
        };
        draw(&ctx, 32., 18., &key);
        area.set_draw_func(move |_, cr, w, h| {
            cr.scale(w as f64 / 32., h as f64 / 18.);
            let _ = cr.set_source_surface(&surface, 0., 0.);
            cr.source().set_extend(gtk::cairo::Extend::Pad);
            cr.source().set_filter(gtk::cairo::Filter::Bilinear);
            let _ = cr.paint();
        });
        if path.is_empty() {
            return;
        }
        let weak = area.downgrade();
        let prefs = prefs.clone();
        glib::spawn_future_local(async move {
            let file = gio::File::for_path(path.as_str());
            let Ok(stream) = file.read_future(glib::Priority::LOW).await else {
                return;
            };
            let Ok(photo) = Pixbuf::from_stream_at_scale_future(&stream, 32, 18, false).await
            else {
                return;
            };
            if prefs.string("wallpaper") != path {
                return;
            }
            if let Some(area) = weak.upgrade() {
                area.set_draw_func(move |_, cr, w, h| {
                    cr.scale(w as f64 / 32., h as f64 / 18.);
                    cr.set_source_pixbuf(&photo, 0., 0.);
                    cr.source().set_extend(gtk::cairo::Extend::Pad);
                    cr.source().set_filter(gtk::cairo::Filter::Bilinear);
                    let _ = cr.paint();
                });
            }
        });
    };
    refresh(prefs, "");
    prefs.connect_changed(Some("background"), refresh.clone());
    prefs.connect_changed(Some("wallpaper"), refresh);
    overlay
}
