use super::{button_row, on_value, spin_row, Ctx};
use crate::lua;
use adw::prelude::*;

const SWITCH_OPTIONS: &[(&str, &str)] = &[
    ("Alt + Shift", "grp:alt_shift_toggle"),
    ("Super + Space", "grp:win_space_toggle"),
    ("Ctrl + Shift", "grp:ctrl_shift_toggle"),
    ("Caps Lock", "grp:caps_toggle"),
];

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let k = ctx.settings.borrow().keyboard.clone();

    let group = adw::PreferencesGroup::new();
    group.set_title("Input sources");
    group.set_description(Some("Layout codes separated by commas, for example us,ara or us,ara,fr"));

    let layouts = adw::EntryRow::new();
    layouts.set_title("Layouts");
    layouts.set_text(&k.layouts);
    layouts.set_show_apply_button(true);
    {
        let ctx = ctx.clone();
        layouts.connect_apply(move |row| {
            let text: String = row.text().chars().filter(|c| !c.is_whitespace()).collect();
            if text.is_empty() {
                ctx.toast("Add at least one layout");
                return;
            }
            ctx.settings.borrow_mut().keyboard.layouts = text;
            ctx.applied(lua::apply_keyboard(&ctx.settings.borrow()));
        });
    }

    let switch = adw::ComboRow::new();
    switch.set_title("Switch layouts with");
    let labels: Vec<&str> = SWITCH_OPTIONS.iter().map(|(label, _)| *label).collect();
    switch.set_model(Some(&gtk::StringList::new(&labels)));
    let current = SWITCH_OPTIONS.iter().position(|(_, v)| *v == k.switch_option).unwrap_or(0);
    switch.set_selected(current as u32);
    {
        let ctx = ctx.clone();
        switch.connect_selected_notify(move |row| {
            let Some((_, value)) = SWITCH_OPTIONS.get(row.selected() as usize) else { return };
            ctx.settings.borrow_mut().keyboard.switch_option = (*value).to_string();
            ctx.applied(lua::apply_keyboard(&ctx.settings.borrow()));
        });
    }

    group.add(&layouts);
    group.add(&switch);
    page.add(&group);

    let typing = super::group("Typing", None);
    let delay = spin_row("Repeat delay (ms)", "How long a key is held before it repeats", 150.0, 1500.0, 50.0, 0, k.repeat_delay as f64);
    {
        let ctx = ctx.clone();
        on_value(&delay, move |v| {
            ctx.settings.borrow_mut().keyboard.repeat_delay = v as i64;
            ctx.applied(lua::apply_keyboard(&ctx.settings.borrow()));
        });
    }
    let rate = spin_row("Repeat speed", "Characters per second while a key is held", 5.0, 80.0, 1.0, 0, k.repeat_rate as f64);
    {
        let ctx = ctx.clone();
        on_value(&rate, move |v| {
            ctx.settings.borrow_mut().keyboard.repeat_rate = v as i64;
            ctx.applied(lua::apply_keyboard(&ctx.settings.borrow()));
        });
    }
    let numlock = adw::SwitchRow::new();
    numlock.set_title("Num Lock on at login");
    numlock.set_active(k.numlock);
    {
        let ctx = ctx.clone();
        numlock.connect_active_notify(move |row| {
            ctx.settings.borrow_mut().keyboard.numlock = row.is_active();
            ctx.applied(lua::apply_keyboard(&ctx.settings.borrow()));
        });
    }
    const COMPOSE: &[(&str, &str)] = &[
        ("", "Off"),
        ("compose:ralt", "Right Alt"),
        ("compose:rctrl", "Right Ctrl"),
        ("compose:menu", "Menu key"),
        ("compose:caps", "Caps Lock"),
    ];
    let compose = super::combo("Compose key", "Type special characters: Compose, then e and ' gives é", COMPOSE, &k.compose);
    {
        let ctx = ctx.clone();
        super::on_selected(&compose, move |i| {
            ctx.settings.borrow_mut().keyboard.compose = COMPOSE[i].0.to_string();
            ctx.applied(lua::apply_keyboard(&ctx.settings.borrow()));
        });
    }
    typing.add(&delay);
    typing.add(&rate);
    typing.add(&numlock);
    typing.add(&compose);
    page.add(&typing);

    let more = super::group("Shortcuts", None);
    let (row, open) = button_row("Keyboard shortcuts", "See and change what every key combination does", "Open");
    open.set_action_name(Some("win.show-page"));
    open.set_action_target_value(Some(&"shortcuts".to_variant()));
    more.add(&row);
    page.add(&more);
    page
}
