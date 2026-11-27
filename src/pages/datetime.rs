use super::{button_row, combo, group, on_selected, pick_from_list, status_row, Ctx, Dynamic};
use crate::cmd;
use adw::prelude::*;
use std::collections::BTreeMap;
use std::rc::Rc;

const CLOCK_24: &str = "{:%H:%M}";
const SHELL_LANGS: &[(&str, &str)] = &[
    ("", "Same as the system"),
    ("en", "English"),
    ("ar", "العربية"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("tr", "Türkçe"),
    ("ru", "Русский"),
    ("pt-BR", "Português (Brasil)"),
    ("ja", "日本語"),
    ("ko", "한국어"),
];

pub fn is_12h(fmt: &str) -> bool {
    fmt.contains("%I") || fmt.contains("%l") || fmt.contains("%p") || fmt.contains("%r")
}

/// Turns a 24-hour format into 12-hour, keeping everything else (date, seconds, text).
pub fn to_12h(fmt: &str) -> String {
    if is_12h(fmt) {
        return fmt.to_string();
    }
    let mut out = fmt.replace("%H", "%I").replace("%k", "%l");
    if let Some(sec) = out.find("%S") {
        out.insert_str(sec + 2, " %p");
    } else if let Some(min) = out.find("%M") {
        out.insert_str(min + 2, " %p");
    } else if out.contains("%R") {
        out = out.replacen("%R", "%I:%M %p", 1);
    } else if out.contains("%T") {
        out = out.replacen("%T", "%I:%M:%S %p", 1);
    }
    out
}

pub fn to_24h(fmt: &str) -> String {
    fmt.replace(" %p", "").replace("%p", "").replace("%I", "%H").replace("%l", "%k").replace("%r", "%T")
}

/// Every bar widget that is a clock: `[widget.clock]` or any `[widget.x]` with `type = "clock"`.
fn clock_widgets(shell: &crate::noctalia::Live) -> Vec<String> {
    let mut out: Vec<String> = shell
        .keys(&["widget"])
        .into_iter()
        .filter(|name| name == "clock" || shell.string(&["widget", name, "type"], "") == "clock")
        .collect();
    if out.is_empty() {
        out.push("clock".into());
    }
    out
}

fn set_clock_format(shell: &std::rc::Rc<crate::noctalia::Live>, twelve: bool) {
    let conv = |f: &str| if twelve { to_12h(f) } else { to_24h(f) };
    for w in clock_widgets(shell) {
        for key in ["format", "vertical_format", "tooltip_format"] {
            let current = shell.string(&["widget", &w, key], if key == "format" { CLOCK_24 } else { "" });
            if !current.is_empty() {
                shell.set(&["widget", &w, key], conv(&current).as_str());
            }
        }
    }
    let shell_fmt = shell.string(&["shell", "time_format"], CLOCK_24);
    shell.set(&["shell", "time_format"], conv(&shell_fmt).as_str());
    let event = shell.string(&["calendar", "event_time_format"], "%H:%M");
    shell.set(&["calendar", "event_time_format"], conv(&event).as_str());
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub timezone: String,
    pub ntp: bool,
    pub synced: bool,
    pub locale: String,
}

/// `timedatectl show` prints Key=Value lines.
pub fn parse_kv(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// "System Locale: LANG=en_US.UTF-8\n               LC_TIME=…" → "en_US.UTF-8".
pub fn parse_locale(text: &str) -> String {
    text.split_whitespace()
        .find_map(|w| w.strip_prefix("LANG="))
        .unwrap_or("")
        .to_string()
}

fn gather() -> Result<State, String> {
    let kv = parse_kv(&cmd::run_str("timedatectl", &["show"])?);
    let yes = |k: &str| kv.get(k).is_some_and(|v| v == "yes");
    Ok(State {
        timezone: kv.get("Timezone").cloned().unwrap_or_default(),
        ntp: yes("NTP"),
        synced: yes("NTPSynchronized"),
        locale: parse_locale(&cmd::run_str("localectl", &["status"]).unwrap_or_default()),
    })
}

fn locale_label(code: &str) -> String {
    let base = code.split('.').next().unwrap_or(code);
    let (lang, region) = base.split_once('_').unwrap_or((base, ""));
    let name = match lang {
        "en" => "English",
        "ar" => "Arabic",
        "fr" => "French",
        "de" => "German",
        "es" => "Spanish",
        "it" => "Italian",
        "tr" => "Turkish",
        "ru" => "Russian",
        "pt" => "Portuguese",
        "ja" => "Japanese",
        "ko" => "Korean",
        "zh" => "Chinese",
        "nl" => "Dutch",
        "pl" => "Polish",
        "C" => "Plain (C)",
        other => other,
    };
    if region.is_empty() {
        format!("{name} — {code}")
    } else {
        format!("{name} ({region}) — {code}")
    }
}

fn build_groups(ctx: &Ctx, refresh: &Rc<dyn Fn()>, s: Result<State, String>) -> Vec<adw::PreferencesGroup> {
    let s = match s {
        Ok(s) => s,
        Err(e) => {
            let g = group("Date & Time", None);
            g.add(&status_row("Can't read the system clock settings", &e));
            return vec![g];
        }
    };
    let time = group("Date & Time", None);
    let auto = adw::SwitchRow::new();
    auto.set_title("Set time automatically");
    auto.set_subtitle(if s.synced { "Synced with the internet" } else { "Uses the internet to keep the clock right" });
    auto.set_active(s.ntp);
    {
        let (ctx, refresh) = (ctx.clone(), refresh.clone());
        auto.connect_active_notify(move |r| {
            let (ctx, refresh) = (ctx.clone(), refresh.clone());
            cmd::spawn("timedatectl", &["set-ntp", if r.is_active() { "true" } else { "false" }], move |res| {
                if let Err(e) = res {
                    ctx.toast(&format!("Could not change: {e}"));
                }
                refresh();
            });
        });
    }
    time.add(&auto);

    let now = gtk::glib::DateTime::now_local().ok().and_then(|d| d.format("%A %e %B %Y, %H:%M").ok()).map(|s| s.to_string()).unwrap_or_default();
    let (tz_row, change) = button_row("Time zone", &format!("{} — {}", s.timezone.replace('_', " "), now.trim()), "Change…");
    {
        let (ctx, refresh) = (ctx.clone(), refresh.clone());
        change.connect_clicked(move |button| {
            let (ctx, refresh, button) = (ctx.clone(), refresh.clone(), button.clone());
            cmd::spawn("timedatectl", &["list-timezones"], move |res| {
                let zones: Vec<(String, String)> = res
                    .unwrap_or_default()
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(|z| (z.to_string(), z.replace('_', " ")))
                    .collect();
                pick_from_list(&button, "Time Zone", zones, move |zone| {
                    let (ctx, refresh, z) = (ctx.clone(), refresh.clone(), zone.clone());
                    cmd::spawn("timedatectl", &["set-timezone", &z], move |r| {
                        match r {
                            Ok(_) => ctx.toast(&format!("Time zone set to {}", zone.replace('_', " "))),
                            Err(e) => ctx.toast(&format!("Could not set the time zone: {e}")),
                        }
                        refresh();
                    });
                });
            });
        });
    }
    time.add(&tz_row);

    if ctx.shell.available() {
        // The bar clock has its own format; read it first since that's what people look at.
        let clocks = clock_widgets(&ctx.shell);
        let shown = clocks
            .first()
            .map(|w| ctx.shell.string(&["widget", w, "format"], CLOCK_24))
            .unwrap_or_else(|| ctx.shell.string(&["shell", "time_format"], CLOCK_24));
        let current = if is_12h(&shown) { "12" } else { "24" };
        let clock = combo("Clock format", "Bar, lock screen, control center and calendar", &[("24", "24-hour (14:30)"), ("12", "12-hour (2:30 PM)")], current);
        let shell = ctx.shell.clone();
        on_selected(&clock, move |i| set_clock_format(&shell, i == 1));
        time.add(&clock);
    }

    let lang = group("Language", None);
    let (lang_row, change) = button_row("System language", &locale_label(&s.locale), "Change…");
    lang_row.set_subtitle(&format!("{} · applies after you log out", locale_label(&s.locale)));
    {
        let (ctx, refresh) = (ctx.clone(), refresh.clone());
        change.connect_clicked(move |button| {
            let (ctx, refresh, button) = (ctx.clone(), refresh.clone(), button.clone());
            cmd::spawn("localectl", &["list-locales"], move |res| {
                let items: Vec<(String, String)> = res
                    .unwrap_or_default()
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(|l| (l.to_string(), locale_label(l)))
                    .collect();
                pick_from_list(&button, "Language", items, move |code| {
                    let (ctx, refresh) = (ctx.clone(), refresh.clone());
                    cmd::spawn("localectl", &["set-locale", &format!("LANG={code}")], move |r| {
                        match r {
                            Ok(_) => ctx.toast("Language changed. Log out and back in to see it."),
                            Err(e) => ctx.toast(&format!("Could not change the language: {e}")),
                        }
                        refresh();
                    });
                });
            });
        });
    }
    lang.add(&lang_row);
    if ctx.shell.available() {
        let current = ctx.shell.string(&["shell", "lang"], "");
        let row = combo("Desktop shell language", "Bar, dock and lock screen", SHELL_LANGS, &current);
        let shell = ctx.shell.clone();
        on_selected(&row, move |i| shell.set(&["shell", "lang"], SHELL_LANGS[i].0));
        lang.add(&row);
    }
    let (kb, open) = button_row("Keyboard layouts", "Typing languages are set on the Keyboard page", "Open");
    open.set_action_name(Some("win.show-page"));
    open.set_action_target_value(Some(&"keyboard".to_variant()));
    lang.add(&kb);

    vec![time, lang]
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let dynamic = Dynamic::new();
    let refresh: super::Slot = Rc::default();
    let f: Rc<dyn Fn()> = {
        let (ctx, dynamic, refresh) = (ctx.clone(), dynamic.clone(), refresh.clone());
        Rc::new(move || {
            if !dynamic.begin() {
                return;
            }
            let (ctx, dynamic, refresh) = (ctx.clone(), dynamic.clone(), refresh.clone());
            cmd::bg(gather, move |state| {
                let r = refresh.borrow().clone().unwrap_or_else(|| Rc::new(|| {}));
                dynamic.replace(build_groups(&ctx, &r, state));
                if dynamic.finish() {
                    r();
                }
            });
        })
    };
    *refresh.borrow_mut() = Some(f.clone());
    dynamic.auto_refresh(60, f);
    dynamic.page.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timedatectl_and_localectl_parse() {
        let kv = parse_kv("Timezone=Africa/Cairo\nLocalRTC=no\nNTP=yes\nNTPSynchronized=yes\n");
        assert_eq!(kv["Timezone"], "Africa/Cairo");
        assert_eq!(parse_locale("   System Locale: LANG=en_US.UTF-8\n       VC Keymap: us\n"), "en_US.UTF-8");
        assert_eq!(locale_label("ar_EG.UTF-8"), "Arabic (EG) — ar_EG.UTF-8");
    }

    #[test]
    fn clock_formats_convert_both_ways() {
        assert_eq!(to_12h("{:%H:%M}"), "{:%I:%M %p}");
        assert_eq!(to_12h("{:%a %d  %H:%M:%S}"), "{:%a %d  %I:%M:%S %p}");
        assert_eq!(to_12h("%H:%M"), "%I:%M %p");
        assert_eq!(to_24h("{:%I:%M %p}"), "{:%H:%M}");
        assert_eq!(to_24h(&to_12h("{:%A, %H:%M}")), "{:%A, %H:%M}");
        assert!(is_12h("{:%I:%M %p}") && !is_12h("{:%H:%M}"));
    }
}
