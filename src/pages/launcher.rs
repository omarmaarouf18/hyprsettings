use super::{ask_text, group, icon_button, page_with, shell_int, shell_missing, shell_switch, status_row, text_button, Ctx};
use std::cell::RefCell;
use std::rc::Rc;
use adw::prelude::*;

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    if let Some(page) = shell_missing(ctx) {
        return page;
    }
    let l = |key: &'static str| ["shell", "launcher", key];

    let layout = group("App launcher", Some("Opens with Super + Space or the grid button on the dock."));
    layout.add(&shell_switch(ctx, "Show apps as a grid", "Off shows a list", &l("app_grid"), true));
    layout.add(&shell_switch(ctx, "Category tabs", "", &l("categories"), false));
    layout.add(&shell_switch(ctx, "Hide apps that are pinned to the dock", "Avoids showing the same app twice", &l("hide_dock_pinned"), false));
    layout.add(&shell_switch(ctx, "Hide system tools", "Printer setup, network editors, mixers and terminal-only programs stay out of the grid; search still finds them. Right-click any app for Hide or Show.", &l("hide_system_tools"), true));
    layout.add(&shell_switch(ctx, "Arrange apps by hand", "Drag apps and folders anywhere in the grid. Your order stays; use doesn't reshuffle it.", &l("arrange_freely"), false));
    layout.add(&shell_switch(ctx, "Open apps with a double click", "One click only selects, so a stray click doesn't launch anything. Enter still opens.", &l("double_click_to_open"), false));
    layout.add(&shell_switch(ctx, "Full screen, like GNOME", "Covers the screen over the blurred desktop; click outside the apps to close", &l("overview"), false));
    layout.add(&shell_switch(ctx, "Big icons", "A roomier grid like GNOME's app overview", &l("large_icons"), false));
    layout.add(&shell_int(ctx, "Width", "", &l("width"), 560, 1100, 10, 760));

    let order = group("Results", None);
    order.add(&shell_switch(ctx, "Most used apps first", "", &l("sort_by_usage"), true));
    order.add(&shell_switch(ctx, "Remember what I open", "Needed for sorting by use", &l("track_usage"), true));
    order.add(&shell_switch(ctx, "Show app actions", "Like New Window or New Private Window", &l("show_app_actions"), true));

    let buttons = group("Buttons", None);
    buttons.add(&shell_switch(ctx, "Power button", "", &l("show_session_button"), false));
    buttons.add(&shell_switch(ctx, "Settings button", "", &l("show_settings_button"), false));

    page_with(&[&layout, &folders_group(ctx), &order, &buttons])
}

/// "Games: steam.desktop, heroic.desktop" → ("Games", ["steam.desktop", "heroic.desktop"]).
pub fn parse_folder(line: &str) -> (String, Vec<String>) {
    let (name, apps) = line.split_once(':').unwrap_or((line, ""));
    let apps = apps.split(',').map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
    (name.trim().to_string(), apps)
}

pub fn format_folder(name: &str, apps: &[String]) -> String {
    if apps.is_empty() {
        format!("{name}:")
    } else {
        format!("{name}: {}", apps.join(", "))
    }
}

/// (name, desktop ids) per folder, shared by the rows.
type Folders = Rc<RefCell<Vec<(String, Vec<String>)>>>;

fn folders_group(ctx: &Ctx) -> adw::PreferencesGroup {
    let g = group("Folders", Some("Group apps in the launcher grid. Right-click an app in the launcher to move it into a folder."));
    let add = text_button("New Folder…");
    g.set_header_suffix(Some(&add));
    let path = ["shell", "launcher", "folders"];
    let folders: Folders =
        Rc::new(RefCell::new(ctx.shell.strings(&path).iter().map(|l| parse_folder(l)).filter(|(n, _)| !n.is_empty()).collect()));
    let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::default();
    let render: super::Slot = Rc::default();

    let save = {
        let (shell, folders) = (ctx.shell.clone(), folders.clone());
        move || {
            let mut arr = toml_edit::Array::new();
            for (name, apps) in folders.borrow().iter() {
                arr.push(format_folder(name, apps));
            }
            shell.set(&path, arr);
        }
    };
    let save = Rc::new(save);

    let f: Rc<dyn Fn()> = {
        let (g, rows, folders, render, save) = (g.clone(), rows.clone(), folders.clone(), render.clone(), save.clone());
        Rc::new(move || {
            for w in rows.borrow_mut().drain(..) {
                g.remove(&w);
            }
            let list = folders.borrow().clone();
            if list.is_empty() {
                let r = status_row("No folders yet", "Make one here, or right-click an app in the launcher → New Folder");
                g.add(&r);
                rows.borrow_mut().push(r.upcast());
            }
            for (i, (name, apps)) in list.iter().enumerate() {
                let row = status_row(name, &match apps.len() {
                    0 => "Empty".to_string(),
                    1 => "1 app".to_string(),
                    n => format!("{n} apps"),
                });
                row.add_prefix(&gtk::Image::from_icon_name("folder-symbolic"));
                let rename = icon_button("document-edit-symbolic", "Rename");
                let remove = icon_button("user-trash-symbolic", "Delete folder (the apps stay installed)");
                row.add_suffix(&rename);
                row.add_suffix(&remove);
                {
                    let (folders, render, save, current) = (folders.clone(), render.clone(), save.clone(), name.clone());
                    rename.connect_clicked(move |b| {
                        let (folders, render, save) = (folders.clone(), render.clone(), save.clone());
                        ask_text(b, "Rename folder", "", &current, "Rename", move |new| {
                            let new = new.replace(':', " ");
                            if let Some(f) = folders.borrow_mut().get_mut(i) {
                                f.0 = new;
                            }
                            save();
                            if let Some(r) = render.borrow().clone() {
                                r();
                            }
                        });
                    });
                }
                {
                    let (folders, render, save) = (folders.clone(), render.clone(), save.clone());
                    remove.connect_clicked(move |_| {
                        if i < folders.borrow().len() {
                            folders.borrow_mut().remove(i);
                        }
                        save();
                        if let Some(r) = render.borrow().clone() {
                            r();
                        }
                    });
                }
                g.add(&row);
                rows.borrow_mut().push(row.upcast());
            }
        })
    };
    *render.borrow_mut() = Some(f.clone());
    f();

    {
        let (folders, save, f) = (folders.clone(), save.clone(), f.clone());
        add.connect_clicked(move |b| {
            let (folders, save, f) = (folders.clone(), save.clone(), f.clone());
            ask_text(b, "New folder", "Then right-click apps in the launcher → Move to this folder", "", "Create", move |name| {
                let name = name.replace(':', " ");
                if folders.borrow().iter().any(|(n, _)| *n == name) {
                    return;
                }
                folders.borrow_mut().push((name, Vec::new()));
                save();
                f();
            });
        });
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_round_trip() {
        let (n, apps) = parse_folder("Games: steam.desktop, heroic.desktop");
        assert_eq!(n, "Games");
        assert_eq!(apps, vec!["steam.desktop", "heroic.desktop"]);
        assert_eq!(format_folder(&n, &apps), "Games: steam.desktop, heroic.desktop");
        assert_eq!(parse_folder("Empty:"), ("Empty".into(), vec![]));
    }
}
