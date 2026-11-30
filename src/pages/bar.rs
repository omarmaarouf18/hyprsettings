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
    general.add(&shell_switch(ctx, "Show Bar", "", &p("enabled"), true));
    general.add(&shell_combo(ctx, "Position", "", &p("position"), POSITIONS, "top"));
    general.add(&shell_int(ctx, "Height", "", &p("thickness"), 24, 64, 1, 38));
    general.add(&shell_switch(ctx, "Capsules", "", &p("capsule"), false));

    let look = group("Look", None);
    look.add(&shell_percent(ctx, "Background Opacity", "", &p("background_opacity"), 1.0));
    look.add(&shell_switch(ctx, "Blur", "", &p("compositor_blur"), true));
    look.add(&shell_int(ctx, "Corner Radius", "", &p("radius"), 0, 40, 1, 14));
    look.add(&shell_int(ctx, "Edge Margin", "0 attaches the bar to the edge", &p("margin_edge"), 0, 40, 1, 8));
    look.add(&shell_switch(ctx, "Shadow", "", &p("shadow"), true));

    let hide = group("Auto-hide", None);
    let auto = shell_switch(ctx, "Auto-Hide", "", &p("auto_hide"), false);
    let smart = shell_switch(ctx, "Only When Windows Are Open", "", &p("smart_auto_hide"), false);
    let reserve = shell_switch(ctx, "Reserve Space", "", &p("reserve_space"), true);
    hide.add(&auto);
    hide.add(&smart);
    hide.add(&reserve);

    page_with(&[&general, &look, &hide])
}
