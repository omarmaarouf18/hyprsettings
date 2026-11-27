use super::{group, page_with, shell_int, shell_missing, shell_switch, Ctx};
use adw::prelude::*;

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    if let Some(page) = shell_missing(ctx) {
        return page;
    }
    let l = |key: &'static str| ["shell", "launcher", key];

    let layout = group("App launcher", Some("Opens with Super + Space or the grid button on the dock."));
    layout.add(&shell_switch(ctx, "Show apps as a grid", "Off shows a list", &l("app_grid"), true));
    layout.add(&shell_switch(ctx, "Category tabs", "", &l("categories"), false));
    layout.add(&shell_switch(ctx, "Hide apps that are pinned to the dock", "Avoids showing the same app twice", &l("hide_dock_pinned"), false));
    layout.add(&shell_int(ctx, "Width", "", &l("width"), 560, 1100, 10, 760));

    let order = group("Results", None);
    order.add(&shell_switch(ctx, "Most used apps first", "", &l("sort_by_usage"), true));
    order.add(&shell_switch(ctx, "Remember what I open", "Needed for sorting by use", &l("track_usage"), true));
    order.add(&shell_switch(ctx, "Show app actions", "Like New Window or New Private Window", &l("show_app_actions"), true));

    let buttons = group("Buttons", None);
    buttons.add(&shell_switch(ctx, "Power button", "", &l("show_session_button"), false));
    buttons.add(&shell_switch(ctx, "Settings button", "", &l("show_settings_button"), false));

    page_with(&[&layout, &order, &buttons])
}
