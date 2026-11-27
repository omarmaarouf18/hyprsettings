//! Noctalia (the desktop shell) settings.
//!
//! Reads the effective config with `noctalia config export full` and writes changes to
//! `~/.local/state/noctalia/settings.toml` — the same file Noctalia's own settings window
//! writes. Noctalia watches that file and applies changes immediately, so both apps stay in
//! sync and nothing is duplicated.

use crate::cmd;
use crate::store::home;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use toml_edit::{DocumentMut, Item, Table, Value};

/// Where Noctalia's binary lives: the self-built copy in ~/.local/bin wins over the package.
pub fn bin() -> String {
    let local = home().join(".local/bin/noctalia");
    if local.is_file() {
        local.to_string_lossy().into_owned()
    } else {
        "noctalia".into()
    }
}

pub fn settings_path() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(".local/state"));
    state.join("noctalia/settings.toml")
}

pub fn msg_async<F: FnOnce(Result<String, String>) + 'static>(args: &[&str], done: F) {
    let mut all = vec!["msg"];
    all.extend_from_slice(args);
    let program = bin();
    cmd::spawn(&program, &all, done);
}

fn lookup<'a>(doc: &'a Table, path: &[&str]) -> Option<&'a Item> {
    let (first, rest) = path.split_first()?;
    let mut item = doc.get(first)?;
    for key in rest {
        // Item::get walks both normal and inline tables.
        item = item.get(key)?;
    }
    Some(item)
}

pub type ErrorSink = Rc<dyn Fn(String)>;

/// The shell's effective settings plus a debounced writer for changes.
pub struct Live {
    effective: RefCell<Option<DocumentMut>>,
    error: RefCell<String>,
    pending: RefCell<BTreeMap<Vec<String>, Value>>,
    timer: RefCell<Option<gtk::glib::SourceId>>,
    /// Called with an error message when writing fails.
    pub on_error: RefCell<Option<ErrorSink>>,
}

impl Live {
    pub fn load() -> Rc<Self> {
        let live = Rc::new(Self {
            effective: RefCell::new(None),
            error: RefCell::new(String::new()),
            pending: RefCell::new(BTreeMap::new()),
            timer: RefCell::new(None),
            on_error: RefCell::new(None),
        });
        live.reload();
        live
    }

    pub fn reload(&self) {
        match cmd::run_str(&bin(), &["config", "export", "full"]) {
            Ok(text) => match text.parse::<DocumentMut>() {
                Ok(doc) => {
                    *self.effective.borrow_mut() = Some(doc);
                    self.error.borrow_mut().clear();
                }
                Err(e) => *self.error.borrow_mut() = format!("could not read Noctalia's settings: {e}"),
            },
            Err(e) => *self.error.borrow_mut() = format!("Noctalia isn't available ({e})"),
        }
    }

    pub fn available(&self) -> bool {
        self.effective.borrow().is_some()
    }

    pub fn error(&self) -> String {
        self.error.borrow().clone()
    }

    fn with<T>(&self, path: &[&str], f: impl FnOnce(&Item) -> Option<T>) -> Option<T> {
        let doc = self.effective.borrow();
        let item = lookup(doc.as_ref()?.as_table(), path)?;
        f(item)
    }

    pub fn bool(&self, path: &[&str], default: bool) -> bool {
        self.with(path, |i| i.as_bool()).unwrap_or(default)
    }

    pub fn int(&self, path: &[&str], default: i64) -> i64 {
        self.with(path, |i| i.as_integer().or_else(|| i.as_float().map(|f| f.round() as i64)))
            .unwrap_or(default)
    }

    pub fn float(&self, path: &[&str], default: f64) -> f64 {
        self.with(path, |i| i.as_float().or_else(|| i.as_integer().map(|n| n as f64)))
            .unwrap_or(default)
    }

    pub fn string(&self, path: &[&str], default: &str) -> String {
        self.with(path, |i| i.as_str().map(str::to_string)).unwrap_or_else(|| default.to_string())
    }

    pub fn strings(&self, path: &[&str]) -> Vec<String> {
        self.with(path, |i| {
            i.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        })
        .unwrap_or_default()
    }

    /// Keys of a table, in file order (e.g. bar names, idle behaviors).
    pub fn keys(&self, path: &[&str]) -> Vec<String> {
        self.with(path, |i| i.as_table_like().map(|t| t.iter().map(|(k, _)| k.to_string()).collect()))
            .unwrap_or_default()
    }

    /// The bar the page edits: "default" when present, otherwise the first one.
    pub fn bar_name(&self) -> String {
        let bars: Vec<String> = self
            .keys(&["bar"])
            .into_iter()
            .filter(|name| self.with(&["bar", name], |i| i.as_table_like().map(|_| ())).is_some())
            .collect();
        if bars.iter().any(|b| b == "default") {
            "default".into()
        } else {
            bars.into_iter().next().unwrap_or_else(|| "default".into())
        }
    }

    /// Records a change; it is written to settings.toml shortly after the last edit.
    pub fn set(self: &Rc<Self>, path: &[&str], value: impl Into<Value>) {
        let value = value.into();
        if let Some(doc) = self.effective.borrow_mut().as_mut() {
            set_in(doc.as_table_mut(), path, value.clone());
        }
        let key: Vec<String> = path.iter().map(|s| s.to_string()).collect();
        self.pending.borrow_mut().insert(key, value);
        if let Some(id) = self.timer.borrow_mut().take() {
            id.remove();
        }
        let me = Rc::downgrade(self);
        let id = gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(350), move || {
            if let Some(me) = me.upgrade() {
                me.timer.borrow_mut().take();
                me.flush();
            }
        });
        *self.timer.borrow_mut() = Some(id);
    }

    pub fn flush(&self) {
        let changes: Vec<(Vec<String>, Value)> = std::mem::take(&mut *self.pending.borrow_mut()).into_iter().collect();
        if changes.is_empty() {
            return;
        }
        if let Err(e) = write_overrides(&settings_path(), &changes) {
            if let Some(cb) = self.on_error.borrow().clone() {
                cb(e);
            }
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.flush();
    }
}

/// A string from settings.toml itself (wallpaper paths live only there).
pub fn override_string(path: &[&str]) -> Option<String> {
    let text = std::fs::read_to_string(settings_path()).ok()?;
    let doc: DocumentMut = text.parse().ok()?;
    lookup(doc.as_table(), path)?.as_str().map(str::to_string)
}

/// The wallpaper shown now: the default one, else the last one set.
pub fn current_wallpaper(live: &Live) -> Option<PathBuf> {
    let raw = override_string(&["wallpaper", "default", "path"])
        .or_else(|| override_string(&["wallpaper", "last", "path"]))
        .or_else(|| Some(live.string(&["wallpaper", "default", "path"], "")).filter(|s| !s.is_empty()))?;
    Some(expand(&raw))
}

pub fn expand(raw: &str) -> PathBuf {
    match raw.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None if raw == "~" => home(),
        None => PathBuf::from(raw),
    }
}

fn set_in(root: &mut Table, path: &[&str], value: Value) {
    let Some((last, parents)) = path.split_last() else { return };
    let mut table = root;
    for key in parents {
        let entry = table.entry(key).or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        });
        if !entry.is_table() {
            // An inline table or a scalar in the way: replace it with a real table.
            let mut t = match entry.as_inline_table() {
                Some(inline) => inline.clone().into_table(),
                None => Table::new(),
            };
            t.set_implicit(true);
            *entry = Item::Table(t);
        }
        table = entry.as_table_mut().expect("table");
    }
    // Keep the existing formatting/comments of the key if present.
    match table.get_mut(last) {
        Some(item) if item.is_value() => {
            let decor = item.as_value().map(|v| v.decor().clone());
            let mut value = value;
            if let Some(decor) = decor {
                *value.decor_mut() = decor;
            }
            *item = Item::Value(value);
        }
        _ => {
            table.insert(last, Item::Value(value));
        }
    }
}

/// Applies `changes` to the overrides file, preserving everything else in it.
pub fn write_overrides(path: &std::path::Path, changes: &[(Vec<String>, Value)]) -> Result<(), String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut doc: DocumentMut = text.parse().map_err(|e| format!("{}: {e}", path.display()))?;
    for (key, value) in changes {
        let parts: Vec<&str> = key.iter().map(String::as_str).collect();
        set_in(doc.as_table_mut(), &parts, value.clone());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // Write-then-rename so Noctalia's file watcher never sees a half-written file.
    let tmp = path.with_extension("toml.hyprsettings-tmp");
    std::fs::write(&tmp, doc.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_keep_other_keys_and_comments() {
        let dir = std::env::temp_dir().join(format!("hs-noc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.toml");
        std::fs::write(&path, "# mine\n[dock]\npinned = [\"a.desktop\"]\nicon_size = 44 # big\n").unwrap();
        write_overrides(
            &path,
            &[
                (vec!["dock".into(), "icon_size".into()], Value::from(36i64)),
                (vec!["bar".into(), "default".into(), "thickness".into()], Value::from(40i64)),
                (vec!["dock".into(), "background_opacity".into()], Value::from(1.0f64)),
            ],
        )
        .unwrap();
        let out = std::fs::read_to_string(&path).unwrap();
        assert!(out.contains("# mine"));
        assert!(out.contains("pinned = [\"a.desktop\"]"));
        assert!(out.contains("icon_size = 36 # big"));
        assert!(out.contains("[bar.default]"));
        assert!(out.contains("thickness = 40"));
        assert!(out.contains("background_opacity = 1.0"));
        let doc: DocumentMut = out.parse().unwrap();
        assert_eq!(lookup(doc.as_table(), &["bar", "default", "thickness"]).and_then(|i| i.as_integer()), Some(40));
        std::fs::remove_dir_all(&dir).ok();
    }
}
