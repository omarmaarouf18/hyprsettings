//! ASUS laptops: keyboard light, lighting effects, the ASUS keys and ROG Control Center.
//! Power mode, charge limit and GPU mode live on the Power page; this page links there.

use super::{button_row, combo, group, on_selected, status_row, Ctx, Dynamic};
use crate::cmd;
use adw::prelude::*;
use std::collections::HashMap;
use std::rc::Rc;

/// True on ASUS hardware (the page and the ASUS keys only exist there).
pub fn is_asus() -> bool {
    std::fs::read_to_string("/sys/class/dmi/id/sys_vendor").map(|v| v.contains("ASUS")).unwrap_or(false)
}

fn tool() -> String {
    crate::store::home().join(".local/bin/hs-asus").to_string_lossy().to_string()
}

/// `hs-asus status` prints key=value lines.
pub fn parse_status(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// The ASUS keys: (keys, what they do, hs-asus arguments or a command).
/// Key names follow the kernel's asus-nb-wmi keymap: Armoury Crate is KEY_PROG3 (XF86Launch3),
/// AURA (Fn+F4) is KEY_PROG4 (XF86Launch4), and the fan key (Fn+F5) is KEY_FN_F5, which has no
/// keysym, so it's bound by keycode (evdev 470 + 8).
pub const KEYS: &[(&str, &str, &str)] = &[
    ("code:478", "Fan key (Fn+F5): next performance mode", "profile-next"),
    ("XF86Launch4", "Lighting key (Fn+F4): next keyboard effect", "aura-next"),
    ("XF86KbdBrightnessUp", "Keyboard light up", "kbd up"),
    ("XF86KbdBrightnessDown", "Keyboard light down", "kbd down"),
    ("XF86Launch3", "Armoury Crate key: next performance mode", "profile-next"),
    ("XF86Launch1", "ROG key (older models): next performance mode", "profile-next"),
];

/// Lua for the ASUS keys (empty when switched off).
pub fn keys_lua(enabled: bool) -> Vec<String> {
    if !enabled {
        return Vec::new();
    }
    KEYS.iter()
        .map(|(keys, label, what)| {
            let command = match what.strip_prefix('@') {
                Some(cmd) => format!("~/.local/bin/{cmd}"),
                None => format!("~/.local/bin/hs-asus {what}"),
            };
            format!("-- {label}\n{}", crate::lua::custom_bind_lua(keys, &format!("hl.dsp.exec_cmd({})", crate::hypr::lua_str(&command))))
        })
        .collect()
}

fn build_groups(ctx: &Ctx, refresh: &Rc<dyn Fn()>, s: &HashMap<String, String>) -> Vec<adw::PreferencesGroup> {
    let yes = |k: &str| s.get(k).map(String::as_str) == Some("yes");
    let mut groups = Vec::new();

    let head = group(s.get("model").map(String::as_str).unwrap_or("ASUS laptop"), None);
    if !yes("asusctl") {
        let (row, button) = button_row(
            "ASUS tools aren't installed",
            "asusctl adds keyboard lighting, fan curves and more. Installing asks for your password.",
            "Install",
        );
        button.add_css_class("suggested-action");
        let ctx2 = ctx.clone();
        button.connect_clicked(move |_| {
            if let Err(e) = cmd::run_in_terminal("ASUS tools", &format!("{} install", tool())) {
                ctx2.toast(&format!("Could not start the install: {e}"));
            }
        });
        head.add(&row);
    } else if s.get("daemon").map(String::as_str) != Some("active") {
        head.add(&status_row("The ASUS service isn't running", "Start it with: sudo systemctl enable --now asusd"));
    }
    let (power_row, power_button) =
        button_row("Performance, battery and graphics", "Power mode, charge limit and GPU mode", "Open");
    power_button.set_action_name(Some("win.show-page"));
    power_button.set_action_target_value(Some(&"power".to_variant()));
    head.add(&power_row);
    if yes("gui") {
        let (row, button) = button_row("ROG Control Center", "Fan curves, lighting colors and everything else", "Open");
        let ctx2 = ctx.clone();
        button.connect_clicked(move |_| {
            if let Err(e) = cmd::launch("rog-control-center", &[]) {
                ctx2.toast(&e);
            }
        });
        head.add(&row);
    }
    groups.push(head);

    let light = group("Keyboard light", None);
    if let Some(level) = s.get("kbd").and_then(|v| v.parse::<usize>().ok()) {
        let options = [("off", "Off"), ("low", "Low"), ("med", "Medium"), ("high", "High")];
        let current = options[level.min(3)].0;
        let row = combo("Brightness", "Fn+F2 and Fn+F3 change it too", &options, current);
        let (ctx2, refresh2) = (ctx.clone(), refresh.clone());
        on_selected(&row, move |i| {
            let (ctx2, refresh2) = (ctx2.clone(), refresh2.clone());
            cmd::spawn(&tool(), &["kbd", options[i].0], move |r| {
                if let Err(e) = r {
                    ctx2.toast(&format!("Could not change the keyboard light: {e}"));
                }
                refresh2();
            });
        });
        light.add(&row);
    } else {
        light.add(&status_row("No keyboard light found", ""));
    }
    if yes("asusctl") {
        let (row, button) = button_row("Lighting effect", "Cycle through the effects your keyboard supports", "Next");
        let ctx2 = ctx.clone();
        button.connect_clicked(move |_| {
            let ctx2 = ctx2.clone();
            cmd::spawn(&tool(), &["aura-next"], move |r| {
                if let Err(e) = r {
                    ctx2.toast(&format!("Could not change the effect: {e}"));
                }
            });
        });
        light.add(&row);
    }
    groups.push(light);

    let keys = group("ASUS keys", Some("What the special keys on this laptop do."));
    let on = adw::SwitchRow::new();
    on.set_title("Use the ASUS keys");
    on.set_subtitle("Fan, lighting and keyboard light keys, and the ROG key");
    on.set_active(ctx.settings.borrow().asus.keys);
    {
        let ctx = ctx.clone();
        on.connect_active_notify(move |row| {
            ctx.settings.borrow_mut().asus.keys = row.is_active();
            for line in keys_lua(row.is_active()) {
                let _ = crate::hypr::eval(&line);
            }
            if !row.is_active() {
                for (k, _, _) in KEYS {
                    let _ = crate::hypr::eval(&crate::lua::unbind_lua(k));
                }
            }
            (ctx.dirty)();
        });
    }
    keys.add(&on);
    for (_, label, _) in KEYS {
        let row = status_row(label, "");
        keys.add(&row);
    }
    groups.push(keys);
    groups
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
            cmd::bg(
                || parse_status(&cmd::run_str(&tool(), &["status"]).unwrap_or_default()),
                move |state| {
                    let r = refresh.borrow().clone().unwrap_or_else(|| Rc::new(|| {}));
                    dynamic.replace(build_groups(&ctx, &r, &state));
                    if dynamic.finish() {
                        r();
                    }
                },
            );
        })
    };
    *refresh.borrow_mut() = Some(f.clone());
    dynamic.auto_refresh(30, f);
    dynamic.page.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_lines_parse() {
        let s = parse_status("asus=yes\nmodel=ROG Strix G16\nkbd=2\n");
        assert_eq!(s.get("model").map(String::as_str), Some("ROG Strix G16"));
        assert_eq!(s.get("kbd").map(String::as_str), Some("2"));
    }

    #[test]
    fn keys_bind_to_the_helper() {
        let lua = keys_lua(true).join("\n");
        assert!(lua.contains("code:478"));
        assert!(lua.contains("hs-asus profile-next"));
        assert!(lua.contains("XF86Launch3"));
        assert!(keys_lua(false).is_empty());
    }
}
