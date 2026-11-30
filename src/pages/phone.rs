//! Phone: your Android phone on the desktop (notifications, files, clipboard, media) through
//! Valent, a GNOME-style app that speaks the KDE Connect protocol. On the phone: KDE Connect.

use super::{button_row, group, page_with, status_row, Ctx};
use crate::cmd;
use adw::prelude::*;

const APP: &str = "ca.andyholmes.Valent";

fn installed() -> bool {
    cmd::exists("valent") || cmd::run_str("flatpak", &["info", APP]).is_ok()
}

fn autostart_path() -> std::path::PathBuf {
    crate::store::home().join(".config/autostart/valent.desktop")
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let g = group("Phone", Some("Requires KDE Connect on the phone, on the same network."));
    if !installed() {
        let (row, install) = button_row("Phone Link Not Installed", "", "Install");
        install.add_css_class("suggested-action");
        let ctx2 = ctx.clone();
        install.connect_clicked(move |_| {
            let script = format!("flatpak install -y flathub {APP} && mkdir -p ~/.config/autostart && printf '[Desktop Entry]\\nType=Application\\nName=Valent\\nExec=flatpak run {APP} --gapplication-service\\n' > ~/.config/autostart/valent.desktop && (setsid flatpak run {APP} >/dev/null 2>&1 &)");
            if let Err(e) = cmd::run_in_terminal("Phone link", &script) {
                ctx2.toast(&format!("Could not open a terminal: {e}"));
            }
        });
        g.add(&row);
        return page_with(&[&g]);
    }
    let (row, open) = button_row("Phones", "", "Open");
    {
        let ctx = ctx.clone();
        open.connect_clicked(move |_| {
            let r = if cmd::exists("valent") { cmd::launch("valent", &[]) } else { cmd::launch("flatpak", &["run", APP]) };
            if let Err(e) = r {
                ctx.toast(&e);
            }
        });
    }
    g.add(&row);
    let start = adw::SwitchRow::new();
    start.set_title("Run in Background");
    start.set_active(autostart_path().exists());
    {
        let ctx = ctx.clone();
        start.connect_active_notify(move |r| {
            let path = autostart_path();
            let res = if r.is_active() {
                std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| {
                    std::fs::write(&path, format!("[Desktop Entry]\nType=Application\nName=Valent\nExec=flatpak run {APP} --gapplication-service\n"))
                })
            } else {
                std::fs::remove_file(&path)
            };
            if let Err(e) = res {
                ctx.toast(&format!("Could not change it: {e}"));
            }
        });
    }
    g.add(&start);
    g.add(&status_row("Firewall", "TCP/UDP 1714–1764"));
    page_with(&[&g])
}
