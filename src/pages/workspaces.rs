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

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let w = ctx.settings.borrow().workspaces.clone();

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

    // GNOME's "workspaces on the primary display only": a screen that just shows its windows.
    let fixed = adw::PreferencesGroup::new();
    fixed.set_title("Fixed screens");
    fixed.set_description(Some(
        "A fixed screen keeps one workspace. Switching workspaces on your main screen never changes it — handy for a chat, music or reference window.",
    ));
    let monitors = ctx.settings.borrow().monitors.clone();
    if monitors.len() < 2 {
        let row = adw::ActionRow::new();
        row.set_title("Connect a second screen to use this");
        fixed.add(&row);
    }
    for m in monitors.iter().filter(|_| monitors.len() > 1) {
        let row = adw::SwitchRow::new();
        row.set_title(&m.name);
        if !m.description.is_empty() {
            row.set_subtitle(&m.description);
        }
        row.set_active(w.static_screens.contains(&m.name));
        row.set_sensitive(w.per_monitor_enabled);
        let ctx = ctx.clone();
        let layout = layout.clone();
        let name = m.name.clone();
        row.connect_active_notify(move |r| {
            {
                let mut s = ctx.settings.borrow_mut();
                let list = &mut s.workspaces.static_screens;
                list.retain(|n| n != &name);
                if r.is_active() {
                    list.push(name.clone());
                }
            }
            layout.set_subtitle(&summary(&ctx));
            // Old rules for the renumbered workspaces must go, which needs a config reload on Save.
            ctx.reload_on_save.set(true);
            ctx.applied(lua::apply_workspaces(&ctx.settings.borrow()));
        });
        fixed.add(&row);
    }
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
