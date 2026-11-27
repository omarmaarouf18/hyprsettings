use super::Ctx;
use crate::hypr;
use adw::prelude::*;
use std::process::Command;

fn noctalia() -> String {
    let local = crate::store::home().join(".local/bin/noctalia");
    if local.exists() {
        local.to_string_lossy().into_owned()
    } else {
        "noctalia".into()
    }
}

fn button_row(title: &str, subtitle: &str, label: &str) -> (adw::ActionRow, gtk::Button) {
    let row = adw::ActionRow::new();
    row.set_title(title);
    row.set_subtitle(subtitle);
    let button = gtk::Button::with_label(label);
    button.set_valign(gtk::Align::Center);
    row.add_suffix(&button);
    row.set_activatable_widget(Some(&button));
    (row, button)
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let shell = adw::PreferencesGroup::new();
    shell.set_title("Desktop shell");
    shell.set_description(Some("The bar, dock, launcher and notifications come from Noctalia."));
    let (row, button) = button_row("Noctalia settings", "Bar, dock, launcher, wallpaper and colors", "Open");
    {
        let ctx = ctx.clone();
        button.connect_clicked(move |_| {
            if let Err(e) = Command::new(noctalia()).args(["msg", "settings-open"]).spawn() {
                ctx.toast(&format!("Could not open Noctalia settings: {e}"));
            }
        });
    }
    shell.add(&row);

    let compositor = adw::PreferencesGroup::new();
    compositor.set_title("Hyprland");
    let (row, button) = button_row(
        "Reload configuration",
        "Re-reads hyprland.lua and the saved settings from this app",
        "Reload",
    );
    {
        let ctx = ctx.clone();
        button.connect_clicked(move |_| match hypr::reload() {
            Ok(()) => ctx.toast("Hyprland reloaded"),
            Err(e) => ctx.toast(&format!("Reload failed: {e}")),
        });
    }
    compositor.add(&row);

    let file = adw::ActionRow::new();
    file.set_title("Saved to");
    file.set_subtitle(&crate::lua::settings_lua_path().to_string_lossy());
    file.add_css_class("property");
    compositor.add(&file);

    page.add(&shell);
    page.add(&compositor);
    page
}
