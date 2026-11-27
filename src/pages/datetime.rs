use super::{button_row, combo, group, on_selected, pick_from_list, status_row, Ctx, Dynamic};
use crate::cmd;
use adw::prelude::*;
use std::collections::BTreeMap;
use std::rc::Rc;

const CLOCK_24: &str = "{:%H:%M}";
const CLOCK_12: &str = "{:%I:%M %p}";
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
        let fmt = ctx.shell.string(&["shell", "time_format"], CLOCK_24);
        let current = if fmt.contains("%I") || fmt.contains("%p") { "12" } else { "24" };
        let clock = combo("Clock format", "", &[("24", "24-hour (14:30)"), ("12", "12-hour (2:30 PM)")], current);
        let shell = ctx.shell.clone();
        on_selected(&clock, move |i| shell.set(&["shell", "time_format"], if i == 0 { CLOCK_24 } else { CLOCK_12 }));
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
}
