use super::{group, page_with, shell_combo, shell_int, shell_missing, shell_percent, shell_switch, Ctx};
use adw::prelude::*;

const POSITIONS: &[(&str, &str)] = &[("bottom", "Bottom"), ("left", "Left"), ("right", "Right"), ("top", "Top")];
const LAUNCHER: &[(&str, &str)] = &[("end", "At the end"), ("start", "At the start"), ("none", "Hidden")];

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    if let Some(page) = shell_missing(ctx) {
        return page;
    }
    let general = group("Dock", Some("Pin apps from the app launcher: right-click an app → Pin to Dock."));
    general.add(&shell_switch(ctx, "Show the dock", "", &["dock", "enabled"], true));
    general.add(&shell_combo(ctx, "Position", "", &["dock", "position"], POSITIONS, "bottom"));
    general.add(&shell_switch(ctx, "Only on the active screen", "", &["dock", "active_monitor_only"], false));
    general.add(&shell_switch(ctx, "Open apps with a double click", "One click on a closed app does nothing, so a stray click starts nothing. Switching to an open app stays one click.", &["dock", "double_click_to_open"], false));
    general.add(&shell_combo(ctx, "App grid button", "", &["dock", "launcher_position"], LAUNCHER, "end"));

    let hide = group("Auto-hide", None);
    hide.add(&shell_switch(ctx, "Hide automatically", "Shows when the pointer reaches the edge", &["dock", "auto_hide"], true));
    hide.add(&shell_switch(ctx, "Hide only when a window overlaps it", "", &["dock", "smart_auto_hide"], false));
    hide.add(&shell_switch(ctx, "Windows avoid the dock", "Keep space for the dock", &["dock", "reserve_space"], false));

    let icons = group("Icons", None);
    icons.add(&shell_int(ctx, "Icon size", "", &["dock", "icon_size"], 24, 96, 2, 44));
    icons.add(&shell_switch(ctx, "Shrink to fit", "Make icons smaller so every app stays on one row", &["dock", "shrink_to_fit"], true));
    icons.add(&shell_switch(ctx, "Magnify on hover", "", &["dock", "magnification"], false));
    icons.add(&shell_switch(ctx, "Show open apps", "Running apps that aren't pinned also appear", &["dock", "show_running"], true));
    icons.add(&shell_switch(ctx, "Dots under open apps", "", &["dock", "show_dots"], true));

    let look = group("Look", None);
    look.add(&shell_percent(ctx, "Background opacity", "", &["dock", "background_opacity"], 0.8));
    look.add(&shell_switch(ctx, "Blur behind the dock", "", &["dock", "compositor_blur"], true));
    look.add(&shell_int(ctx, "Distance from the screen edge", "", &["dock", "margin_edge"], 0, 60, 1, 8));

    page_with(&[&general, &hide, &icons, &look])
}
