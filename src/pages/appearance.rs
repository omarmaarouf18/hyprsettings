use super::{on_value, spin_row, Ctx};
use crate::lua;
use crate::store::Appearance;
use adw::prelude::*;

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let a = ctx.settings.borrow().appearance.clone();

    // Each control edits one field, then the whole block is re-applied live.
    let bind = |row: &adw::SpinRow, set: fn(&mut Appearance, f64)| {
        let ctx = ctx.clone();
        on_value(row, move |v| {
            set(&mut ctx.settings.borrow_mut().appearance, v);
            ctx.applied(lua::apply_appearance(&ctx.settings.borrow()));
        });
    };

    let windows = adw::PreferencesGroup::new();
    windows.set_title("Windows");
    windows.set_description(Some("Changes apply right away. Press Save to keep them."));
    let gaps_in = spin_row("Gaps between windows", "", 0.0, 50.0, 1.0, 0, a.gaps_in as f64);
    let gaps_out = spin_row("Gaps to screen edges", "", 0.0, 80.0, 1.0, 0, a.gaps_out as f64);
    let rounding = spin_row("Corner rounding", "", 0.0, 30.0, 1.0, 0, a.rounding as f64);
    let border = spin_row("Border width", "0 hides the colored border", 0.0, 10.0, 1.0, 0, a.border_size as f64);
    bind(&gaps_in, |a, v| a.gaps_in = v as i64);
    bind(&gaps_out, |a, v| a.gaps_out = v as i64);
    bind(&rounding, |a, v| a.rounding = v as i64);
    bind(&border, |a, v| a.border_size = v as i64);
    for row in [&gaps_in, &gaps_out, &rounding, &border] {
        windows.add(row);
    }

    let opacity = adw::PreferencesGroup::new();
    opacity.set_title("Transparency");
    let active = spin_row("Focused window", "", 0.3, 1.0, 0.05, 2, a.active_opacity);
    let inactive = spin_row("Other windows", "Lower makes the focused window stand out", 0.3, 1.0, 0.05, 2, a.inactive_opacity);
    bind(&active, |a, v| a.active_opacity = v);
    bind(&inactive, |a, v| a.inactive_opacity = v);
    opacity.add(&active);
    opacity.add(&inactive);

    let blur = adw::PreferencesGroup::new();
    blur.set_title("Blur");
    let blur_on = adw::SwitchRow::new();
    blur_on.set_title("Blur behind transparent windows");
    blur_on.set_active(a.blur);
    let size = spin_row("Strength", "", 1.0, 20.0, 1.0, 0, a.blur_size as f64);
    let passes = spin_row("Quality", "More passes look smoother and cost more GPU", 1.0, 6.0, 1.0, 0, a.blur_passes as f64);
    bind(&size, |a, v| a.blur_size = v as i64);
    bind(&passes, |a, v| a.blur_passes = v as i64);
    let bright = spin_row("Brightness behind glass", "1.0 keeps the wallpaper's own light; lower darkens it", 0.5, 1.3, 0.05, 2, a.blur_brightness);
    let contrast = spin_row("Contrast behind glass", "", 0.5, 1.3, 0.05, 2, a.blur_contrast);
    let vibrancy = spin_row("Color boost", "0 keeps colors as they are", 0.0, 1.0, 0.05, 2, a.blur_vibrancy);
    bind(&bright, |a, v| a.blur_brightness = v);
    bind(&contrast, |a, v| a.blur_contrast = v);
    bind(&vibrancy, |a, v| a.blur_vibrancy = v);
    let tuning = [size.clone(), passes.clone(), bright.clone(), contrast.clone(), vibrancy.clone()];
    for r in &tuning {
        r.set_sensitive(a.blur);
    }
    {
        let ctx = ctx.clone();
        blur_on.connect_active_notify(move |row| {
            let on = row.is_active();
            for r in &tuning {
                r.set_sensitive(on);
            }
            ctx.settings.borrow_mut().appearance.blur = on;
            ctx.applied(lua::apply_appearance(&ctx.settings.borrow()));
        });
    }
    blur.add(&blur_on);
    blur.add(&size);
    blur.add(&passes);
    blur.add(&bright);
    blur.add(&contrast);
    blur.add(&vibrancy);

    page.add(&windows);
    page.add(&opacity);
    page.add(&blur);
    page
}
