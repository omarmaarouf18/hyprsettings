use super::{group, page_with, shell_combo, shell_int, shell_missing, shell_switch, Ctx};
use crate::noctalia;
use adw::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

const POSITIONS: &[(&str, &str)] = &[
    ("top_right", "Top right"),
    ("top_center", "Top center"),
    ("top_left", "Top left"),
    ("bottom_right", "Bottom right"),
    ("bottom_center", "Bottom center"),
    ("bottom_left", "Bottom left"),
];
const OSD_POSITIONS: &[(&str, &str)] = &[
    ("top_center", "Top center"),
    ("bottom_center", "Bottom center"),
    ("top_right", "Top right"),
    ("top_left", "Top left"),
    ("bottom_right", "Bottom right"),
    ("bottom_left", "Bottom left"),
];

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    if let Some(page) = shell_missing(ctx) {
        return page;
    }

    let main = group("Notifications", None);
    let dnd = adw::SwitchRow::new();
    dnd.set_title("Do not disturb");
    dnd.set_subtitle("Hide pop-ups. They still go to the notification list.");
    dnd.set_sensitive(false);
    // Ignore the switch moving because we read the current state.
    let loading = Rc::new(Cell::new(true));
    {
        let (dnd, loading) = (dnd.clone(), loading.clone());
        noctalia::msg_async(&["notification-dnd-status"], move |r| {
            if let Ok(out) = r {
                dnd.set_active(out.trim() == "on");
                dnd.set_sensitive(true);
            }
            loading.set(false);
        });
    }
    {
        let ctx = ctx.clone();
        dnd.connect_active_notify(move |r| {
            if loading.get() {
                return;
            }
            let ctx = ctx.clone();
            noctalia::msg_async(&["notification-dnd-set", if r.is_active() { "on" } else { "off" }], move |res| {
                if let Err(e) = res {
                    ctx.toast(&format!("Could not change Do Not Disturb: {e}"));
                }
            });
        });
    }
    main.add(&dnd);
    main.add(&shell_combo(ctx, "Pop-up position", "", &["notification", "position"], POSITIONS, "top_right"));
    main.add(&shell_int(ctx, "Pop-ups at once", "0 shows as many as fit", &["notification", "max_visible"], 0, 10, 1, 0));
    main.add(&shell_switch(ctx, "Group by app", "", &["notification", "group_by_app"], true));
    main.add(&shell_switch(ctx, "Show the app name", "", &["notification", "show_app_name"], true));
    main.add(&shell_switch(ctx, "Show action buttons", "Like Reply or Open", &["notification", "show_actions"], true));
    main.add(&shell_switch(ctx, "Notification sound", "", &["audio", "enable_notification_sounds"], false));

    let history = group("History", None);
    history.add(&shell_switch(ctx, "Keep dismissed notifications", "", &["notification", "keep_dismissed_in_history"], true));
    history.add(&shell_int(ctx, "Keep for (hours)", "0 keeps them until you clear the list", &["notification", "history_retention_hours"], 0, 720, 12, 0));

    let osd = group("On-screen indicators", Some("The small pop-up when you change volume, brightness or keyboard layout."));
    osd.add(&shell_switch(ctx, "Show indicators", "", &["osd", "enabled"], true));
    osd.add(&shell_combo(ctx, "Position", "", &["osd", "position"], OSD_POSITIONS, "top_center"));

    page_with(&[&main, &history, &osd])
}
