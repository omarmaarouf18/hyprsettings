use super::{ask_text, group, icon_button, status_row, text_button, Ctx};
use crate::shortcuts_src::{self as src, normalize, pretty, LiveBind, SrcBind};
use crate::store::CustomShortcut;
use crate::{cmd, hypr, lua};
use adw::prelude::*;
use gtk::gdk;
use std::cell::RefCell;
use std::rc::Rc;

type Taken = Rc<dyn Fn(&str) -> Option<String>>;

#[derive(Clone)]
struct Entry {
    keys: String,
    label: String,
    /// Action that can be re-bound elsewhere (only for plain shortcuts from hyprland.lua).
    action: Option<String>,
    mouse: bool,
}

fn gather() -> (Vec<LiveBind>, Vec<SrcBind>) {
    let live = cmd::run_str("hyprctl", &["binds", "-j"]).map(|j| src::parse_live(&j)).unwrap_or_default();
    let text = std::fs::read_to_string(crate::store::home().join(".config/hypr/hyprland.lua")).unwrap_or_default();
    (live, src::parse_source(&text))
}

fn entries(ctx: &Ctx, live: &[LiveBind], source: &[SrcBind]) -> Vec<Entry> {
    let s = ctx.settings.borrow();
    let custom: Vec<String> = s.shortcuts.custom.iter().map(|c| normalize(&c.keys)).collect();
    let mut out: Vec<Entry> = Vec::new();
    for b in live.iter().filter(|b| b.submap.is_empty()) {
        let keys = b.display_key();
        if custom.contains(&normalize(&keys)) || out.iter().any(|e| normalize(&e.keys) == normalize(&keys)) {
            continue;
        }
        let found = source.iter().find(|s| s.matches(&keys));
        let label = if b.has_description && !b.description.is_empty() {
            b.description.clone()
        } else {
            found.map(|f| f.label.clone()).unwrap_or_else(|| "Set in your Hyprland config".into())
        };
        // Loop-made shortcuts ("Focus workspace N"): fill in the number from the key.
        let label = match b.key.parse::<u32>() {
            Ok(n) if label.ends_with(" N") || label.contains(" N ") => label.replacen(" N", &format!(" {}", if n == 0 { 10 } else { n }), 1),
            _ => label,
        };
        let action = found.filter(|f| f.portable && matches!(f.keys, src::KeySpec::Static(_))).map(|f| f.action.clone());
        // Use the spelling from the file so unbinding matches it exactly.
        let keys = match found.map(|f| &f.keys) {
            Some(src::KeySpec::Static(k)) => k.clone(),
            _ => keys,
        };
        out.push(Entry { keys, label, action, mouse: b.mouse });
    }
    // Disabled ones are no longer live; list them too so they can be switched back on.
    for d in &s.shortcuts.disabled {
        if !out.iter().any(|e| normalize(&e.keys) == normalize(d)) {
            let found = source.iter().find(|s| s.matches(d));
            out.push(Entry {
                keys: d.clone(),
                label: found.map(|f| f.label.clone()).unwrap_or_else(|| "Set in your Hyprland config".into()),
                action: found.filter(|f| f.portable).map(|f| f.action.clone()),
                mouse: d.to_ascii_lowercase().contains("mouse"),
            });
        }
    }
    out.sort_by_key(|e| (e.mouse, e.label.to_lowercase(), e.keys.clone()));
    out
}

fn keys_label(keys: &str) -> gtk::Widget {
    // A native shortcut label when GTK understands the key, plain text otherwise.
    let (mods, key) = lua::split_keys(keys);
    let mut accel = String::new();
    for m in &mods {
        accel.push_str(match m.to_ascii_uppercase().as_str() {
            "SUPER" | "WIN" | "MOD4" => "<Super>",
            "CTRL" | "CONTROL" => "<Control>",
            "ALT" => "<Alt>",
            "SHIFT" => "<Shift>",
            _ => "",
        });
    }
    let keyval = gdk::Key::from_name(&key).or_else(|| gdk::Key::from_name(key.to_lowercase()));
    if let Some(kv) = keyval.filter(|_| !key.contains(':')) {
        accel.push_str(&kv.name().map(|n| n.to_string()).unwrap_or_default());
        if gtk::accelerator_parse(&accel).is_some() {
            let l = gtk::ShortcutLabel::new(&accel);
            l.set_valign(gtk::Align::Center);
            return l.upcast();
        }
    }
    let l = gtk::Label::new(Some(&pretty(keys)));
    l.add_css_class("dim-label");
    l.upcast()
}

/// Asks for a new key combination; `done` gets e.g. "SUPER + SHIFT + B".
fn capture_keys<F: Fn(String) + 'static>(parent: &impl IsA<gtk::Widget>, heading: &str, taken: Taken, done: F) {
    let dialog = adw::AlertDialog::new(Some(heading), Some("Press the new key combination. Esc cancels."));
    let shown = gtk::Label::new(Some("…"));
    shown.add_css_class("title-2");
    shown.set_margin_top(12);
    let warn = gtk::Label::new(None);
    warn.add_css_class("warning");
    warn.set_wrap(true);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.append(&shown);
    body.append(&warn);
    dialog.set_extra_child(Some(&body));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("set", "Set");
    dialog.set_response_appearance("set", adw::ResponseAppearance::Suggested);
    dialog.set_response_enabled("set", false);
    dialog.set_close_response("cancel");
    let result: Rc<RefCell<String>> = Rc::default();

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let (dialog_c, shown, warn, result) = (dialog.clone(), shown.clone(), warn.clone(), result.clone());
        keys.connect_key_pressed(move |ctl, keyval, keycode, state| {
            let mut mods = Vec::new();
            if state.intersects(gdk::ModifierType::SUPER_MASK | gdk::ModifierType::META_MASK) {
                mods.push("SUPER");
            }
            if state.contains(gdk::ModifierType::CONTROL_MASK) {
                mods.push("CTRL");
            }
            if state.contains(gdk::ModifierType::ALT_MASK) {
                mods.push("ALT");
            }
            if state.contains(gdk::ModifierType::SHIFT_MASK) {
                mods.push("SHIFT");
            }
            let name = keyval.name().map(|n| n.to_string()).unwrap_or_default();
            let is_modifier = ["Shift_L", "Shift_R", "Control_L", "Control_R", "Alt_L", "Alt_R", "Super_L", "Super_R", "Meta_L", "Meta_R", "ISO_Level3_Shift"]
                .contains(&name.as_str());
            if is_modifier {
                shown.set_text(&(pretty(&mods.join(" + ")) + " + …"));
                return gtk::glib::Propagation::Stop;
            }
            if name == "Escape" && mods.is_empty() {
                dialog_c.close();
                return gtk::glib::Propagation::Stop;
            }
            // Use the key on the first layout, so Arabic input still gives Latin key names.
            let base = ctl
                .widget()
                .map(|w| w.display())
                .and_then(|d| d.translate_key(keycode, gdk::ModifierType::empty(), 0))
                .map(|(k, ..)| k)
                .unwrap_or(keyval);
            let mut key = base.name().map(|n| n.to_string()).unwrap_or(name);
            if key.chars().count() == 1 {
                key = key.to_uppercase();
            }
            let standalone = key.starts_with('F') && key[1..].parse::<u32>().is_ok() || key.starts_with("XF86") || key == "Print";
            if mods.is_empty() && !standalone {
                warn.set_text("Add Super, Ctrl or Alt so normal typing isn't affected.");
                return gtk::glib::Propagation::Stop;
            }
            let mut parts: Vec<String> = mods.iter().map(|m| m.to_string()).collect();
            parts.push(key);
            let combo = parts.join(" + ");
            shown.set_text(&pretty(&combo));
            warn.set_text(&taken(&combo).map(|t| format!("Replaces “{t}”")).unwrap_or_default());
            *result.borrow_mut() = combo;
            dialog_c.set_response_enabled("set", true);
            gtk::glib::Propagation::Stop
        });
    }
    dialog.add_controller(keys);
    dialog.connect_response(None, move |_, resp| {
        if resp == "set" && !result.borrow().is_empty() {
            done(result.borrow().clone());
        }
    });
    dialog.present(Some(parent));
}

fn apply(ctx: &Ctx, code: &str) {
    if let Err(e) = hypr::eval(code) {
        ctx.toast(&format!("Hyprland: {e}"));
    }
    (ctx.dirty)();
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search shortcuts"));
    search.set_hexpand(true);
    let search_group = adw::PreferencesGroup::new();
    search_group.add(&search);
    page.add(&search_group);

    let custom = group("Added here", Some("Press Save to keep changes."));
    let add = text_button("Add Shortcut…");
    custom.set_header_suffix(Some(&add));
    let mine = group("Shortcuts", Some("Switch one off to free its keys, or press the pencil to change them."));
    page.add(&custom);
    page.add(&mine);

    let rows: Rc<RefCell<Vec<(adw::PreferencesGroup, gtk::Widget, String)>>> = Rc::default();
    let rebuild: super::Slot = Rc::default();
    let data: Rc<RefCell<(Vec<LiveBind>, Vec<SrcBind>)>> = Rc::default();

    // What a combination is used for right now (for the "Replaces …" warning).
    let taken: Taken = {
        let (ctx, data) = (ctx.clone(), data.clone());
        Rc::new(move |keys: &str| {
            let n = normalize(keys);
            if let Some(c) = ctx.settings.borrow().shortcuts.custom.iter().find(|c| normalize(&c.keys) == n) {
                return Some(c.label.clone());
            }
            let d = data.borrow();
            entries(&ctx, &d.0, &d.1).into_iter().find(|e| normalize(&e.keys) == n).map(|e| e.label)
        })
    };

    let render: Rc<dyn Fn()> = {
        let (ctx, custom, mine, rows, rebuild, data, taken, search) =
            (ctx.clone(), custom.clone(), mine.clone(), rows.clone(), rebuild.clone(), data.clone(), taken.clone(), search.clone());
        Rc::new(move || {
            for (g, w, _) in rows.borrow_mut().drain(..) {
                g.remove(&w);
            }
            let again = rebuild.borrow().clone().unwrap_or_else(|| Rc::new(|| {}));
            let push = |g: &adw::PreferencesGroup, w: gtk::Widget, text: String| {
                g.add(&w);
                rows.borrow_mut().push((g.clone(), w, text.to_lowercase()));
            };

            let list = ctx.settings.borrow().shortcuts.custom.clone();
            if list.is_empty() {
                let r = status_row("No shortcuts added yet", "Add one to open an app or run a command");
                push(&custom, r.upcast(), String::new());
            }
            for (i, c) in list.iter().enumerate() {
                let row = status_row(&c.label, "");
                row.add_suffix(&keys_label(&c.keys));
                let remove = icon_button("user-trash-symbolic", "Remove");
                row.add_suffix(&remove);
                let (ctx, again, keys) = (ctx.clone(), again.clone(), c.keys.clone());
                remove.connect_clicked(move |_| {
                    {
                        let mut s = ctx.settings.borrow_mut();
                        if i < s.shortcuts.custom.len() {
                            s.shortcuts.custom.remove(i);
                        }
                    }
                    apply(&ctx, &lua::unbind_lua(&keys));
                    // Something this replaced comes back after Hyprland re-reads its config.
                    ctx.reload_on_save.set(true);
                    again();
                });
                push(&custom, row.upcast(), format!("{} {}", c.label, pretty(&c.keys)));
            }

            let d = data.borrow();
            let list = entries(&ctx, &d.0, &d.1);
            if list.is_empty() {
                push(&mine, status_row("No shortcuts found", "Is Hyprland running?").upcast(), String::new());
            }
            let disabled: Vec<String> = ctx.settings.borrow().shortcuts.disabled.iter().map(|k| normalize(k)).collect();
            for e in list {
                let row = status_row(&e.label, "");
                row.add_suffix(&keys_label(&e.keys));
                if let Some(action) = e.action.clone() {
                    let edit = icon_button("document-edit-symbolic", "Change keys");
                    row.add_suffix(&edit);
                    let (ctx, again, taken, keys, label) = (ctx.clone(), again.clone(), taken.clone(), e.keys.clone(), e.label.clone());
                    edit.connect_clicked(move |b| {
                        let (ctx, again, keys, label, action) = (ctx.clone(), again.clone(), keys.clone(), label.clone(), action.clone());
                        capture_keys(b, &format!("New keys for “{label}”"), taken.clone(), move |new_keys| {
                            {
                                let mut s = ctx.settings.borrow_mut();
                                if !s.shortcuts.disabled.iter().any(|k| normalize(k) == normalize(&keys)) {
                                    s.shortcuts.disabled.push(keys.clone());
                                }
                                s.shortcuts.custom.retain(|c| normalize(&c.keys) != normalize(&new_keys));
                                s.shortcuts.custom.push(CustomShortcut { keys: new_keys.clone(), action: action.clone(), label: label.clone() });
                            }
                            apply(&ctx, &format!("{}\n{}", lua::unbind_lua(&keys), lua::custom_bind_lua(&new_keys, &action)));
                            again();
                        });
                    });
                }
                let on = gtk::Switch::new();
                on.set_valign(gtk::Align::Center);
                on.set_active(!disabled.contains(&normalize(&e.keys)));
                row.add_suffix(&on);
                {
                    let (ctx, keys) = (ctx.clone(), e.keys.clone());
                    on.connect_active_notify(move |s| {
                        let n = normalize(&keys);
                        if s.is_active() {
                            ctx.settings.borrow_mut().shortcuts.disabled.retain(|k| normalize(k) != n);
                            ctx.reload_on_save.set(true);
                            (ctx.dirty)();
                            ctx.toast("Comes back when you press Save");
                        } else {
                            ctx.settings.borrow_mut().shortcuts.disabled.push(keys.clone());
                            apply(&ctx, &lua::unbind_lua(&keys));
                        }
                    });
                }
                push(&mine, row.upcast(), format!("{} {}", e.label, pretty(&e.keys)));
            }
            drop(d);
            search.emit_by_name::<()>("search-changed", &[]);
        })
    };
    *rebuild.borrow_mut() = Some(render.clone());

    {
        let rows = rows.clone();
        search.connect_search_changed(move |s| {
            let q = s.text().to_lowercase();
            for (_, w, text) in rows.borrow().iter() {
                w.set_visible(q.trim().is_empty() || text.is_empty() || text.contains(q.trim()));
            }
        });
    }

    {
        let (ctx, render, taken) = (ctx.clone(), render.clone(), taken.clone());
        add.connect_clicked(move |button| {
            let menu = adw::AlertDialog::new(Some("Add a shortcut"), Some("What should it do?"));
            menu.add_response("cancel", "Cancel");
            menu.add_response("command", "Run a Command");
            menu.add_response("app", "Open an App");
            menu.set_response_appearance("app", adw::ResponseAppearance::Suggested);
            menu.set_close_response("cancel");
            let (ctx, render, taken, anchor) = (ctx.clone(), render.clone(), taken.clone(), button.clone());
            menu.connect_response(None, move |_, resp| {
                let then_keys = {
                    let (ctx, render, taken, anchor) = (ctx.clone(), render.clone(), taken.clone(), anchor.clone());
                    move |label: String, command: String| {
                        let (ctx, render) = (ctx.clone(), render.clone());
                        capture_keys(&anchor, &format!("Keys for “{label}”"), taken.clone(), move |keys| {
                            let action = format!("hl.dsp.exec_cmd({})", crate::hypr::lua_str(&command));
                            {
                                let mut s = ctx.settings.borrow_mut();
                                s.shortcuts.custom.retain(|c| normalize(&c.keys) != normalize(&keys));
                                s.shortcuts.custom.push(CustomShortcut { keys: keys.clone(), action: action.clone(), label: label.clone() });
                            }
                            apply(&ctx, &lua::custom_bind_lua(&keys, &action));
                            render();
                        });
                    }
                };
                match resp {
                    "app" => {
                        let (anchor, then_keys) = (anchor.clone(), then_keys.clone());
                        cmd::bg(crate::desktop::apps, move |apps| {
                            let then_keys = then_keys.clone();
                            super::apps::pick_app(&anchor, Rc::new(apps), move |app| then_keys(format!("Open {}", app.name), app.command()));
                        });
                    }
                    "command" => {
                        let then_keys = then_keys.clone();
                        ask_text(&anchor, "Command to run", "For example: firefox --private-window", "", "Next", move |command| {
                            then_keys(format!("Run {command}"), command)
                        });
                    }
                    _ => {}
                }
            });
            menu.present(Some(button));
        });
    }

    // Load when the page is shown.
    {
        let (render, data) = (render.clone(), data.clone());
        page.connect_map(move |_| {
            let (render, data) = (render.clone(), data.clone());
            cmd::bg(gather, move |d| {
                *data.borrow_mut() = d;
                render();
            });
        });
    }
    page
}
