use super::{combo, group, on_selected, on_value, page_with, spin_row, Ctx};
use crate::lua;
use crate::store::Pointer;
use adw::prelude::*;

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let p = ctx.settings.borrow().pointer.clone();

    let switch = |title: &str, subtitle: &str, value: bool, set: fn(&mut Pointer, bool)| {
        let row = adw::SwitchRow::new();
        row.set_title(title);
        if !subtitle.is_empty() {
            row.set_subtitle(subtitle);
        }
        row.set_active(value);
        let ctx = ctx.clone();
        row.connect_active_notify(move |r| {
            set(&mut ctx.settings.borrow_mut().pointer, r.is_active());
            ctx.applied(lua::apply_pointer(&ctx.settings.borrow()));
        });
        row
    };
    let spin = |row: adw::SpinRow, set: fn(&mut Pointer, f64)| {
        let ctx = ctx.clone();
        on_value(&row, move |v| {
            set(&mut ctx.settings.borrow_mut().pointer, v);
            ctx.applied(lua::apply_pointer(&ctx.settings.borrow()));
        });
        row
    };

    let general = group("General", Some("Changes apply right away. Press Save to keep them."));
    let hand = combo("Primary button", "", &[("left", "Left"), ("right", "Right")], if p.left_handed { "right" } else { "left" });
    {
        let ctx = ctx.clone();
        on_selected(&hand, move |i| {
            ctx.settings.borrow_mut().pointer.left_handed = i == 1;
            ctx.applied(lua::apply_pointer(&ctx.settings.borrow()));
        });
    }
    general.add(&hand);
    let focus = combo(
        "Focus windows",
        "",
        &[("1", "When the pointer moves over them"), ("0", "When clicked")],
        &p.follow_mouse.clamp(0, 1).to_string(),
    );
    {
        let ctx = ctx.clone();
        on_selected(&focus, move |i| {
            ctx.settings.borrow_mut().pointer.follow_mouse = if i == 0 { 1 } else { 0 };
            ctx.applied(lua::apply_pointer(&ctx.settings.borrow()));
        });
    }
    general.add(&focus);

    let mouse = group("Mouse", None);
    mouse.add(&spin(spin_row("Pointer speed", "-1 is slowest, 1 is fastest", -1.0, 1.0, 0.1, 1, p.sensitivity), |p, v| p.sensitivity = v));
    let accel = combo(
        "Acceleration",
        "",
        &[("adaptive", "On — faster moves go further"), ("flat", "Off — same speed always (good for games)")],
        &p.accel_profile,
    );
    {
        let ctx = ctx.clone();
        on_selected(&accel, move |i| {
            ctx.settings.borrow_mut().pointer.accel_profile = if i == 0 { "adaptive".into() } else { "flat".into() };
            ctx.applied(lua::apply_pointer(&ctx.settings.borrow()));
        });
    }
    mouse.add(&accel);
    mouse.add(&switch("Natural scrolling", "Content moves with the wheel, like a phone", p.mouse_natural_scroll, |p, v| p.mouse_natural_scroll = v));
    mouse.add(&spin(spin_row("Scroll speed", "", 0.2, 3.0, 0.1, 1, p.mouse_scroll_factor), |p, v| p.mouse_scroll_factor = v));

    let pad = group("Touchpad", None);
    pad.add(&switch("Tap to click", "", p.tap_to_click, |p, v| p.tap_to_click = v));
    pad.add(&switch("Tap and drag", "Tap twice and hold to drag", p.tap_and_drag, |p, v| p.tap_and_drag = v));
    pad.add(&switch("Natural scrolling", "", p.touchpad_natural_scroll, |p, v| p.touchpad_natural_scroll = v));
    pad.add(&switch("Two-finger click for right click", "Off uses the bottom-right corner", p.clickfinger, |p, v| p.clickfinger = v));
    pad.add(&switch("Disable while typing", "", p.disable_while_typing, |p, v| p.disable_while_typing = v));
    pad.add(&spin(spin_row("Scroll speed", "", 0.2, 3.0, 0.1, 1, p.touchpad_scroll_factor), |p, v| p.touchpad_scroll_factor = v));

    page_with(&[&general, &mouse, &pad])
}
