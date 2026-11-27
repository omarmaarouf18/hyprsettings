use super::{group, page_with, shell_combo, shell_int, shell_missing, shell_percent, shell_switch, Ctx};
use adw::prelude::*;

const POSITIONS: &[(&str, &str)] = &[("top", "Top"), ("bottom", "Bottom"), ("left", "Left"), ("right", "Right")];

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    if let Some(page) = shell_missing(ctx) {
        return page;
    }
    let bar = ctx.shell.bar_name();
    let p = |key: &'static str| ["bar", bar.as_str(), key];

    let general = group("Bar", Some("Changes apply right away."));
    general.add(&shell_switch(ctx, "Show the bar", "", &p("enabled"), true));
    general.add(&shell_combo(ctx, "Position", "", &p("position"), POSITIONS, "top"));
    general.add(&shell_int(ctx, "Height", "Thickness of the bar in pixels", &p("thickness"), 24, 64, 1, 38));
    general.add(&shell_switch(ctx, "Widgets in capsules", "Each widget gets its own rounded background", &p("capsule"), false));

    let look = group("Look", None);
    look.add(&shell_percent(ctx, "Background opacity", "", &p("background_opacity"), 1.0));
    look.add(&shell_switch(ctx, "Blur behind the bar", "", &p("compositor_blur"), true));
    look.add(&shell_int(ctx, "Corner rounding", "", &p("radius"), 0, 40, 1, 14));
    look.add(&shell_int(ctx, "Distance from the screen edge", "0 attaches the bar to the edge", &p("margin_edge"), 0, 40, 1, 8));
    look.add(&shell_switch(ctx, "Shadow", "", &p("shadow"), true));

    let hide = group("Auto-hide", None);
    let auto = shell_switch(ctx, "Hide automatically", "Slides away and returns when the pointer reaches the edge", &p("auto_hide"), false);
    let smart = shell_switch(ctx, "Hide only when windows are open", "Shows the bar on empty workspaces", &p("smart_auto_hide"), false);
    let reserve = shell_switch(ctx, "Windows avoid the bar", "Keep space for the bar so windows never sit under it", &p("reserve_space"), true);
    hide.add(&auto);
    hide.add(&smart);
    hide.add(&reserve);

    page_with(&[&general, &look, &hide])
}
