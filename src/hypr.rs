//! Thin wrappers around `hyprctl`: read live state, apply Lua at runtime.

use serde::Deserialize;
use std::process::Command;

fn hyprctl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("hyprctl")
        .args(args)
        .output()
        .map_err(|e| format!("could not run hyprctl: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() { stdout } else { stderr });
    }
    Ok(stdout)
}

/// Runs Lua inside the running compositor (Hyprland 0.55+ Lua config).
/// Changes are live but not persisted; persistence goes through `lua::write`.
pub fn eval(code: &str) -> Result<(), String> {
    let out = hyprctl(&["eval", code])?;
    if out.is_empty() || out == "ok" {
        Ok(())
    } else {
        Err(out)
    }
}

pub fn reload() -> Result<(), String> {
    hyprctl(&["reload"]).map(|_| ())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveMonitor {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub width: i32,
    pub height: i32,
    pub refresh_rate: f64,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    #[serde(default)]
    pub transform: i32,
    #[serde(default)]
    pub available_modes: Vec<String>,
    /// Turned off in the layout (still plugged in).
    #[serde(default)]
    pub disabled: bool,
}

pub fn monitors() -> Vec<LiveMonitor> {
    // "all" also lists screens that are turned off, so they can be turned back on.
    hyprctl(&["monitors", "all", "-j"])
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[derive(Debug, Default, Deserialize)]
struct OptionValue {
    int: Option<i64>,
    float: Option<f64>,
    bool: Option<bool>,
    str: Option<String>,
    custom: Option<String>,
}

fn option(name: &str) -> Option<OptionValue> {
    hyprctl(&["getoption", name, "-j"])
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

/// Integer option; css-gap options ("5 5 5 5") yield their first value.
pub fn get_int(name: &str) -> Option<i64> {
    let v = option(name)?;
    v.int
        .or_else(|| v.bool.map(i64::from))
        .or_else(|| v.float.map(|f| f.round() as i64))
        .or_else(|| v.custom.as_deref().and_then(|c| c.split_whitespace().next()?.parse().ok()))
}

pub fn get_float(name: &str) -> Option<f64> {
    let v = option(name)?;
    v.float.or_else(|| v.int.map(|i| i as f64))
}

pub fn get_str(name: &str) -> Option<String> {
    let v = option(name)?;
    v.str.or(v.custom)
}

/// Quotes a Rust string as a Lua string literal.
pub fn lua_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}
