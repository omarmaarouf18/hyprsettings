use super::{combo, group, icon_button, on_selected, shell_switch, status_row, Ctx, Dynamic};
use crate::cmd;
use adw::prelude::*;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub index: u64,
    pub name: String,
    pub label: String,
    pub volume: u32,
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub index: u64,
    pub app: String,
    pub icon: String,
    pub volume: u32,
    pub muted: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub sinks: Vec<Device>,
    pub sources: Vec<Device>,
    pub streams: Vec<Stream>,
    pub default_sink: String,
    pub default_source: String,
}

impl State {
    /// What the layout depends on; volumes changing doesn't need a rebuild.
    fn shape(&self) -> Vec<String> {
        let mut v: Vec<String> = self.sinks.iter().chain(&self.sources).map(|d| d.name.clone()).collect();
        v.extend(self.streams.iter().map(|s| format!("{}:{}", s.index, s.app)));
        v.push(self.default_sink.clone());
        v.push(self.default_source.clone());
        v
    }
}

/// Average of the channel percentages ("front-left": {"value_percent": "45%"}).
fn volume_of(v: &Value) -> u32 {
    let Some(obj) = v.get("volume").and_then(Value::as_object) else { return 0 };
    let vals: Vec<u32> = obj
        .values()
        .filter_map(|c| c.get("value_percent")?.as_str()?.trim_end_matches('%').trim().parse().ok())
        .collect();
    if vals.is_empty() {
        0
    } else {
        vals.iter().sum::<u32>() / vals.len() as u32
    }
}

fn prop<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get("properties")?.get(key)?.as_str()
}

pub fn parse_devices(json: &str, skip_monitors: bool) -> Vec<Device> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    items
        .iter()
        .filter(|d| {
            !skip_monitors
                || !(d.get("name").and_then(Value::as_str).unwrap_or("").ends_with(".monitor")
                    || prop(d, "device.class") == Some("monitor"))
        })
        .map(|d| Device {
            index: d.get("index").and_then(Value::as_u64).unwrap_or(0),
            name: d.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
            label: d
                .get("description")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .or_else(|| d.get("name").and_then(Value::as_str))
                .unwrap_or("Unknown")
                .to_string(),
            volume: volume_of(d),
            muted: d.get("mute").and_then(Value::as_bool).unwrap_or(false),
        })
        .collect()
}

pub fn parse_streams(json: &str) -> Vec<Stream> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    items
        .iter()
        .filter(|s| prop(s, "application.id") != Some("org.PulseAudio.pavucontrol"))
        .map(|s| Stream {
            index: s.get("index").and_then(Value::as_u64).unwrap_or(0),
            app: prop(s, "application.name")
                .or_else(|| prop(s, "media.name"))
                .unwrap_or("App")
                .to_string(),
            icon: prop(s, "application.icon_name").unwrap_or("audio-x-generic-symbolic").to_string(),
            volume: volume_of(s),
            muted: s.get("mute").and_then(Value::as_bool).unwrap_or(false),
        })
        .collect()
}

fn gather() -> Result<State, String> {
    let sinks = cmd::run_str("pactl", &["-f", "json", "list", "sinks"])?;
    let sources = cmd::run_str("pactl", &["-f", "json", "list", "sources"]).unwrap_or_default();
    let streams = cmd::run_str("pactl", &["-f", "json", "list", "sink-inputs"]).unwrap_or_default();
    Ok(State {
        sinks: parse_devices(&sinks, false),
        sources: parse_devices(&sources, true),
        streams: parse_streams(&streams),
        default_sink: cmd::run_str("pactl", &["get-default-sink"]).unwrap_or_default().trim().to_string(),
        default_source: cmd::run_str("pactl", &["get-default-source"]).unwrap_or_default().trim().to_string(),
    })
}

/// Sends at most one `pactl` at a time while a slider moves, always ending on the last value.
struct Throttle {
    busy: Cell<bool>,
    next: RefCell<Option<Vec<String>>>,
}

impl Throttle {
    fn new() -> Rc<Self> {
        Rc::new(Self { busy: Cell::new(false), next: RefCell::new(None) })
    }

    fn send(self: &Rc<Self>, args: Vec<String>) {
        if self.busy.get() {
            *self.next.borrow_mut() = Some(args);
            return;
        }
        self.busy.set(true);
        let me = self.clone();
        cmd::bg(
            move || cmd::run("pactl", &args),
            move |_| {
                me.busy.set(false);
                if let Some(next) = me.next.borrow_mut().take() {
                    me.send(next);
                }
            },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn volume_row(title: &str, icon: &str, volume: u32, muted: bool, max: f64, kind: &'static str, target: String, ctx: &Ctx) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_use_markup(false);
    row.set_title(title);
    row.add_prefix(&gtk::Image::from_icon_name(icon));
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, max, 1.0);
    scale.set_value(volume as f64);
    scale.set_hexpand(true);
    scale.set_width_request(220);
    scale.set_draw_value(false);
    scale.set_valign(gtk::Align::Center);
    if max > 100.0 {
        scale.add_mark(100.0, gtk::PositionType::Bottom, None);
    }
    let label = gtk::Label::new(Some(&format!("{volume}%")));
    label.set_width_chars(4);
    label.add_css_class("numeric");
    let mute = icon_button(if muted { "audio-volume-muted-symbolic" } else { "audio-volume-high-symbolic" }, "Mute");
    let muted = Rc::new(Cell::new(muted));
    scale.set_sensitive(!muted.get());
    row.add_suffix(&scale);
    row.add_suffix(&label);
    row.add_suffix(&mute);

    let throttle = Throttle::new();
    {
        let (target, label) = (target.clone(), label.clone());
        scale.connect_value_changed(move |s| {
            let v = s.value().round() as u32;
            label.set_text(&format!("{v}%"));
            throttle.send(vec![format!("set-{kind}-volume"), target.clone(), format!("{v}%")]);
        });
    }
    {
        let ctx = ctx.clone();
        let scale = scale.clone();
        mute.connect_clicked(move |b| {
            let now = !muted.get();
            muted.set(now);
            b.set_icon_name(if now { "audio-volume-muted-symbolic" } else { "audio-volume-high-symbolic" });
            scale.set_sensitive(!now);
            let ctx = ctx.clone();
            let flag = if now { "1" } else { "0" };
            cmd::spawn("pactl", &[&format!("set-{kind}-mute"), &target, flag], move |r| {
                if let Err(e) = r {
                    ctx.toast(&format!("Sound: {e}"));
                }
            });
        });
    }
    row
}

#[allow(clippy::too_many_arguments)]
fn device_group(ctx: &Ctx, refresh: &Rc<dyn Fn()>, title: &str, icon: &str, devices: &[Device], default: &str, kind: &'static str, max: f64) -> adw::PreferencesGroup {
    let g = group(title, None);
    if devices.is_empty() {
        g.add(&status_row(if kind == "sink" { "No speakers or headphones found" } else { "No microphone found" }, ""));
        return g;
    }
    let options: Vec<(&str, &str)> = devices.iter().map(|d| (d.name.as_str(), d.label.as_str())).collect();
    let pick = combo(if kind == "sink" { "Output device" } else { "Input device" }, "", &options, default);
    let names: Vec<String> = devices.iter().map(|d| d.name.clone()).collect();
    {
        let (ctx, refresh) = (ctx.clone(), refresh.clone());
        let current = default.to_string();
        on_selected(&pick, move |i| {
            let name = names[i].clone();
            if name == current {
                return;
            }
            let (ctx, refresh) = (ctx.clone(), refresh.clone());
            cmd::spawn("pactl", &[&format!("set-default-{kind}"), &name], move |r| match r {
                Ok(_) => refresh(),
                Err(e) => ctx.toast(&format!("Sound: {e}")),
            });
        });
    }
    g.add(&pick);
    let dev = devices.iter().find(|d| d.name == default).unwrap_or(&devices[0]);
    g.add(&volume_row("Volume", icon, dev.volume, dev.muted, max, kind, dev.name.clone(), ctx));
    g
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let dynamic = Dynamic::new();
    let last: Rc<RefCell<Option<State>>> = Rc::new(RefCell::new(None));

    // Shell sounds stay in place; device groups are rebuilt above them.
    let sounds = group("System sounds", None);
    if ctx.shell.available() {
        sounds.add(&shell_switch(ctx, "Sound when changing volume", "", &["audio", "enable_volume_sounds"], false));
        sounds.add(&shell_switch(ctx, "Allow volume above 100%", "Can distort the sound", &["audio", "enable_overdrive"], false));
    }

    let refresh: super::Slot = Rc::new(RefCell::new(None));
    let refresh_fn: Rc<dyn Fn()> = {
        let (ctx, dynamic, last, refresh, sounds) = (ctx.clone(), dynamic.clone(), last.clone(), refresh.clone(), sounds.clone());
        Rc::new(move || {
            if !dynamic.begin() {
                return;
            }
            let (ctx, dynamic, last, refresh, sounds) = (ctx.clone(), dynamic.clone(), last.clone(), refresh.clone(), sounds.clone());
            cmd::bg(gather, move |result| {
                let again = refresh.borrow().clone();
                match result {
                    Err(e) => {
                        let g = group("Sound", None);
                        let hint = if cmd::exists("pactl") { e } else { "Install it with: sudo dnf install pulseaudio-utils".into() };
                        g.add(&status_row("Can't reach the sound system", &hint));
                        dynamic.replace(vec![g]);
                        *last.borrow_mut() = None;
                    }
                    Ok(state) => {
                        let same = last.borrow().as_ref().is_some_and(|old| old.shape() == state.shape());
                        if !same {
                            let r = again.clone().unwrap_or_else(|| Rc::new(|| {}));
                            let max = if ctx.shell.bool(&["audio", "enable_overdrive"], false) { 150.0 } else { 100.0 };
                            let mut groups = vec![
                                device_group(&ctx, &r, "Output", "audio-speakers-symbolic", &state.sinks, &state.default_sink, "sink", max),
                                device_group(&ctx, &r, "Input", "audio-input-microphone-symbolic", &state.sources, &state.default_source, "source", max),
                            ];
                            let apps = group("Apps", Some("Volume of each app that is playing sound."));
                            if state.streams.is_empty() {
                                apps.add(&status_row("No apps are playing sound", ""));
                            }
                            for s in &state.streams {
                                apps.add(&volume_row(&s.app, &s.icon, s.volume, s.muted, max, "sink-input", s.index.to_string(), &ctx));
                            }
                            groups.push(apps);
                            groups.push(sounds.clone());
                            // `sounds` is reused; replace() detaches the old groups before adding.
                            dynamic.replace(groups);
                            *last.borrow_mut() = Some(state);
                        }
                    }
                }
                if dynamic.finish() {
                    if let Some(r) = again {
                        r();
                    }
                }
            });
        })
    };
    *refresh.borrow_mut() = Some(refresh_fn.clone());
    dynamic.auto_refresh(4, refresh_fn);
    dynamic.page.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINKS: &str = r#"[{"index":56,"name":"alsa_output.pci.analog-stereo","description":"Built-in Audio Analog Stereo","mute":false,
        "volume":{"front-left":{"value":32768,"value_percent":"50%","db":"-18 dB"},"front-right":{"value":39321,"value_percent":"60%","db":"-13 dB"}},
        "properties":{"device.class":"sound"}},
        {"index":57,"name":"alsa_output.hdmi.monitor","description":"Monitor of HDMI","mute":true,"volume":{},"properties":{"device.class":"monitor"}}]"#;

    #[test]
    fn devices_average_channels_and_skip_monitors() {
        let all = parse_devices(SINKS, false);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].volume, 55);
        assert_eq!(all[0].label, "Built-in Audio Analog Stereo");
        let real = parse_devices(SINKS, true);
        assert_eq!(real.len(), 1);
    }

    #[test]
    fn streams_use_the_app_name() {
        let json = r#"[{"index":9,"sink":56,"mute":false,"volume":{"mono":{"value_percent":"80%"}},
            "properties":{"application.name":"Firefox","application.icon_name":"firefox"}}]"#;
        let s = parse_streams(json);
        assert_eq!(s[0].app, "Firefox");
        assert_eq!(s[0].volume, 80);
    }
}
