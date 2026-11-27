use super::Ctx;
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
    page
}
