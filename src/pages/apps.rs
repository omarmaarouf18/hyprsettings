use super::{ask_text, group, icon_button, status_row, text_button, Ctx};
use crate::cmd;
use crate::desktop::{self, App};
use crate::store::StartupApp;
use adw::prelude::*;
use std::rc::Rc;

/// (label, the main type that decides the current app, every type it should open)
const KINDS: &[(&str, &str, &[&str])] = &[
    (
        "Web browser",
        "x-scheme-handler/http",
        &["x-scheme-handler/http", "x-scheme-handler/https", "text/html", "application/xhtml+xml", "x-scheme-handler/about", "x-scheme-handler/unknown"],
    ),
    ("Email", "x-scheme-handler/mailto", &["x-scheme-handler/mailto"]),
    ("Files", "inode/directory", &["inode/directory"]),
    ("Text editor", "text/plain", &["text/plain"]),
    ("Images", "image/png", &["image/png", "image/jpeg", "image/webp", "image/gif", "image/bmp", "image/svg+xml", "image/avif"]),
    ("Videos", "video/mp4", &["video/mp4", "video/x-matroska", "video/webm", "video/quicktime", "video/x-msvideo", "video/mpeg"]),
    ("Music", "audio/mpeg", &["audio/mpeg", "audio/flac", "audio/ogg", "audio/x-wav", "audio/mp4", "audio/aac"]),
    ("PDF documents", "application/pdf", &["application/pdf"]),
];

fn defaults_group(ctx: &Ctx, apps: &Rc<Vec<App>>) -> adw::PreferencesGroup {
    let g = group("Default apps", Some("Which app opens links and files."));
    for (label, main, all) in KINDS {
        let choices: Vec<&App> = apps.iter().filter(|a| !a.hidden && a.mime.iter().any(|m| m == main)).collect();
        let row = adw::ComboRow::new();
        row.set_title(label);
        if choices.is_empty() {
            row.set_subtitle("No installed app can open these");
            row.set_sensitive(false);
            g.add(&row);
            continue;
        }
        let names: Vec<&str> = choices.iter().map(|a| a.name.as_str()).collect();
        row.set_model(Some(&gtk::StringList::new(&names)));
        let current = desktop::default_for(main, apps);
        if let Some(i) = current.and_then(|id| choices.iter().position(|a| a.id == id)) {
            row.set_selected(i as u32);
        }
        let ids: Vec<String> = choices.iter().map(|a| a.id.clone()).collect();
        let ctx = ctx.clone();
        row.connect_selected_notify(move |r| {
            let Some(id) = ids.get(r.selected() as usize) else { return };
            if let Err(e) = desktop::write_defaults(all, id) {
                ctx.toast(&format!("Could not change the default app: {e}"));
            }
        });
        g.add(&row);
    }
    g
}

/// A searchable list of installed apps; `done` gets the chosen one.
pub fn pick_app<F: Fn(&App) + 'static>(parent: &impl IsA<gtk::Widget>, apps: Rc<Vec<App>>, done: F) {
    let dialog = adw::Dialog::new();
    dialog.set_title("Choose an App");
    dialog.set_content_width(420);
    dialog.set_content_height(560);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search apps"));
    search.set_margin_start(12);
    search.set_margin_end(12);
    search.set_margin_bottom(6);
    let list = gtk::ListBox::new();
    list.add_css_class("navigation-sidebar");
    let visible: Vec<&App> = apps.iter().filter(|a| !a.hidden).collect();
    for app in &visible {
        let row = adw::ActionRow::new();
        row.set_use_markup(false);
        row.set_title(&app.name);
        row.set_subtitle(&app.command());
        row.add_prefix(&icon_for(&app.icon));
        row.set_activatable(true);
        list.append(&row);
    }
    let ids: Vec<String> = visible.iter().map(|a| a.id.clone()).collect();
    {
        let search = search.clone();
        let names: Vec<String> = visible.iter().map(|a| format!("{} {}", a.name, a.exec).to_lowercase()).collect();
        list.set_filter_func(move |row| {
            let q = search.text().to_lowercase();
            q.is_empty() || names.get(row.index() as usize).is_some_and(|n| n.contains(q.trim()))
        });
    }
    {
        let list = list.clone();
        search.connect_search_changed(move |_| list.invalidate_filter());
    }
    {
        let d = dialog.clone();
        let apps = apps.clone();
        list.connect_row_activated(move |_, row| {
            if let Some(app) = ids.get(row.index() as usize).and_then(|id| apps.iter().find(|a| &a.id == id)) {
                done(app);
            }
            d.close();
        });
    }
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&list));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.append(&search);
    body.append(&scroll);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&body));
    dialog.set_child(Some(&view));
    dialog.present(Some(parent));
    search.grab_focus();
}

pub fn icon_for(name: &str) -> gtk::Image {
    let img = if name.starts_with('/') { gtk::Image::from_file(name) } else { gtk::Image::from_icon_name(name) };
    img.set_pixel_size(32);
    img
}

fn startup_group(ctx: &Ctx, apps: &Rc<Vec<App>>) -> adw::PreferencesGroup {
    let g = group("Startup apps", Some("Open automatically when you log in. Press Save to keep changes."));
    let add = text_button("Add…");
    g.set_header_suffix(Some(&add));

    let rows: Rc<std::cell::RefCell<Vec<gtk::Widget>>> = Rc::default();
    let render: super::Slot = Rc::default();
    let f: Rc<dyn Fn()> = {
        let (ctx, g, rows, render, apps) = (ctx.clone(), g.clone(), rows.clone(), render.clone(), apps.clone());
        Rc::new(move || {
            for w in rows.borrow_mut().drain(..) {
                g.remove(&w);
            }
            let list = ctx.settings.borrow().startup.clone();
            if list.is_empty() {
                let empty = status_row("Nothing starts automatically", "Use Add to pick an app");
                g.add(&empty);
                rows.borrow_mut().push(empty.upcast());
            }
            for (i, item) in list.iter().enumerate() {
                let row = adw::ActionRow::new();
                row.set_use_markup(false);
                row.set_title(&item.name);
                row.set_subtitle(&item.command);
                let icon = apps.iter().find(|a| a.command() == item.command).map(|a| a.icon.clone()).unwrap_or_else(|| "system-run-symbolic".into());
                row.add_prefix(&icon_for(&icon));
                let on = gtk::Switch::new();
                on.set_active(item.enabled);
                on.set_valign(gtk::Align::Center);
                let remove = icon_button("user-trash-symbolic", "Remove");
                row.add_suffix(&on);
                row.add_suffix(&remove);
                {
                    let ctx = ctx.clone();
                    on.connect_active_notify(move |s| {
                        if let Some(app) = ctx.settings.borrow_mut().startup.get_mut(i) {
                            app.enabled = s.is_active();
                        }
                        (ctx.dirty)();
                    });
                }
                {
                    let (ctx, render) = (ctx.clone(), render.clone());
                    remove.connect_clicked(move |_| {
                        {
                            let mut s = ctx.settings.borrow_mut();
                            if i < s.startup.len() {
                                s.startup.remove(i);
                            }
                        }
                        (ctx.dirty)();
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
        let (ctx, apps, f) = (ctx.clone(), apps.clone(), f.clone());
        add.connect_clicked(move |button| {
            let menu = adw::AlertDialog::new(Some("Add a startup app"), None);
            menu.add_response("cancel", "Cancel");
            menu.add_response("command", "Custom Command");
            menu.add_response("app", "Choose App");
            menu.set_response_appearance("app", adw::ResponseAppearance::Suggested);
            menu.set_close_response("cancel");
            let (ctx, apps, f, anchor) = (ctx.clone(), apps.clone(), f.clone(), button.clone());
            menu.connect_response(None, move |_, resp| {
                let push = {
                    let (ctx, f) = (ctx.clone(), f.clone());
                    move |name: String, command: String| {
                        ctx.settings.borrow_mut().startup.push(StartupApp { name, command, enabled: true });
                        (ctx.dirty)();
                        f();
                    }
                };
                match resp {
                    "app" => pick_app(&anchor, apps.clone(), move |app| push(app.name.clone(), app.command())),
                    "command" => ask_text(&anchor, "Custom command", "Runs once when you log in", "", "Add", move |cmd| {
                        let name = cmd.split_whitespace().next().unwrap_or("command").to_string();
                        push(name, cmd)
                    }),
                    _ => {}
                }
            });
            menu.present(Some(button));
        });
    }
    g
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let loading = group("Default apps", None);
    loading.add(&status_row("Looking for installed apps…", ""));
    page.add(&loading);
    let (ctx, page_c) = (ctx.clone(), page.clone());
    cmd::bg(desktop::apps, move |list| {
        let apps = Rc::new(list);
        page_c.remove(&loading);
        page_c.add(&defaults_group(&ctx, &apps));
        page_c.add(&startup_group(&ctx, &apps));
    });
    page
}
