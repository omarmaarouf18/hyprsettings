//! Privacy: recent files, trash and temporary files, like GNOME's File History & Trash.
//! The cleanup itself runs at login (hd-login-check reads these same settings).

use super::{button_row, combo, group, on_selected, page_with, Ctx};
use crate::cmd;
use adw::prelude::*;

const PRIVACY: &str = "org.gnome.desktop.privacy";
const AGES: &[(&str, &str)] = &[("1", "1 day"), ("7", "7 days"), ("14", "14 days"), ("30", "30 days")];

fn gget(key: &str) -> String {
    cmd::run_str("gsettings", &["get", PRIVACY, key]).map(|s| s.trim().trim_matches('\'').to_string()).unwrap_or_default()
}

fn gset(ctx: &Ctx, key: &str, value: &str) {
    let ctx = ctx.clone();
    cmd::spawn("gsettings", &["set", PRIVACY, key, value], move |r| {
        if let Err(e) = r {
            ctx.toast(&format!("Could not change it: {e}"));
        }
    });
}

fn switch(ctx: &Ctx, title: &str, subtitle: &str, key: &str) -> adw::SwitchRow {
    let row = adw::SwitchRow::new();
    row.set_title(title);
    if !subtitle.is_empty() {
        row.set_subtitle(subtitle);
    }
    row.set_active(gget(key) == "true");
    let (ctx, key) = (ctx.clone(), key.to_string());
    row.connect_active_notify(move |r| gset(&ctx, &key, if r.is_active() { "true" } else { "false" }));
    row
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let history = group("File history", None);
    history.add(&switch(ctx, "Remember recently used files", "Apps show them under Recent", "remember-recent-files"));
    let (row, clear) = button_row("Clear history", "Forget every recently used file now", "Clear");
    clear.add_css_class("destructive-action");
    {
        let ctx = ctx.clone();
        clear.connect_clicked(move |_| {
            let path = crate::store::home().join(".local/share/recently-used.xbel");
            match std::fs::write(&path, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xbel version=\"1.0\"/>\n") {
                Ok(()) => ctx.toast("History cleared"),
                Err(e) => ctx.toast(&format!("Could not clear it: {e}")),
            }
        });
    }
    history.add(&row);

    let cleanup = group("Trash & temporary files", Some("Cleaned when you log in."));
    cleanup.add(&switch(ctx, "Empty the trash automatically", "", "remove-old-trash-files"));
    cleanup.add(&switch(ctx, "Delete temporary files automatically", "", "remove-old-temp-files"));
    let age = combo("After", "", AGES, &gget("old-files-age").trim_start_matches("uint32 ").to_string());
    {
        let ctx = ctx.clone();
        on_selected(&age, move |i| gset(&ctx, "old-files-age", AGES[i].0));
    }
    cleanup.add(&age);
    let (row, empty) = button_row("Trash", "Delete everything in the trash now", "Empty");
    empty.add_css_class("destructive-action");
    {
        let ctx = ctx.clone();
        empty.connect_clicked(move |_| {
            let ctx = ctx.clone();
            cmd::spawn("gio", &["trash", "--empty"], move |r| match r {
                Ok(_) => ctx.toast("Trash emptied"),
                Err(e) => ctx.toast(&format!("Could not empty it: {e}")),
            });
        });
    }
    cleanup.add(&row);

    let lock = group("Screen lock", None);
    let (row, open) = button_row("Lock screen and idle", "When the screen locks, blanks and the laptop sleeps", "Open");
    open.set_action_name(Some("win.show-page"));
    open.set_action_target_value(Some(&"lock".to_variant()));
    lock.add(&row);

    page_with(&[&history, &cleanup, &lock])
}
