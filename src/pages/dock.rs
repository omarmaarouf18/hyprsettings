use super::{group, page_with, shell_combo, shell_int, shell_missing, shell_percent, shell_switch, Ctx};
use adw::prelude::*;

const POSITIONS: &[(&str, &str)] = &[("bottom", "Bottom"), ("left", "Left"), ("right", "Right"), ("top", "Top")];
const LAUNCHER: &[(&str, &str)] = &[("end", "At the end"), ("start", "At the start"), ("none", "Hidden")];

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    if let Some(page) = shell_missing(ctx) {
        return page;
    }
    let general = group("Dock", None);
    general.add(&shell_switch(ctx, "Show Dock", "", &["dock", "enabled"], true));
    general.add(&shell_combo(ctx, "Position", "", &["dock", "position"], POSITIONS, "bottom"));
    general.add(&shell_switch(ctx, "Active Screen Only", "", &["dock", "active_monitor_only"], false));
    general.add(&shell_switch(ctx, "Double-Click to Open", "Open apps still switch with one click", &["dock", "double_click_to_open"], false));
    general.add(&shell_combo(ctx, "App Grid Button", "", &["dock", "launcher_position"], LAUNCHER, "end"));

    let hide = group("Auto-hide", None);
    hide.add(&shell_switch(ctx, "Auto-Hide", "", &["dock", "auto_hide"], true));
    hide.add(&shell_switch(ctx, "Only When Windows Overlap", "", &["dock", "smart_auto_hide"], false));
    hide.add(&shell_switch(ctx, "Reserve Space", "Keep space for the dock", &["dock", "reserve_space"], false));

    let icons = group("Icons", None);
    icons.add(&shell_int(ctx, "Icon Size", "", &["dock", "icon_size"], 24, 96, 2, 44));
    icons.add(&shell_switch(ctx, "Shrink to Fit", "", &["dock", "shrink_to_fit"], true));
    icons.add(&shell_switch(ctx, "Magnify on Hover", "", &["dock", "magnification"], false));
    icons.add(&shell_switch(ctx, "Show Running Apps", "", &["dock", "show_running"], true));
    icons.add(&shell_switch(ctx, "Running Indicators", "", &["dock", "show_dots"], true));

    let look = group("Look", None);
    look.add(&shell_percent(ctx, "Background Opacity", "", &["dock", "background_opacity"], 0.8));
    look.add(&shell_switch(ctx, "Blur", "", &["dock", "compositor_blur"], true));
    look.add(&shell_int(ctx, "Edge Margin", "", &["dock", "margin_edge"], 0, 60, 1, 8));

    page_with(&[&general, &hide, &icons, &look])
}
