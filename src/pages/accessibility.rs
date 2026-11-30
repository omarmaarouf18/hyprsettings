//! Accessibility: text size, pointer size, less motion, always-visible scroll bars.
//! GTK apps read these from gsettings (org.gnome.desktop.interface); Hyprland gets the pointer
//! size and the animation switch through the generated config.

use super::{combo, group, on_selected, page_with, Ctx};
use crate::{cmd, hypr};
use adw::prelude::*;

const IFACE: &str = "org.gnome.desktop.interface";
const TEXT_SIZES: &[(&str, &str)] = &[("1.0", "Default"), ("1.1", "Larger (110%)"), ("1.25", "Large (125%)"), ("1.5", "Largest (150%)")];
const CURSOR_SIZES: &[(&str, &str)] = &[("24", "Default"), ("32", "Medium"), ("48", "Large"), ("64", "Larger"), ("96", "Largest")];

fn gget(key: &str) -> String {
    cmd::run_str("gsettings", &["get", IFACE, key]).map(|s| s.trim().trim_matches('\'').to_string()).unwrap_or_default()
}

fn gset(ctx: &Ctx, key: &str, value: &str) {
    let ctx = ctx.clone();
    cmd::spawn("gsettings", &["set", IFACE, key, value], move |r| {
        if let Err(e) = r {
            ctx.toast(&format!("Could not change it: {e}"));
        }
    });
}

/// Closest option to a stored value ("1.2" → "1.25").
fn closest<'a>(options: &'a [(&'a str, &'a str)], value: f64) -> &'a str {
    options
        .iter()
        .min_by(|a, b| {
            let da = (a.0.parse::<f64>().unwrap_or(0.0) - value).abs();
            let db = (b.0.parse::<f64>().unwrap_or(0.0) - value).abs();
            da.total_cmp(&db)
        })
        .map(|o| o.0)
        .unwrap_or(options[0].0)
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let seeing = group("Seeing", None);

    let text_now = gget("text-scaling-factor").parse::<f64>().unwrap_or(1.0);
    let text = combo("Text size", "Apps", TEXT_SIZES, closest(TEXT_SIZES, text_now));
    {
        let ctx = ctx.clone();
        on_selected(&text, move |i| gset(&ctx, "text-scaling-factor", TEXT_SIZES[i].0));
    }
    seeing.add(&text);

    let cursor_now = ctx.settings.borrow().accessibility.cursor_size as f64;
    let cursor = combo("Pointer size", "", CURSOR_SIZES, closest(CURSOR_SIZES, cursor_now));
    {
        let ctx = ctx.clone();
        on_selected(&cursor, move |i| {
            let size = CURSOR_SIZES[i].0;
            ctx.settings.borrow_mut().accessibility.cursor_size = size.parse().unwrap_or(24);
            gset(&ctx, "cursor-size", size);
            // Live for Hyprland's own pointer; apps pick it up when they start.
            let theme = gget("cursor-theme");
            let theme = if theme.is_empty() { "Adwaita".to_string() } else { theme };
            let _ = cmd::run_str("hyprctl", &["setcursor", &theme, size]);
            (ctx.dirty)();
        });
    }
    seeing.add(&cursor);

    let scrollbars = adw::SwitchRow::new();
    scrollbars.set_title("Always show scroll bars");
    scrollbars.set_active(gget("overlay-scrolling") == "false");
    {
        let ctx = ctx.clone();
        scrollbars.connect_active_notify(move |row| gset(&ctx, "overlay-scrolling", if row.is_active() { "false" } else { "true" }));
    }
    seeing.add(&scrollbars);

    let a11y = "org.gnome.desktop.a11y.interface";
    let contrast = adw::SwitchRow::new();
    contrast.set_title("High contrast");
    contrast.set_subtitle("Stronger borders and colors in apps");
    contrast.set_active(cmd::run_str("gsettings", &["get", a11y, "high-contrast"]).map(|s| s.trim() == "true").unwrap_or(false));
    {
        let ctx = ctx.clone();
        contrast.connect_active_notify(move |row| {
            let ctx = ctx.clone();
            cmd::spawn("gsettings", &["set", a11y, "high-contrast", if row.is_active() { "true" } else { "false" }], move |r| {
                if let Err(e) = r {
                    ctx.toast(&format!("Could not change it: {e}"));
                }
            });
        });
    }
    seeing.add(&contrast);

    let zoom = adw::SwitchRow::new();
    zoom.set_title("Zoom keys");
    zoom.set_subtitle("Super+Alt+8 zooms in and out around the pointer; Super+Alt+= and Super+Alt+- change how much");
    zoom.set_active(ctx.settings.borrow().accessibility.zoom_keys);
    {
        let ctx = ctx.clone();
        zoom.connect_active_notify(move |row| {
            ctx.settings.borrow_mut().accessibility.zoom_keys = row.is_active();
            for line in crate::lua::accessibility_lua(&ctx.settings.borrow().accessibility) {
                let _ = hypr::eval(&line);
            }
            (ctx.dirty)();
        });
    }
    seeing.add(&zoom);

    let reader = group("Screen reader", Some("Reads apps aloud (Orca). Super+Alt+S turns it on and off. The bar and menus aren't read yet."));
    if cmd::exists("orca") {
        let (row, toggle) = super::button_row("Orca", "", "Turn On / Off");
        toggle.connect_clicked(|_| {
            let _ = cmd::launch("sh", &["-c", "pgrep -x orca >/dev/null && pkill -x orca || orca --replace"]);
        });
        reader.add(&row);
    } else {
        let (row, install) = super::button_row("Orca isn't installed", "", "Install");
        let ctx2 = ctx.clone();
        install.connect_clicked(move |_| {
            if let Err(e) = cmd::run_in_terminal("Screen reader", "sudo dnf install -y orca") {
                ctx2.toast(&format!("Could not open a terminal: {e}"));
            }
        });
        reader.add(&row);
    }

    let motion = group("Motion", None);
    let reduce = adw::SwitchRow::new();
    reduce.set_title("Reduce motion");
    reduce.set_subtitle("No window, menu and app animations");
    reduce.set_active(ctx.settings.borrow().accessibility.reduce_motion);
    {
        let ctx = ctx.clone();
        reduce.connect_active_notify(move |row| {
            let on = row.is_active();
            ctx.settings.borrow_mut().accessibility.reduce_motion = on;
            gset(&ctx, "enable-animations", if on { "false" } else { "true" });
            if ctx.shell.available() {
                ctx.shell.set(&["shell", "animation", "enabled"], !on);
            }
            let _ = hypr::eval(&format!("hl.config({{ animations = {{ enabled = {} }} }})", !on));
            (ctx.dirty)();
        });
    }
    motion.add(&reduce);

    page_with(&[&seeing, &motion, &reader])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_nearest_size() {
        assert_eq!(closest(TEXT_SIZES, 1.2), "1.25");
        assert_eq!(closest(CURSOR_SIZES, 30.0), "32");
    }
}
