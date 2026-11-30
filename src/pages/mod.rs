pub mod about;
pub mod accessibility;
pub mod appearance;
pub mod asus;
pub mod apps;
pub mod bar;
pub mod bluetooth;
pub mod datetime;
pub mod displays;
pub mod dock;
pub mod keyboard;
pub mod launcher;
pub mod lock;
pub mod mouse;
pub mod network;
pub mod notifications;
pub mod phone;
pub mod privacy;
pub mod power;
pub mod printers;
pub mod shortcuts;
pub mod sound;
pub mod theme;
pub mod users;
pub mod workspaces;

use crate::noctalia::Live;

/// A callback slot filled in after the closure that needs it exists (for self-refreshing pages).
pub type Slot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
use crate::store::Settings;
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Shared state handed to every page.
#[derive(Clone)]
pub struct Ctx {
    pub settings: Rc<RefCell<Settings>>,
    pub toasts: adw::ToastOverlay,
    /// Set when something changed since the last Save; drives the Save button.
    pub dirty: Rc<dyn Fn()>,
    /// Noctalia's settings, written live to its settings.toml.
    pub shell: Rc<Live>,
    /// Shortcut removals only take effect after Hyprland re-reads its config.
    pub reload_on_save: Rc<std::cell::Cell<bool>>,
}

impl Ctx {
    pub fn toast(&self, text: &str) {
        self.toasts.add_toast(adw::Toast::new(text));
    }

    /// Reports a live-apply result; errors become a toast, success marks unsaved changes.
    pub fn applied(&self, result: Result<(), String>) {
        match result {
            Ok(()) => (self.dirty)(),
            Err(e) => self.toast(&format!("Hyprland: {e}")),
        }
    }
}

pub fn spin_row(title: &str, subtitle: &str, min: f64, max: f64, step: f64, digits: u32, value: f64) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(min, max, step);
    row.set_title(title);
    if !subtitle.is_empty() {
        row.set_subtitle(subtitle);
    }
    row.set_digits(digits);
    row.set_value(value);
    row
}

pub fn on_value<F: Fn(f64) + 'static>(row: &adw::SpinRow, f: F) {
    row.connect_notify_local(Some("value"), move |row, _| f(row.value()));
}

/// A page whose groups are rebuilt from fresh system state (network, bluetooth, printers).
pub struct Dynamic {
    pub page: adw::PreferencesPage,
    groups: RefCell<Vec<adw::PreferencesGroup>>,
    busy: std::cell::Cell<bool>,
    pending: std::cell::Cell<bool>,
}

impl Dynamic {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            page: adw::PreferencesPage::new(),
            groups: RefCell::new(Vec::new()),
            busy: std::cell::Cell::new(false),
            pending: std::cell::Cell::new(false),
        })
    }

    /// Starts a refresh, or queues one if a refresh is already running.
    pub fn begin(&self) -> bool {
        if self.busy.replace(true) {
            self.pending.set(true);
            return false;
        }
        true
    }

    /// Ends a refresh; returns true when another one was requested meanwhile.
    pub fn finish(&self) -> bool {
        self.busy.set(false);
        self.pending.replace(false)
    }

    pub fn replace(&self, groups: Vec<adw::PreferencesGroup>) {
        for old in self.groups.borrow_mut().drain(..) {
            self.page.remove(&old);
        }
        for group in &groups {
            self.page.add(group);
        }
        *self.groups.borrow_mut() = groups;
    }

    /// Calls `refresh` when the page is shown and every `secs` seconds while it stays visible.
    pub fn auto_refresh(&self, secs: u32, refresh: Rc<dyn Fn()>) {
        {
            let refresh = refresh.clone();
            self.page.connect_map(move |_| refresh());
        }
        let page = self.page.downgrade();
        gtk::glib::timeout_add_seconds_local(secs, move || {
            let Some(page) = page.upgrade() else { return gtk::glib::ControlFlow::Break };
            if page.is_mapped() {
                refresh();
            }
            gtk::glib::ControlFlow::Continue
        });
    }
}

pub fn group(title: &str, description: Option<&str>) -> adw::PreferencesGroup {
    // Group titles are markup; escape them so "Date & Time" shows as written.
    let g = adw::PreferencesGroup::new();
    g.set_title(&gtk::glib::markup_escape_text(title));
    if let Some(d) = description {
        g.set_description(Some(&gtk::glib::markup_escape_text(d)));
    }
    g
}

pub fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.add_css_class("flat");
    b.set_valign(gtk::Align::Center);
    b.set_tooltip_text(Some(tooltip));
    b
}

pub fn text_button(label: &str) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    b.set_valign(gtk::Align::Center);
    b
}

pub fn status_row(title: &str, subtitle: &str) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    // Titles come from the system (SSIDs, device names); never parse them as markup.
    row.set_use_markup(false);
    row.set_title(title);
    if !subtitle.is_empty() {
        row.set_subtitle(subtitle);
    }
    row
}

// ── Rows bound to a Noctalia setting ─────────────────────────────────────────

/// Shown instead of a shell page when Noctalia's settings can't be read.
pub fn shell_missing(ctx: &Ctx) -> Option<adw::PreferencesPage> {
    if ctx.shell.available() {
        return None;
    }
    let page = adw::PreferencesPage::new();
    let g = group("Desktop shell unavailable", Some(&ctx.shell.error()));
    let row = status_row("Noctalia provides the bar, dock and lock screen", "Start it, then reopen Settings");
    g.add(&row);
    page.add(&g);
    Some(page)
}

pub fn shell_switch(ctx: &Ctx, title: &str, subtitle: &str, path: &[&str], default: bool) -> adw::SwitchRow {
    let row = adw::SwitchRow::new();
    row.set_title(title);
    if !subtitle.is_empty() {
        row.set_subtitle(subtitle);
    }
    row.set_active(ctx.shell.bool(path, default));
    let shell = ctx.shell.clone();
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    row.connect_active_notify(move |r| {
        let p: Vec<&str> = path.iter().map(String::as_str).collect();
        shell.set(&p, r.is_active());
    });
    row
}

/// Integer setting.
#[allow(clippy::too_many_arguments)]
pub fn shell_int(ctx: &Ctx, title: &str, subtitle: &str, path: &[&str], min: i64, max: i64, step: i64, default: i64) -> adw::SpinRow {
    let value = ctx.shell.int(path, default).clamp(min, max);
    let row = spin_row(title, subtitle, min as f64, max as f64, step as f64, 0, value as f64);
    let shell = ctx.shell.clone();
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    on_value(&row, move |v| {
        let p: Vec<&str> = path.iter().map(String::as_str).collect();
        shell.set(&p, v.round() as i64);
    });
    row
}

/// A 0–1 setting shown as a percentage.
pub fn shell_percent(ctx: &Ctx, title: &str, subtitle: &str, path: &[&str], default: f64) -> adw::SpinRow {
    let value = (ctx.shell.float(path, default) * 100.0).round().clamp(0.0, 100.0);
    let row = spin_row(title, subtitle, 0.0, 100.0, 5.0, 0, value);
    let shell = ctx.shell.clone();
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    on_value(&row, move |v| {
        let p: Vec<&str> = path.iter().map(String::as_str).collect();
        shell.set(&p, (v / 100.0 * 100.0).round() / 100.0);
    });
    row
}

/// Float setting with a fixed number of decimals.
#[allow(clippy::too_many_arguments)]
pub fn shell_float(ctx: &Ctx, title: &str, subtitle: &str, path: &[&str], min: f64, max: f64, step: f64, digits: u32, default: f64) -> adw::SpinRow {
    let value = ctx.shell.float(path, default).clamp(min, max);
    let row = spin_row(title, subtitle, min, max, step, digits, value);
    let shell = ctx.shell.clone();
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    on_value(&row, move |v| {
        let p: Vec<&str> = path.iter().map(String::as_str).collect();
        let scale = 10f64.powi(digits as i32);
        shell.set(&p, (v * scale).round() / scale);
    });
    row
}

/// A drop-down; `options` are (stored value, label).
pub fn combo(title: &str, subtitle: &str, options: &[(&str, &str)], current: &str) -> adw::ComboRow {
    let labels: Vec<&str> = options.iter().map(|(_, l)| *l).collect();
    let row = adw::ComboRow::new();
    row.set_title(title);
    if !subtitle.is_empty() {
        row.set_subtitle(subtitle);
    }
    row.set_model(Some(&gtk::StringList::new(&labels)));
    if let Some(i) = options.iter().position(|(v, _)| *v == current) {
        row.set_selected(i as u32);
    }
    row
}

pub fn on_selected<F: Fn(usize) + 'static>(row: &adw::ComboRow, f: F) {
    row.connect_selected_notify(move |r| {
        let i = r.selected();
        if i != gtk::INVALID_LIST_POSITION {
            f(i as usize);
        }
    });
}

pub fn shell_combo(ctx: &Ctx, title: &str, subtitle: &str, path: &[&str], options: &'static [(&'static str, &'static str)], default: &str) -> adw::ComboRow {
    let current = ctx.shell.string(path, default);
    let row = combo(title, subtitle, options, &current);
    let shell = ctx.shell.clone();
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    on_selected(&row, move |i| {
        let p: Vec<&str> = path.iter().map(String::as_str).collect();
        shell.set(&p, options[i].0);
    });
    row
}

pub fn page_with(groups: &[&adw::PreferencesGroup]) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    for g in groups {
        page.add(*g);
    }
    page
}

/// A dialog asking for one line of text; `done` gets the trimmed text when confirmed.
pub fn ask_text<F: Fn(String) + 'static>(parent: &impl IsA<gtk::Widget>, heading: &str, body: &str, initial: &str, confirm: &str, done: F) {
    let dialog = adw::AlertDialog::new(Some(heading), if body.is_empty() { None } else { Some(body) });
    let entry = gtk::Entry::new();
    entry.set_text(initial);
    entry.set_activates_default(true);
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("ok", confirm);
    dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("ok"));
    dialog.set_close_response("cancel");
    let e = entry.clone();
    dialog.connect_response(None, move |_, resp| {
        if resp == "ok" {
            let text = e.text().trim().to_string();
            if !text.is_empty() {
                done(text);
            }
        }
    });
    dialog.present(Some(parent));
    entry.grab_focus();
}

/// A searchable list of strings (time zones, languages…); `done` gets the chosen item.
pub fn pick_from_list<F: Fn(String) + 'static>(parent: &impl IsA<gtk::Widget>, title: &str, items: Vec<(String, String)>, done: F) {
    let dialog = adw::Dialog::new();
    dialog.set_title(title);
    dialog.set_content_width(420);
    dialog.set_content_height(560);
    let search = gtk::SearchEntry::new();
    search.set_margin_start(12);
    search.set_margin_end(12);
    search.set_margin_bottom(6);
    let list = gtk::ListBox::new();
    list.add_css_class("navigation-sidebar");
    for (_, label) in &items {
        let l = gtk::Label::new(Some(label));
        l.set_xalign(0.0);
        l.set_margin_top(8);
        l.set_margin_bottom(8);
        l.set_margin_start(6);
        list.append(&l);
    }
    let haystack: Vec<String> = items.iter().map(|(v, l)| format!("{v} {l}").to_lowercase().replace('_', " ")).collect();
    {
        let search = search.clone();
        list.set_filter_func(move |row| {
            let q = search.text().to_lowercase().replace('_', " ");
            let q = q.trim();
            q.is_empty() || haystack.get(row.index() as usize).is_some_and(|h| h.contains(q))
        });
    }
    {
        let list = list.clone();
        search.connect_search_changed(move |_| list.invalidate_filter());
    }
    {
        let d = dialog.clone();
        list.connect_row_activated(move |_, row| {
            if let Some((value, _)) = items.get(row.index() as usize) {
                done(value.clone());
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

/// An action row with a button at the end.
pub fn button_row(title: &str, subtitle: &str, label: &str) -> (adw::ActionRow, gtk::Button) {
    let row = adw::ActionRow::new();
    row.set_use_markup(false);
    row.set_title(title);
    if !subtitle.is_empty() {
        row.set_subtitle(subtitle);
    }
    let button = text_button(label);
    row.add_suffix(&button);
    row.set_activatable_widget(Some(&button));
    (row, button)
}
