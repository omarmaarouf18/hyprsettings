use super::{on_value, spin_row, Ctx};
use crate::lua;
use adw::prelude::*;

fn summary(ctx: &Ctx) -> String {
    let settings = ctx.settings.borrow();
    if !settings.workspaces.per_monitor_enabled {
        return "Workspaces follow Hyprland's default and can open on any screen.".into();
    }
    lua::workspace_ranges(&settings)
        .iter()
        .map(|(name, first, last)| {
            if first == last {
                format!("{name}: {first} (fixed)")
            } else {
                format!("{name}: {first}–{last}")
            }
        })
        .collect::<Vec<_>>()
        .join("   ·   ")
}

/// Scrolling on the bar's workspace numbers follows the same rules as the keys.
fn set_bar_scroll(ctx: &Ctx, dynamic: bool) {
    if !ctx.shell.available() {
        return;
    }
    let (up, down) = if dynamic {
        ("exec hyprctl eval 'hs_workspace_step(-1, false)'", "exec hyprctl eval 'hs_workspace_step(1, false)'")
    } else {
        (
            "exec hyprctl dispatch \"hl.dsp.focus({ workspace = 'r-1' })\"",
            "exec hyprctl dispatch \"hl.dsp.focus({ workspace = 'r+1' })\"",
        )
    };
    ctx.shell.set(&["widget", "workspaces", "actions", "scroll_up"], up);
    ctx.shell.set(&["widget", "workspaces", "actions", "scroll_down"], down);
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let w = ctx.settings.borrow().workspaces.clone();
    // Keep the bar's scroll in step with the key rules (first run, or after editing config by hand).
    if w.dynamic && ctx.shell.available() && !ctx.shell.string(&["widget", "workspaces", "actions", "scroll_down"], "").contains("hs_workspace") {
        set_bar_scroll(ctx, true);
    }

    let group = adw::PreferencesGroup::new();
    group.set_title("Workspaces per screen");
    group.set_description(Some(
        "Each screen gets its own numbers, left to right, so scrolling and Super+number move in order.",
    ));

    let enabled = adw::SwitchRow::new();
    enabled.set_title("Give each screen its own workspaces");
    enabled.set_active(w.per_monitor_enabled);

    let count = spin_row("Workspaces per screen", "", 1.0, 10.0, 1.0, 0, w.per_monitor as f64);
    count.set_sensitive(w.per_monitor_enabled);

    let layout = adw::ActionRow::new();
    layout.set_title("Layout");
    layout.set_subtitle(&summary(ctx));
    layout.add_css_class("property");

    {
        let ctx = ctx.clone();
        let (count, layout) = (count.clone(), layout.clone());
        enabled.connect_active_notify(move |row| {
            ctx.settings.borrow_mut().workspaces.per_monitor_enabled = row.is_active();
            count.set_sensitive(row.is_active());
            layout.set_subtitle(&summary(&ctx));
            ctx.applied(lua::apply_workspaces(&ctx.settings.borrow()));
        });
    }
    {
        let ctx = ctx.clone();
        let layout = layout.clone();
        on_value(&count, move |v| {
            ctx.settings.borrow_mut().workspaces.per_monitor = v as u32;
            layout.set_subtitle(&summary(&ctx));
            ctx.applied(lua::apply_workspaces(&ctx.settings.borrow()));
        });
    }

    group.add(&enabled);
    group.add(&count);
    group.add(&layout);
    page.add(&group);

    // GNOME's "workspaces on the main screen only".
    let fixed = adw::PreferencesGroup::new();
    fixed.set_title("Like GNOME");
    let monitors = ctx.settings.borrow().monitors.clone();

    let dynamic = adw::SwitchRow::new();
    dynamic.set_title("Add workspaces as you need them");
    dynamic.set_subtitle("Workspace 2 appears once 1 has windows, 3 once 2 has windows, and so on — no endless empty ones");
    dynamic.set_active(w.dynamic);
    dynamic.set_sensitive(w.per_monitor_enabled);

    let primary_only = adw::SwitchRow::new();
    primary_only.set_title("Workspaces on the main screen only");
    primary_only.set_subtitle("Other screens keep one workspace that never switches — for chat, music or a reference window");
    primary_only.set_active(w.primary_only);
    primary_only.set_sensitive(w.per_monitor_enabled && monitors.len() > 1);

    let labels: Vec<String> = monitors
        .iter()
        .map(|m| if m.description.is_empty() { m.name.clone() } else { format!("{} — {}", m.name, m.description) })
        .collect();
    let options: Vec<(&str, &str)> = monitors.iter().zip(&labels).map(|(m, l)| (m.name.as_str(), l.as_str())).collect();
    let current_main = lua::primary_screen(&ctx.settings.borrow()).unwrap_or_default();
    let main = super::combo("Main screen", "", &options, &current_main);
    main.set_sensitive(w.primary_only && monitors.len() > 1);

    let refresh_layout = {
        let (ctx, layout) = (ctx.clone(), layout.clone());
        move || {
            layout.set_subtitle(&summary(&ctx));
            // Renumbered workspaces leave old rules behind until Hyprland re-reads its config.
            ctx.reload_on_save.set(true);
            ctx.applied(lua::apply_workspaces(&ctx.settings.borrow()));
        }
    };
    let refresh_layout = std::rc::Rc::new(refresh_layout);
    {
        let (ctx, main, refresh) = (ctx.clone(), main.clone(), refresh_layout.clone());
        primary_only.connect_active_notify(move |r| {
            {
                let mut s = ctx.settings.borrow_mut();
                s.workspaces.primary_only = r.is_active();
                if s.workspaces.primary.is_empty() {
                    s.workspaces.primary = lua::primary_screen(&s).unwrap_or_default();
                }
            }
            main.set_sensitive(r.is_active());
            refresh();
        });
    }
    {
        let (ctx, refresh) = (ctx.clone(), refresh_layout.clone());
        let names: Vec<String> = monitors.iter().map(|m| m.name.clone()).collect();
        super::on_selected(&main, move |i| {
            if let Some(name) = names.get(i) {
                ctx.settings.borrow_mut().workspaces.primary = name.clone();
                refresh();
            }
        });
    }
    {
        let (ctx, refresh) = (ctx.clone(), refresh_layout.clone());
        dynamic.connect_active_notify(move |r| {
            ctx.settings.borrow_mut().workspaces.dynamic = r.is_active();
            set_bar_scroll(&ctx, r.is_active());
            refresh();
        });
    }
    fixed.add(&dynamic);
    fixed.add(&primary_only);
    fixed.add(&main);
    page.add(&fixed);

    let hint = adw::PreferencesGroup::new();
    hint.set_title("Moving between workspaces");
    for (keys, action) in [
        ("Super + Ctrl + ← / →", "Previous / next workspace"),
        ("Super + Ctrl + Shift + ← / →", "Take the window with you"),
        ("Three-finger swipe", "Switch workspaces on the touchpad"),
        ("Scroll on the bar numbers", "Step through workspaces"),
    ] {
        let row = adw::ActionRow::new();
        row.set_title(action);
        row.set_subtitle(keys);
        hint.add(&row);
    }
    page.add(&hint);
    page
}
