//! Settings model: the app's own source of truth, saved as JSON and rendered to Lua.

use crate::hypr;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorCfg {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub width: i32,
    pub height: i32,
    pub refresh: f64,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    #[serde(default)]
    pub transform: i32,
    /// Modes reported by the compositor ("1920x1080@60.00Hz"); refreshed on start, not saved.
    #[serde(skip)]
    pub modes: Vec<String>,
}

impl MonitorCfg {
    /// Size in layout (logical) pixels, accounting for scale and 90/270 rotation.
    pub fn logical_size(&self) -> (i32, i32) {
        let s = if self.scale > 0.0 { self.scale } else { 1.0 };
        let w = (self.width as f64 / s).round() as i32;
        let h = (self.height as f64 / s).round() as i32;
        if self.transform % 2 == 1 {
            (h, w)
        } else {
            (w, h)
        }
    }

    pub fn mode_string(&self) -> String {
        format!("{}x{}@{:.2}", self.width, self.height, self.refresh)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceCfg {
    pub per_monitor_enabled: bool,
    pub per_monitor: u32,
}

impl Default for WorkspaceCfg {
    fn default() -> Self {
        Self { per_monitor_enabled: true, per_monitor: 5 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Appearance {
    pub gaps_in: i64,
    pub gaps_out: i64,
    pub border_size: i64,
    pub rounding: i64,
    pub active_opacity: f64,
    pub inactive_opacity: f64,
    pub blur: bool,
    pub blur_size: i64,
    pub blur_passes: i64,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            gaps_in: 5,
            gaps_out: 12,
            border_size: 0,
            rounding: 12,
            active_opacity: 1.0,
            inactive_opacity: 0.92,
            blur: true,
            blur_size: 8,
            blur_passes: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keyboard {
    pub layouts: String,
    pub switch_option: String,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self { layouts: "us".into(), switch_option: "grp:alt_shift_toggle".into() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub monitors: Vec<MonitorCfg>,
    #[serde(default)]
    pub workspaces: WorkspaceCfg,
    #[serde(default)]
    pub appearance: Appearance,
    #[serde(default)]
    pub keyboard: Keyboard,
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

fn json_path() -> PathBuf {
    home().join(".config/hyprsettings/settings.json")
}

fn monitor_from_live(m: &hypr::LiveMonitor) -> MonitorCfg {
    let mut modes: Vec<String> = Vec::new();
    for mode in &m.available_modes {
        if !modes.contains(mode) {
            modes.push(mode.clone());
        }
    }
    MonitorCfg {
        name: m.name.clone(),
        description: m.description.clone(),
        width: m.width,
        height: m.height,
        refresh: m.refresh_rate,
        x: m.x,
        y: m.y,
        scale: m.scale,
        transform: m.transform,
        modes,
    }
}

/// Current values from the running compositor, used on first launch.
fn detect() -> Settings {
    let d = Appearance::default();
    let appearance = Appearance {
        gaps_in: hypr::get_int("general:gaps_in").unwrap_or(d.gaps_in),
        gaps_out: hypr::get_int("general:gaps_out").unwrap_or(d.gaps_out),
        border_size: hypr::get_int("general:border_size").unwrap_or(d.border_size),
        rounding: hypr::get_int("decoration:rounding").unwrap_or(d.rounding),
        active_opacity: hypr::get_float("decoration:active_opacity").unwrap_or(d.active_opacity),
        inactive_opacity: hypr::get_float("decoration:inactive_opacity").unwrap_or(d.inactive_opacity),
        blur: hypr::get_int("decoration:blur:enabled").map(|v| v != 0).unwrap_or(d.blur),
        blur_size: hypr::get_int("decoration:blur:size").unwrap_or(d.blur_size),
        blur_passes: hypr::get_int("decoration:blur:passes").unwrap_or(d.blur_passes),
    };
    let keyboard = Keyboard {
        layouts: hypr::get_str("input:kb_layout").filter(|s| !s.is_empty()).unwrap_or_else(|| "us".into()),
        switch_option: hypr::get_str("input:kb_options")
            .and_then(|o| o.split(',').find(|p| p.starts_with("grp:")).map(str::to_string))
            .unwrap_or_else(|| Keyboard::default().switch_option),
    };
    Settings {
        monitors: hypr::monitors().iter().map(monitor_from_live).collect(),
        workspaces: WorkspaceCfg::default(),
        appearance,
        keyboard,
    }
}

/// Saved settings merged with the monitors that are connected right now.
pub fn load() -> Settings {
    let saved: Option<Settings> = std::fs::read_to_string(json_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let Some(mut settings) = saved else {
        return detect();
    };
    let live = hypr::monitors();
    let mut monitors = Vec::new();
    for m in &live {
        let mut cfg = monitor_from_live(m);
        if let Some(saved) = settings.monitors.iter().find(|s| s.name == m.name) {
            let modes = cfg.modes.clone();
            cfg = saved.clone();
            cfg.modes = modes;
            cfg.description = m.description.clone();
        }
        monitors.push(cfg);
    }
    // Keep saved monitors that are unplugged right now so their layout survives.
    for saved in &settings.monitors {
        if !monitors.iter().any(|m| m.name == saved.name) {
            monitors.push(saved.clone());
        }
    }
    settings.monitors = monitors;
    settings
}

pub fn save(settings: &Settings) -> Result<(), String> {
    let path = json_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())
}

pub fn connected_names() -> Vec<String> {
    hypr::monitors().into_iter().map(|m| m.name).collect()
}
