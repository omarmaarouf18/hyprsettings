//! Users: your name and picture, password, fingerprint and automatic login.
//! Name and picture go through AccountsService (the same place the login screen and the shell
//! read them from); password and fingerprint enrolment run in a terminal.

use super::{button_row, group, page_with, status_row, Ctx};
use crate::cmd;
use adw::prelude::*;

fn uid() -> String {
    cmd::run_str("id", &["-u"]).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn user() -> String {
    std::env::var("USER").unwrap_or_default()
}

fn user_path() -> String {
    format!("/org/freedesktop/Accounts/User{}", uid())
}

/// Full name from the passwd entry ("Omar Maarouf,,," → "Omar Maarouf").
pub fn real_name(passwd_line: &str) -> String {
    passwd_line.split(':').nth(4).unwrap_or("").split(',').next().unwrap_or("").trim().to_string()
}

fn accounts_call(method: &str, value: &str) -> Result<String, String> {
    cmd::run(
        "busctl",
        &[
            "call".into(),
            "org.freedesktop.Accounts".into(),
            user_path(),
            "org.freedesktop.Accounts.User".into(),
            method.into(),
            "s".into(),
            value.into(),
        ],
    )
}

const AUTOLOGIN: &str = "/etc/sddm.conf.d/zz-autologin.conf";

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let me = group("Your account", None);
    let passwd = cmd::run_str("getent", &["passwd", &user()]).unwrap_or_default();
    let name = real_name(&passwd);
    let (name_row, rename) = button_row("Name", if name.is_empty() { "—" } else { &name }, "Change…");
    {
        let ctx = ctx.clone();
        let row = name_row.clone();
        rename.connect_clicked(move |b| {
            let (ctx, row) = (ctx.clone(), row.clone());
            super::ask_text(b, "Your name", "Shown on the login and lock screens", &row.subtitle().unwrap_or_default(), "Change", move |text| {
                let (ctx, row, text2) = (ctx.clone(), row.clone(), text.clone());
                cmd::bg(move || accounts_call("SetRealName", &text2), move |r| match r {
                    Ok(_) => row.set_subtitle(&text),
                    Err(e) => ctx.toast(&format!("Could not change the name: {e}")),
                });
            });
        });
    }
    me.add(&name_row);

    let (pic_row, pick) = button_row("Picture", "Login screen, lock screen and the top-right menu", "Choose…");
    {
        let ctx = ctx.clone();
        pick.connect_clicked(move |b| {
            let dialog = gtk::FileDialog::new();
            dialog.set_title("Choose a picture");
            let filter = gtk::FileFilter::new();
            filter.add_mime_type("image/*");
            let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            dialog.set_filters(Some(&filters));
            let ctx = ctx.clone();
            let window = b.root().and_downcast::<gtk::Window>();
            dialog.open(window.as_ref(), gtk::gio::Cancellable::NONE, move |res| {
                let Ok(file) = res else { return };
                let Some(path) = file.path() else { return };
                let path = path.to_string_lossy().to_string();
                let ctx = ctx.clone();
                cmd::bg(move || accounts_call("SetIconFile", &path), move |r| match r {
                    Ok(_) => ctx.toast("Picture changed"),
                    Err(e) => ctx.toast(&format!("Could not change the picture: {e}")),
                });
            });
        });
    }
    me.add(&pic_row);

    let (pw_row, change) = button_row("Password", "Also unlocks your saved passwords at login", "Change…");
    {
        let ctx = ctx.clone();
        change.connect_clicked(move |_| {
            if let Err(e) = cmd::run_in_terminal("Change password", "passwd") {
                ctx.toast(&format!("Could not open a terminal: {e}"));
            }
        });
    }
    me.add(&pw_row);

    let login = group("Logging in", None);
    if cmd::exists("fprintd-enroll") {
        let (fp_row, enroll) = button_row("Fingerprint", "Unlock and sign in with your finger (turn it on in Lock & Idle)", "Add finger…");
        {
            let ctx = ctx.clone();
            enroll.connect_clicked(move |_| {
                if let Err(e) = cmd::run_in_terminal("Fingerprint", "fprintd-enroll") {
                    ctx.toast(&format!("Could not open a terminal: {e}"));
                }
            });
        }
        login.add(&fp_row);
    } else {
        login.add(&status_row("Fingerprint", "No fingerprint reader support installed (fprintd)"));
    }
    let auto = adw::SwitchRow::new();
    auto.set_title("Automatic login");
    auto.set_subtitle("Starts your desktop without the login screen. Saved passwords then ask to be unlocked once.");
    auto.set_active(std::fs::read_to_string(AUTOLOGIN).map(|s| s.contains(&format!("User={}", user()))).unwrap_or(false));
    {
        let ctx = ctx.clone();
        auto.connect_active_notify(move |row| {
            let script = if row.is_active() {
                format!(
                    "mkdir -p /etc/sddm.conf.d && printf '[Autologin]\\nUser={}\\nSession=hyprland\\n' > {AUTOLOGIN}",
                    user()
                )
            } else {
                format!("rm -f {AUTOLOGIN}")
            };
            let ctx = ctx.clone();
            cmd::spawn("pkexec", &["sh", "-c", &script], move |r| {
                if let Err(e) = r {
                    ctx.toast(&format!("Could not change it: {e}"));
                }
            });
        });
    }
    login.add(&auto);

    page_with(&[&me, &login])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_from_passwd() {
        assert_eq!(real_name("omar:x:1000:1000:Omar Maarouf,,,:/home/omar:/bin/bash"), "Omar Maarouf");
        assert_eq!(real_name("omar:x:1000:1000::/home/omar:/bin/bash"), "");
    }
}
