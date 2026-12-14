use gtk::{gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::Cell;
use std::collections::HashMap;
use std::process::Command;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SinkInfo {
    pub index: String,
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SinkInput {
    pub id: String,
    pub app_name: String,
    pub volume_pct: u32,
    pub muted: bool,
}

pub fn run_cmd(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("timeout")
        .arg("4")
        .arg(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn parse_wpctl_volume(raw: &str) -> Option<(u32, bool)> {
    let val = raw
        .trim()
        .strip_prefix("Volume:")?
        .split_whitespace()
        .next()?
        .parse::<f32>()
        .ok()?;
    let pct = (val * 100.0).round().clamp(0.0, 150.0) as u32;
    Some((pct, raw.contains("[MUTED]")))
}

pub fn parse_pactl_sinks(short_raw: &str, full_raw: &str) -> Vec<SinkInfo> {
    let mut descs = HashMap::new();
    let mut cur_name: Option<String> = None;
    for line in full_raw.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix("Name:") {
            cur_name = Some(name.trim().to_owned());
        } else if let (Some(name), Some(desc)) =
            (cur_name.as_ref(), trimmed.strip_prefix("Description:"))
        {
            descs.insert(name.clone(), desc.trim().to_owned());
        }
    }
    short_raw
        .lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 {
                return None;
            }
            let idx = cols[0].trim().to_owned();
            let name = cols[1].trim().to_owned();
            let description = descs.get(&name).cloned().unwrap_or_else(|| name.clone());
            Some(SinkInfo {
                index: idx,
                name,
                description,
            })
        })
        .collect()
}

pub fn parse_pactl_sink_inputs(raw: &str) -> Vec<SinkInput> {
    let mut out = Vec::new();
    let mut id: Option<String> = None;
    let mut app_name = String::new();
    let mut media_name = String::new();
    let mut muted = false;
    let mut volume_pct: u32 = 100;

    let flush = |out: &mut Vec<SinkInput>,
                 id: &mut Option<String>,
                 app_name: &mut String,
                 media_name: &mut String,
                 volume_pct: &mut u32,
                 muted: &mut bool| {
        if let Some(stream_id) = id.take() {
            let title = if !app_name.is_empty() && !media_name.is_empty() && app_name != media_name {
                format!("{app_name} · {media_name}")
            } else if !app_name.is_empty() {
                app_name.clone()
            } else if !media_name.is_empty() {
                media_name.clone()
            } else {
                format!("Stream #{stream_id}")
            };
            out.push(SinkInput {
                id: stream_id,
                app_name: title,
                volume_pct: *volume_pct,
                muted: *muted,
            });
        }
        app_name.clear();
        media_name.clear();
        *volume_pct = 100;
        *muted = false;
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Sink Input #") {
            flush(
                &mut out,
                &mut id,
                &mut app_name,
                &mut media_name,
                &mut volume_pct,
                &mut muted,
            );
            id = Some(rest.trim().to_owned());
        } else if let Some(val) = trimmed.strip_prefix("Mute:") {
            muted = val.trim().eq_ignore_ascii_case("yes");
        } else if let Some(val) = trimmed.strip_prefix("Volume:") {
            for part in val.split_whitespace() {
                if let Some(p) = part.strip_suffix('%')
                    && let Ok(parsed) = p.parse::<u32>()
                {
                    volume_pct = parsed.min(150);
                    break;
                }
            }
        } else if let Some(val) = trimmed.strip_prefix("application.name = ") {
            app_name = val.trim_matches('"').to_owned();
        } else if let Some(val) = trimmed.strip_prefix("media.name = ") {
            media_name = val.trim_matches('"').to_owned();
        }
    }
    flush(
        &mut out,
        &mut id,
        &mut app_name,
        &mut media_name,
        &mut volume_pct,
        &mut muted,
    );
    out
}

pub fn build_mixer(app: &gtk::Application, margin: i32, prefs: &gtk::gio::Settings) -> gtk::ApplicationWindow {
    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .decorated(false)
        .title("Volume Mixer")
        .default_width(396)
        .hide_on_close(true)
        .build();
    win.init_layer_shell();
    win.set_namespace(Some("gyos-panel"));
    win.add_css_class("panel-window");
    win.set_layer(Layer::Overlay);
    win.set_exclusive_zone(-1);
    win.set_anchor(Edge::Right, true);
    win.set_anchor(Edge::Bottom, true);
    win.set_margin(Edge::Right, 12);
    win.set_margin(Edge::Bottom, margin);
    win.set_keyboard_mode(KeyboardMode::Exclusive);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("panel");
    win.set_child(Some(&gyos_shell::wallpaper::glass(&body, prefs)));

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = gtk::Label::builder()
        .label("Volume Mixer")
        .xalign(0.)
        .hexpand(true)
        .build();
    title.add_css_class("heading");
    header.append(&title);
    let close = gtk::Button::builder()
        .icon_name("window-close-symbolic")
        .tooltip_text("Close (Esc)")
        .build();
    let weak = win.downgrade();
    close.connect_clicked(move |_| {
        if let Some(w) = weak.upgrade() {
            w.hide();
        }
    });
    header.append(&close);
    body.append(&header);

    // Master output card
    let out_card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    out_card.add_css_class("mixer-card");
    let out_head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let out_label = gtk::Label::builder()
        .label("Output")
        .xalign(0.)
        .hexpand(true)
        .build();
    let out_pct = gtk::Label::new(Some("100%"));
    let out_mute = gtk::Button::with_label("Mute");
    out_head.append(&out_label);
    out_head.append(&out_pct);
    out_head.append(&out_mute);
    let out_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0., 100., 2.);
    out_scale.set_draw_value(false);
    out_scale.set_hexpand(true);
    out_card.append(&out_head);
    out_card.append(&out_scale);

    let device_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let dev_lbl = gtk::Label::new(Some("Device"));
    dev_lbl.add_css_class("muted");
    let device_dropdown = gtk::DropDown::from_strings(&["Default output"]);
    device_dropdown.set_hexpand(true);
    device_row.append(&dev_lbl);
    device_row.append(&device_dropdown);
    out_card.append(&device_row);
    body.append(&out_card);

    // Microphone card
    let mic_card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    mic_card.add_css_class("mixer-card");
    let mic_head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let mic_label = gtk::Label::builder()
        .label("Microphone")
        .xalign(0.)
        .hexpand(true)
        .build();
    let mic_pct = gtk::Label::new(Some("100%"));
    let mic_mute = gtk::Button::with_label("Mute");
    mic_head.append(&mic_label);
    mic_head.append(&mic_pct);
    mic_head.append(&mic_mute);
    let mic_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0., 100., 2.);
    mic_scale.set_draw_value(false);
    mic_scale.set_hexpand(true);
    mic_card.append(&mic_head);
    mic_card.append(&mic_scale);
    body.append(&mic_card);

    // Per-app streams
    let streams_lbl = gtk::Label::builder()
        .label("Application Volumes")
        .xalign(0.)
        .build();
    streams_lbl.add_css_class("muted");
    body.append(&streams_lbl);
    let streams_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.append(&streams_box);

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let refresh_btn = gtk::Button::with_label("Refresh");
    let adv_btn = gtk::Button::with_label("Full Mixer (pavucontrol)");
    adv_btn.set_hexpand(true);
    let weak_win = win.downgrade();
    adv_btn.connect_clicked(move |_| {
        if let Some(w) = weak_win.upgrade() {
            w.hide();
        }
        let _ = gio::Subprocess::newv(&["pavucontrol".as_ref()], gio::SubprocessFlags::NONE);
    });
    footer.append(&refresh_btn);
    footer.append(&adv_btn);
    body.append(&footer);

    let updating = Rc::new(Cell::new(false));
    let sink_names: Rc<std::cell::RefCell<Vec<String>>> = Rc::new(std::cell::RefCell::new(Vec::new()));

    let refresh: Rc<dyn Fn()> = {
        let updating = updating.clone();
        let out_scale = out_scale.clone();
        let out_pct = out_pct.clone();
        let out_mute = out_mute.clone();
        let mic_scale = mic_scale.clone();
        let mic_pct = mic_pct.clone();
        let mic_mute = mic_mute.clone();
        let device_dropdown = device_dropdown.clone();
        let sink_names = sink_names.clone();
        let streams_box = streams_box.clone();
        Rc::new(move || {
            let updating = updating.clone();
            let out_scale = out_scale.clone();
            let out_pct = out_pct.clone();
            let out_mute = out_mute.clone();
            let mic_scale = mic_scale.clone();
            let mic_pct = mic_pct.clone();
            let mic_mute = mic_mute.clone();
            let device_dropdown = device_dropdown.clone();
            let sink_names = sink_names.clone();
            let streams_box = streams_box.clone();

            glib::spawn_future_local(async move {
                let Ok((out_v, mic_v, sinks, default_sink, inputs)) = gio::spawn_blocking(|| {
                    let out_v = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])
                        .and_then(|s| parse_wpctl_volume(&s));
                    let mic_v = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
                        .and_then(|s| parse_wpctl_volume(&s));
                    let short_sinks = run_cmd("pactl", &["list", "short", "sinks"]).unwrap_or_default();
                    let full_sinks = run_cmd("pactl", &["list", "sinks"]).unwrap_or_default();
                    let sinks = parse_pactl_sinks(&short_sinks, &full_sinks);
                    let default_sink = run_cmd("pactl", &["get-default-sink"])
                        .map(|s| s.trim().to_owned())
                        .unwrap_or_default();
                    let inputs_raw = run_cmd("pactl", &["list", "sink-inputs"]).unwrap_or_default();
                    let inputs = parse_pactl_sink_inputs(&inputs_raw);
                    (out_v, mic_v, sinks, default_sink, inputs)
                })
                .await
                else {
                    return;
                };

                updating.set(true);
                if let Some((pct, muted)) = out_v {
                    out_scale.set_sensitive(true);
                    out_mute.set_sensitive(true);
                    out_scale.set_value(pct as f64);
                    out_pct.set_label(&format!("{pct}%{}", if muted { " (Muted)" } else { "" }));
                    out_mute.set_label(if muted { "Unmute" } else { "Mute" });
                } else {
                    out_scale.set_sensitive(false);
                    out_mute.set_sensitive(false);
                    out_pct.set_label("Unavailable");
                }
                if let Some((pct, muted)) = mic_v {
                    mic_scale.set_sensitive(true);
                    mic_mute.set_sensitive(true);
                    mic_scale.set_value(pct as f64);
                    mic_pct.set_label(&format!("{pct}%{}", if muted { " (Muted)" } else { "" }));
                    mic_mute.set_label(if muted { "Unmute" } else { "Mute" });
                } else {
                    mic_scale.set_sensitive(false);
                    mic_mute.set_sensitive(false);
                    mic_pct.set_label("Unavailable");
                }

                let mut names = Vec::new();
                let mut descs = Vec::new();
                let mut active_idx = 0u32;
                for (i, s) in sinks.iter().enumerate() {
                    if s.name == default_sink {
                        active_idx = i as u32;
                    }
                    names.push(s.name.clone());
                    descs.push(s.description.clone());
                }
                *sink_names.borrow_mut() = names;
                if descs.is_empty() {
                    descs.push("No audio output devices".to_owned());
                }
                let refs: Vec<&str> = descs.iter().map(String::as_str).collect();
                let model = gtk::StringList::new(&refs);
                device_dropdown.set_model(Some(&model));
                device_dropdown.set_selected(active_idx);
                updating.set(false);

                while let Some(child) = streams_box.first_child() {
                    streams_box.remove(&child);
                }
                if inputs.is_empty() {
                    let none = gtk::Label::builder()
                        .label("No active audio streams")
                        .xalign(0.)
                        .build();
                    none.add_css_class("muted");
                    streams_box.append(&none);
                } else {
                    for stream in inputs {
                        let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
                        card.add_css_class("mixer-card");
                        let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                        let name = gtk::Label::builder()
                            .label(&stream.app_name)
                            .xalign(0.)
                            .hexpand(true)
                            .ellipsize(gtk::pango::EllipsizeMode::End)
                            .build();
                        let pct = gtk::Label::new(Some(&format!(
                            "{}%{}",
                            stream.volume_pct,
                            if stream.muted { " (Muted)" } else { "" }
                        )));
                        let mute = gtk::Button::with_label(if stream.muted {
                            "Unmute"
                        } else {
                            "Mute"
                        });
                        top.append(&name);
                        top.append(&pct);
                        top.append(&mute);

                        let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0., 100., 2.);
                        slider.set_draw_value(false);
                        slider.set_value(stream.volume_pct as f64);
                        let sid = stream.id.clone();
                        let pct_lbl = pct.clone();
                        slider.connect_value_changed(move |sc| {
                            let val = sc.value().round() as u32;
                            pct_lbl.set_label(&format!("{val}%"));
                            let arg = format!("{val}%");
                            let sid = sid.clone();
                            gio::spawn_blocking(move || {
                                let _ = run_cmd("pactl", &["set-sink-input-volume", &sid, &arg]);
                            });
                        });
                        let sid_m = stream.id.clone();
                        mute.connect_clicked(move |b| {
                            let is_unmute = b.label().as_deref() == Some("Unmute");
                            b.set_label(if is_unmute { "Mute" } else { "Unmute" });
                            let sid = sid_m.clone();
                            gio::spawn_blocking(move || {
                                let _ = run_cmd("pactl", &["set-sink-input-mute", &sid, "toggle"]);
                            });
                        });
                        card.append(&top);
                        card.append(&slider);
                        streams_box.append(&card);
                    }
                }
            });
        })
    };

    {
        let u = updating.clone();
        let pct_lbl = out_pct.clone();
        out_scale.connect_value_changed(move |sc| {
            if u.get() {
                return;
            }
            let val = sc.value().round() as u32;
            pct_lbl.set_label(&format!("{val}%"));
            let arg = format!("{:.2}", val as f32 / 100.0);
            gio::spawn_blocking(move || {
                let _ = run_cmd("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &arg]);
            });
        });
    }
    {
        let r = refresh.clone();
        out_mute.connect_clicked(move |_| {
            let r = r.clone();
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(|| {
                    run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                })
                .await;
                r();
            });
        });
    }
    {
        let u = updating.clone();
        let pct_lbl = mic_pct.clone();
        mic_scale.connect_value_changed(move |sc| {
            if u.get() {
                return;
            }
            let val = sc.value().round() as u32;
            pct_lbl.set_label(&format!("{val}%"));
            let arg = format!("{:.2}", val as f32 / 100.0);
            gio::spawn_blocking(move || {
                let _ = run_cmd("wpctl", &["set-volume", "@DEFAULT_AUDIO_SOURCE@", &arg]);
            });
        });
    }
    {
        let r = refresh.clone();
        mic_mute.connect_clicked(move |_| {
            let r = r.clone();
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(|| {
                    run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
                })
                .await;
                r();
            });
        });
    }
    {
        let u = updating.clone();
        let sink_names = sink_names.clone();
        device_dropdown.connect_selected_notify(move |dd| {
            if u.get() {
                return;
            }
            let idx = dd.selected() as usize;
            if let Some(target) = sink_names.borrow().get(idx).cloned() {
                gio::spawn_blocking(move || {
                    let _ = run_cmd("pactl", &["set-default-sink", &target]);
                });
            }
        });
    }

    {
        let r = refresh.clone();
        refresh_btn.connect_clicked(move |_| r());
    }
    {
        let r = refresh.clone();
        win.connect_show(move |_| r());
    }

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak_esc = win.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            if let Some(w) = weak_esc.upgrade() {
                w.hide();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    win.add_controller(keys);

    win
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_and_pactl_outputs() {
        assert_eq!(parse_wpctl_volume("Volume: 0.64"), Some((64, false)));
        assert_eq!(parse_wpctl_volume("Volume: 0.42 [MUTED]"), Some((42, true)));

        let short = "42\talsa_output.pci-0000_00_1f.3.analog-stereo\tPipeWire\ts32le 2ch 48000Hz\tRUNNING\n";
        let full = "Sink #42\n\tState: RUNNING\n\tName: alsa_output.pci-0000_00_1f.3.analog-stereo\n\tDescription: Built-in Audio Analog Stereo\n";
        let sinks = parse_pactl_sinks(short, full);
        assert_eq!(sinks.len(), 1);
        assert_eq!(sinks[0].description, "Built-in Audio Analog Stereo");

        let inputs = parse_pactl_sink_inputs(
            "Sink Input #88\n\tMute: no\n\tVolume: front-left: 45875 /  70% / -9.3 dB\n\tProperties:\n\t\tapplication.name = \"Firefox\"\n\t\tmedia.name = \"Playback\"\n",
        );
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0].id, "88");
        assert_eq!(inputs[0].volume_pct, 70);
        assert_eq!(inputs[0].app_name, "Firefox · Playback");
        assert!(!inputs[0].muted);
    }
}
