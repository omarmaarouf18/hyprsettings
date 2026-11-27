use super::{group, page_with, shell_missing, shell_switch, Ctx};
use adw::prelude::*;

/// The usual three; anything else found in the config is listed after them.
const STANDARD: &[(&str, &str, i64)] = &[("lock", "lock", 300), ("screen-off", "screen_off", 360), ("suspend", "lock_and_suspend", 1800)];

fn title_for(action: &str, name: &str) -> String {
    match action {
        "lock" => "Lock the screen".into(),
        "screen_off" => "Turn off the screen".into(),
        "suspend" | "lock_and_suspend" => "Suspend".into(),
        _ => format!("Run “{name}”"),
    }
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    if let Some(page) = shell_missing(ctx) {
        return page;
    }

    let idle = group("When I'm away", Some("Counted from the last time you used the mouse or keyboard. Videos and calls keep the screen awake."));
    let mut names: Vec<String> = STANDARD.iter().map(|(n, _, _)| n.to_string()).collect();
    for n in ctx.shell.keys(&["idle", "behavior"]) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    for name in names {
        let std_def = STANDARD.iter().find(|(n, _, _)| *n == name);
        let base = ["idle", "behavior", name.as_str()];
        let action = ctx.shell.string(&[base[0], base[1], base[2], "action"], std_def.map(|d| d.1).unwrap_or("command"));
        let timeout = ctx.shell.int(&[base[0], base[1], base[2], "timeout"], std_def.map(|d| d.2).unwrap_or(600));
        let exists = ctx.shell.keys(&["idle", "behavior"]).contains(&name);
        let enabled = exists && ctx.shell.bool(&[base[0], base[1], base[2], "enabled"], true) && timeout > 0;

        let row = adw::SpinRow::with_range(1.0, 240.0, 1.0);
        row.set_title(&title_for(&action, &name));
        row.set_subtitle("after this many minutes");
        row.set_value(((timeout.max(60)) as f64 / 60.0).round());
        let on = gtk::Switch::new();
        on.set_valign(gtk::Align::Center);
        on.set_active(enabled);
        row.add_prefix(&on);
        row.set_sensitive(true);

        let write = {
            let shell = ctx.shell.clone();
            let name = name.clone();
            let action = action.clone();
            let (on, row) = (on.clone(), row.clone());
            move || {
                let b = |k: &'static str| ["idle", "behavior", name.as_str(), k];
                shell.set(&b("enabled"), on.is_active());
                shell.set(&b("timeout"), (row.value().round() as i64) * 60);
                if !exists {
                    // A new behavior needs its action too.
                    shell.set(&b("action"), action.as_str());
                }
            }
        };
        let write = std::rc::Rc::new(write);
        {
            let write = write.clone();
            on.connect_active_notify(move |_| write());
        }
        {
            let write = write.clone();
            row.connect_notify_local(Some("value"), move |_, _| write());
        }
        idle.add(&row);
    }
    idle.add(&fade_switch(ctx));

    let lock = group("Lock screen", None);
    lock.add(&shell_switch(ctx, "Lock before suspending", "", &["lockscreen", "lock_before_suspend"], true));
    lock.add(&shell_switch(ctx, "Blurred desktop behind the lock screen", "Off shows the wallpaper", &["lockscreen", "blurred_desktop"], false));
    lock.add(&shell_switch(ctx, "Pause notifications while locked", "", &["lockscreen", "dnd"], false));
    lock.add(&shell_switch(ctx, "Unlock with fingerprint", "When a reader is set up", &["lockscreen", "fingerprint"], false));

    let lock_now = super::text_button("Lock Now");
    lock.set_header_suffix(Some(&lock_now));
    {
        let ctx = ctx.clone();
        lock_now.connect_clicked(move |_| {
            crate::noctalia::msg_async(&["session", "lock"], {
                let ctx = ctx.clone();
                move |r| {
                    if let Err(e) = r {
                        ctx.toast(&format!("Could not lock: {e}"));
                    }
                }
            });
        });
    }

    page_with(&[&idle, &lock])
}

/// The fade is stored as seconds (0 = off); show it as a simple on/off switch.
fn fade_switch(ctx: &Ctx) -> adw::SwitchRow {
    let row = adw::SwitchRow::new();
    row.set_title("Dim the screen first");
    row.set_subtitle("A short fade warns you before it happens");
    row.set_active(ctx.shell.float(&["idle", "pre_action_fade_seconds"], 2.0) > 0.0);
    let shell = ctx.shell.clone();
    row.connect_active_notify(move |r| shell.set(&["idle", "pre_action_fade_seconds"], if r.is_active() { 2.0 } else { 0.0 }));
    row
}
