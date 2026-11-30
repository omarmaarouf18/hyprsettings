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
    /// False when the screen is turned off ("only the other screen").
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Shows the same picture as this output (mirror mode); empty when not mirroring.
    #[serde(default)]
    pub mirror: String,
    /// Variable refresh rate: -1 follows Hyprland's default, 0 off, 1 on, 2 fullscreen only.
    #[serde(default = "minus_one")]
    pub vrr: i32,
    /// Modes reported by the compositor ("1920x1080@60.00Hz"); refreshed on start, not saved.
    #[serde(skip)]
    pub modes: Vec<String>,
}

fn minus_one() -> i32 {
    -1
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
    /// Earlier per-screen choice; read once and turned into `primary_only`.
    #[serde(default, skip_serializing)]
    pub static_screens: Vec<String>,
    /// GNOME's "workspaces on the main screen only": every other screen keeps one fixed
    /// workspace that never switches.
    #[serde(default)]
    pub primary_only: bool,
    /// The main screen's connector name. If it isn't connected, the leftmost screen is main.
    #[serde(default)]
    pub primary: String,
    /// GNOME-style dynamic workspaces: you can step onto one empty workspace after the
    /// last used one, never further (no endless empty workspaces).
    #[serde(default = "yes_ws")]
    pub dynamic: bool,
}

fn yes_ws() -> bool {
    true
}

impl Default for WorkspaceCfg {
    fn default() -> Self {
        Self {
            per_monitor_enabled: true,
            per_monitor: 5,
            static_screens: Vec::new(),
            primary_only: false,
            primary: String::new(),
            dynamic: true,
        }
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
    /// Hyprland darkens what's behind blur by default (brightness 0.82, contrast 0.89);
    /// 1.0 keeps the wallpaper's own light and color, which reads as clear glass.
    #[serde(default = "one")]
    pub blur_brightness: f64,
    #[serde(default = "one")]
    pub blur_contrast: f64,
    /// Color boost for blurred areas (0 = none).
    #[serde(default = "glass_vibrancy")]
    pub blur_vibrancy: f64,
    #[serde(default = "glass_noise")]
    pub blur_noise: f64,
}

fn one() -> f64 {
    1.0
}

fn glass_vibrancy() -> f64 {
    0.12
}

fn glass_noise() -> f64 {
    0.01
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
            blur_brightness: one(),
            blur_contrast: one(),
            blur_vibrancy: glass_vibrancy(),
            blur_noise: glass_noise(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keyboard {
    pub layouts: String,
    pub switch_option: String,
    /// Milliseconds a key is held before it repeats.
    #[serde(default = "repeat_delay")]
    pub repeat_delay: i64,
    /// Repeats per second while held.
    #[serde(default = "repeat_rate")]
    pub repeat_rate: i64,
    #[serde(default)]
    pub numlock: bool,
    /// Compose key as an xkb option ("compose:ralt"), empty for none.
    #[serde(default)]
    pub compose: String,
}

fn repeat_delay() -> i64 {
    600
}

fn repeat_rate() -> i64 {
    25
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            layouts: "us".into(),
            switch_option: "grp:alt_shift_toggle".into(),
            repeat_delay: repeat_delay(),
            repeat_rate: repeat_rate(),
            numlock: false,
            compose: String::new(),
        }
    }
}

/// Accessibility: what isn't a GTK setting (those are written straight to gsettings).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Accessibility {
    pub cursor_size: i64,
    pub reduce_motion: bool,
    /// Super+Alt+8 / Super+Alt+= / Super+Alt+- magnify around the pointer.
    pub zoom_keys: bool,
}

impl Default for Accessibility {
    fn default() -> Self {
        Self { cursor_size: 24, reduce_motion: false, zoom_keys: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Pointer {
    /// -1.0 (slow) .. 1.0 (fast); applies to every pointing device.
    pub sensitivity: f64,
    /// "adaptive" (acceleration) or "flat".
    pub accel_profile: String,
    pub left_handed: bool,
    pub mouse_natural_scroll: bool,
    pub mouse_scroll_factor: f64,
    pub touchpad_natural_scroll: bool,
    pub tap_to_click: bool,
    pub tap_and_drag: bool,
    pub disable_while_typing: bool,
    pub touchpad_scroll_factor: f64,
    /// Two-finger click = right click instead of clicking in the bottom-right corner.
    pub clickfinger: bool,
    /// 1 = keyboard focus follows the mouse, 0 = click to focus.
    pub follow_mouse: i64,
}

impl Default for Pointer {
    fn default() -> Self {
        Self {
            sensitivity: 0.0,
            accel_profile: "adaptive".into(),
            left_handed: false,
            mouse_natural_scroll: false,
            mouse_scroll_factor: 1.0,
            touchpad_natural_scroll: true,
            tap_to_click: true,
            tap_and_drag: true,
            disable_while_typing: true,
            touchpad_scroll_factor: 1.0,
            clickfinger: true,
            follow_mouse: 1,
        }
    }
}

/// A program started once when Hyprland starts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StartupApp {
    pub name: String,
    pub command: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

/// A shortcut added in this app: either a command, or an existing action moved to new keys.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomShortcut {
    /// Display key, e.g. "SUPER + SHIFT + B".
    pub keys: String,
    /// What it does, as a Lua dispatcher expression, e.g. `hl.dsp.exec_cmd("firefox")`.
    pub action: String,
    /// Human label shown in the list.
    pub label: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcuts {
    /// Shortcuts from hyprland.lua that are switched off (display keys).
    pub disabled: Vec<String>,
    pub custom: Vec<CustomShortcut>,
}

/// ASUS laptops.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AsusCfg {
    /// Bind the fan, lighting, keyboard light and ROG keys.
    pub keys: bool,
}

impl Default for AsusCfg {
    fn default() -> Self {
        Self { keys: true }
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
    #[serde(default)]
    pub pointer: Pointer,
    #[serde(default)]
    pub startup: Vec<StartupApp>,
    #[serde(default)]
    pub shortcuts: Shortcuts,
    #[serde(default)]
    pub asus: AsusCfg,
    #[serde(default)]
    pub accessibility: Accessibility,
    /// Screen layout remembered per set of connected screens ("HDMI-A-1+eDP-1" → layout), so
    /// docking and undocking each get back the arrangement you last saved for them.
    #[serde(default)]
    pub display_profiles: std::collections::BTreeMap<String, Vec<MonitorCfg>>,
    /// Set once the pointer settings were read from the running compositor.
    #[serde(default)]
    pub pointer_detected: bool,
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
        enabled: !m.disabled,
        mirror: String::new(),
        vrr: -1,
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
        ..d
    };
    let keyboard = Keyboard {
        layouts: hypr::get_str("input:kb_layout").filter(|s| !s.is_empty()).unwrap_or_else(|| "us".into()),
        switch_option: hypr::get_str("input:kb_options")
            .and_then(|o| o.split(',').find(|p| p.starts_with("grp:")).map(str::to_string))
            .unwrap_or_else(|| Keyboard::default().switch_option),
        repeat_delay: hypr::get_int("input:repeat_delay").unwrap_or_else(repeat_delay),
        repeat_rate: hypr::get_int("input:repeat_rate").unwrap_or_else(repeat_rate),
        numlock: hypr::get_int("input:numlock_by_default").map(|v| v != 0).unwrap_or(false),
        compose: String::new(),
    };
    Settings {
        monitors: hypr::monitors().iter().filter(|m| !m.disabled).map(monitor_from_live).collect(),
        workspaces: WorkspaceCfg::default(),
        appearance,
        keyboard,
        pointer: detect_pointer(),
        pointer_detected: true,
        ..Default::default()
    }
}

fn detect_pointer() -> Pointer {
    let d = Pointer::default();
    let b = |key: &str, def: bool| hypr::get_int(key).map(|v| v != 0).unwrap_or(def);
    Pointer {
        sensitivity: hypr::get_float("input:sensitivity").unwrap_or(d.sensitivity),
        accel_profile: hypr::get_str("input:accel_profile")
            .filter(|s| s == "flat" || s == "adaptive")
            .unwrap_or(d.accel_profile),
        left_handed: b("input:left_handed", d.left_handed),
        mouse_natural_scroll: b("input:natural_scroll", d.mouse_natural_scroll),
        mouse_scroll_factor: hypr::get_float("input:scroll_factor").unwrap_or(d.mouse_scroll_factor),
        touchpad_natural_scroll: b("input:touchpad:natural_scroll", d.touchpad_natural_scroll),
        tap_to_click: b("input:touchpad:tap-to-click", d.tap_to_click),
        tap_and_drag: b("input:touchpad:tap-and-drag", d.tap_and_drag),
        disable_while_typing: b("input:touchpad:disable_while_typing", d.disable_while_typing),
        touchpad_scroll_factor: hypr::get_float("input:touchpad:scroll_factor").unwrap_or(d.touchpad_scroll_factor),
        clickfinger: b("input:touchpad:clickfinger_behavior", d.clickfinger),
        follow_mouse: hypr::get_int("input:follow_mouse").unwrap_or(d.follow_mouse),
    }
}

/// Saved settings merged with the monitors that are connected right now.
/// True once the user has pressed Save at least once.
pub fn saved_exists() -> bool {
    json_path().is_file()
}

/// Name of a set of screens: their connector names, sorted, joined with "+".
pub fn profile_key(names: &[String]) -> String {
    let mut names: Vec<&str> = names.iter().map(String::as_str).collect();
    names.sort_unstable();
    names.dedup();
    names.join("+")
}

pub fn load() -> Settings {
    let saved: Option<Settings> = std::fs::read_to_string(json_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let Some(mut settings) = saved else {
        return detect();
    };
    let live = hypr::monitors();
    // This set of screens has its own saved layout: start from it.
    let key = profile_key(&live.iter().map(|m| m.name.clone()).collect::<Vec<_>>());
    if let Some(profile) = settings.display_profiles.get(&key) {
        settings.monitors = profile.clone();
    }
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
    // Older settings marked fixed screens one by one; the main screen is the one left switching.
    if !settings.workspaces.static_screens.is_empty() {
        let fixed = std::mem::take(&mut settings.workspaces.static_screens);
        if let Some(main) = settings.monitors.iter().find(|m| !fixed.contains(&m.name)) {
            settings.workspaces.primary_only = true;
            settings.workspaces.primary = main.name.clone();
        }
    }
    if !settings.pointer_detected {
        settings.pointer = detect_pointer();
        settings.pointer_detected = true;
    }
    settings
}

pub fn save(settings: &Settings) -> Result<(), String> {
    // Remember this layout for the screens connected right now.
    let mut settings = settings.clone();
    let connected = connected_names();
    if !connected.is_empty() {
        let layout: Vec<MonitorCfg> = settings.monitors.iter().filter(|m| connected.contains(&m.name)).cloned().collect();
        if !layout.is_empty() {
            settings.display_profiles.insert(profile_key(&connected), layout);
        }
    }
    let settings = &settings;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_key_ignores_order() {
        let a = profile_key(&["eDP-1".to_string(), "HDMI-A-1".to_string()]);
        let b = profile_key(&["HDMI-A-1".to_string(), "eDP-1".to_string()]);
        assert_eq!(a, b);
        assert_eq!(a, "HDMI-A-1+eDP-1");
    }
}
