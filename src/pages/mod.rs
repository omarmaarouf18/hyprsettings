pub mod appearance;
pub mod displays;
pub mod keyboard;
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
