//! Installed applications (.desktop files) and default-app associations (mimeapps.list).

use crate::store::home;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    /// File name, e.g. "firefox.desktop".
    pub id: String,
    pub name: String,
    pub exec: String,
    pub icon: String,
    pub mime: Vec<String>,
    pub hidden: bool,
}

impl App {
    /// The command without desktop-entry field codes (%U, %f …).
    pub fn command(&self) -> String {
        strip_field_codes(&self.exec)
    }
}

pub fn strip_field_codes(exec: &str) -> String {
    exec.split_whitespace()
        .filter(|w| !(w.len() == 2 && w.starts_with('%')))
        .collect::<Vec<_>>()
        .join(" ")
        .replace("%%", "%")
}

fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"))];
    dirs.push(home().join(".local/share/flatpak/exports/share"));
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share"));
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(sys.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    dirs
}

pub fn parse_entry(id: &str, text: &str) -> Option<App> {
    let mut in_entry = false;
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            map.entry(k.trim().to_string()).or_insert_with(|| v.trim().to_string());
        }
    }
    if map.get("Type").map(String::as_str) != Some("Application") {
        return None;
    }
    let truthy = |k: &str| map.get(k).is_some_and(|v| v == "true");
    Some(App {
        id: id.to_string(),
        name: map.get("Name").cloned().unwrap_or_else(|| id.trim_end_matches(".desktop").to_string()),
        exec: map.get("Exec").cloned().unwrap_or_default(),
        icon: map.get("Icon").cloned().unwrap_or_else(|| "application-x-executable".into()),
        mime: map
            .get("MimeType")
            .map(|m| m.split(';').filter(|s| !s.is_empty()).map(str::to_string).collect())
            .unwrap_or_default(),
        hidden: truthy("NoDisplay") || truthy("Hidden"),
    })
}

/// All applications; the first file with a given id wins, like the menu does.
pub fn apps() -> Vec<App> {
    let mut seen: BTreeMap<String, App> = BTreeMap::new();
    for dir in data_dirs() {
        let Ok(entries) = std::fs::read_dir(dir.join("applications")) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            let Some(id) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
            if !id.ends_with(".desktop") || seen.contains_key(&id) {
                continue;
            }
            if let Some(app) = std::fs::read_to_string(&path).ok().and_then(|t| parse_entry(&id, &t)) {
                seen.insert(id, app);
            }
        }
    }
    let mut out: Vec<App> = seen.into_values().filter(|a| !a.exec.is_empty()).collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

pub fn user_mimeapps() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"))
        .join("mimeapps.list")
}

fn mimeapps_files() -> Vec<PathBuf> {
    let config = user_mimeapps().parent().map(Path::to_path_buf).unwrap_or_default();
    let mut files = vec![config.join("hyprland-mimeapps.list"), config.join("mimeapps.list"), PathBuf::from("/etc/xdg/mimeapps.list")];
    for dir in data_dirs() {
        files.push(dir.join("applications/mimeapps.list"));
        files.push(dir.join("applications/defaults.list"));
    }
    files
}

/// Values of `key` in the [Default Applications] section (also [Default Applications] of defaults.list).
pub fn defaults_in(text: &str, key: &str) -> Vec<String> {
    let mut in_section = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_section = t == "[Default Applications]";
            continue;
        }
        if in_section {
            if let Some((k, v)) = t.split_once('=') {
                if k.trim() == key {
                    return v.split(';').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect();
                }
            }
        }
    }
    Vec::new()
}

/// The app that opens `mime` today, among `apps`.
pub fn default_for(mime: &str, apps: &[App]) -> Option<String> {
    for file in mimeapps_files() {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        for id in defaults_in(&text, mime) {
            if apps.iter().any(|a| a.id == id) {
                return Some(id);
            }
        }
    }
    apps.iter().find(|a| a.mime.iter().any(|m| m == mime)).map(|a| a.id.clone())
}

/// Sets [Default Applications] entries in `text`, keeping everything else.
pub fn set_defaults(text: &str, entries: &[(String, String)]) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let start = lines.iter().position(|l| l.trim() == "[Default Applications]");
    let start = match start {
        Some(i) => i,
        None => {
            if !lines.is_empty() && !lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[Default Applications]".into());
            lines.len() - 1
        }
    };
    let mut end = lines[start + 1..].iter().position(|l| l.trim().starts_with('[')).map(|i| start + 1 + i).unwrap_or(lines.len());
    // Drop trailing blank lines inside the section so new keys stay grouped.
    while end > start + 1 && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    for (key, value) in entries {
        let found = (start + 1..end).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim() == key));
        let line = format!("{key}={value};");
        match found {
            Some(i) => lines[i] = line,
            None => {
                lines.insert(end, line);
                end += 1;
            }
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

pub fn write_defaults(mimes: &[&str], app_id: &str) -> Result<(), String> {
    let path = user_mimeapps();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let entries: Vec<(String, String)> = mimes.iter().map(|m| (m.to_string(), app_id.to_string())).collect();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, set_defaults(&text, &entries)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_parse_and_strip_field_codes() {
        let text = "[Desktop Entry]\nType=Application\nName=Firefox\nName[ar]=فايرفوكس\nExec=firefox %u\nIcon=firefox\nMimeType=text/html;x-scheme-handler/http;\n[Desktop Action new]\nName=New Window\nExec=firefox --new-window\n";
        let app = parse_entry("firefox.desktop", text).unwrap();
        assert_eq!(app.name, "Firefox");
        assert_eq!(app.command(), "firefox");
        assert_eq!(app.mime, vec!["text/html", "x-scheme-handler/http"]);
        assert!(parse_entry("x.desktop", "[Desktop Entry]\nType=Link\n").is_none());
    }

    #[test]
    fn defaults_are_replaced_in_place_and_added_once() {
        let text = "[Added Associations]\ntext/plain=gedit.desktop;\n\n[Default Applications]\ntext/plain=gedit.desktop;\n\n[Removed Associations]\n";
        let out = set_defaults(
            text,
            &[("text/plain".into(), "code.desktop".into()), ("inode/directory".into(), "nautilus.desktop".into())],
        );
        assert_eq!(defaults_in(&out, "text/plain"), vec!["code.desktop"]);
        assert_eq!(defaults_in(&out, "inode/directory"), vec!["nautilus.desktop"]);
        assert!(out.contains("[Added Associations]\ntext/plain=gedit.desktop;"));
        assert!(out.contains("[Removed Associations]"));
        let fresh = set_defaults("", &[("a/b".into(), "x.desktop".into())]);
        assert_eq!(fresh, "[Default Applications]\na/b=x.desktop;\n");
    }
}
