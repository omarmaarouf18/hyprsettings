pub mod appearance;
pub mod bluetooth;
pub mod displays;
pub mod keyboard;
pub mod network;
pub mod printers;
pub mod shell;
pub mod workspaces;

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
    let g = adw::PreferencesGroup::new();
    g.set_title(title);
    if let Some(d) = description {
        g.set_description(Some(d));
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
