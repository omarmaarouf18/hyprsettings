//! Renders settings to Lua, applies them live, and persists them to
//! `~/.config/hypr/hyprsettings.lua`, which `hyprland.lua` loads last.

use crate::hypr::{self, lua_str};
use crate::store::{home, Appearance, Keyboard, MonitorCfg, Pointer, Settings, Shortcuts, StartupApp};
use std::path::PathBuf;

const INCLUDE_BEGIN: &str = "-- >>> hyprsettings (managed by the HyprSettings app)";
const INCLUDE_END: &str = "-- <<< hyprsettings";
/// Blocks written by the earlier helper scripts (save-monitors / fix-monitors).
const LEGACY_MONITORS_BEGIN: &str = "-- >>> monitors";
const LEGACY_MONITORS_END: &str = "-- <<< monitors";

fn hypr_dir() -> PathBuf {
    home().join(".config/hypr")
}

pub fn settings_lua_path() -> PathBuf {
    hypr_dir().join("hyprsettings.lua")
}

pub fn monitor_lua(m: &MonitorCfg) -> String {
    if !m.enabled {
        return format!("hl.monitor({{ output = {}, disabled = true }})", lua_str(&m.name));
    }
    let mut extra = String::new();
    if !m.mirror.is_empty() && m.mirror != m.name {
        extra.push_str(&format!(", mirror = {}", lua_str(&m.mirror)));
    }
    if m.vrr >= 0 {
        extra.push_str(&format!(", vrr = {}", m.vrr));
    }
    format!(
        "hl.monitor({{ output = {}, mode = {}, position = \"{}x{}\", scale = {}, transform = {}{} }})",
        lua_str(&m.name),
        lua_str(&m.mode_string()),
        m.x,
        m.y,
        trim_float(m.scale),
        m.transform,
        extra
    )
}

pub fn appearance_lua(a: &Appearance) -> String {
    format!(
        "hl.config({{ general = {{ gaps_in = {}, gaps_out = {}, border_size = {} }}, decoration = {{ rounding = {}, \
         active_opacity = {}, inactive_opacity = {}, blur = {{ enabled = {}, size = {}, passes = {}, brightness = {}, \
         contrast = {}, vibrancy = {}, noise = {} }} }} }})",
        a.gaps_in,
        a.gaps_out,
        a.border_size,
        a.rounding,
        trim_float(a.active_opacity),
        trim_float(a.inactive_opacity),
        a.blur,
        a.blur_size,
        a.blur_passes,
        trim_float(a.blur_brightness),
        trim_float(a.blur_contrast),
        trim_float(a.blur_vibrancy),
        trim_float(a.blur_noise)
    )
}

pub fn keyboard_lua(k: &Keyboard) -> String {
    format!(
        "hl.config({{ input = {{ kb_layout = {}, kb_options = {}, repeat_delay = {}, repeat_rate = {}, numlock_by_default = {} }} }})",
        lua_str(k.layouts.trim()),
        lua_str(&[k.switch_option.as_str(), k.compose.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(",")),
        k.repeat_delay.clamp(100, 2000),
        k.repeat_rate.clamp(1, 100),
        k.numlock
    )
}

/// Bigger pointer and no motion; GTK's own accessibility settings go through gsettings.
pub fn accessibility_lua(a: &crate::store::Accessibility) -> Vec<String> {
    let size = a.cursor_size.clamp(16, 128);
    let mut out = vec![
        format!("hl.env(\"XCURSOR_SIZE\", \"{size}\")"),
        format!("hl.env(\"HYPRCURSOR_SIZE\", \"{size}\")"),
    ];
    if a.reduce_motion {
        out.push("hl.config({ animations = { enabled = false } })".into());
    }
    if a.zoom_keys {
        // GNOME's zoom keys: magnify the screen around the pointer.
        out.push(
            r#"hs_zoom = hs_zoom or 1
function hs_set_zoom(z)
  hs_zoom = math.max(1, math.min(z, 6))
  hl.config({ cursor = { zoom_factor = hs_zoom } })
end"#
                .to_string(),
        );
        for (keys, call) in [
            ("SUPER + ALT + 8", "hs_set_zoom(hs_zoom > 1 and 1 or 2)"),
            ("SUPER + ALT + equal", "hs_set_zoom(hs_zoom + 0.5)"),
            ("SUPER + ALT + minus", "hs_set_zoom(hs_zoom - 0.5)"),
        ] {
            out.push(unbind_lua(keys));
            out.push(format!("hl.bind({}, function() {call} end)", lua_str(keys)));
        }
    }
    // Screen reader on/off (Orca), like GNOME.
    out.push(unbind_lua("SUPER + ALT + S"));
    out.push(
        "hl.bind(\"SUPER + ALT + S\", hl.dsp.exec_cmd(\"pgrep -x orca >/dev/null && pkill -x orca || (command -v orca >/dev/null && orca --replace)\"))".into(),
    );
    out
}

pub fn pointer_lua(p: &Pointer) -> String {
    format!(
        "hl.config({{ input = {{ sensitivity = {}, accel_profile = {}, left_handed = {}, natural_scroll = {}, \
         scroll_factor = {}, follow_mouse = {}, touchpad = {{ natural_scroll = {}, tap_to_click = {}, \
         tap_and_drag = {}, disable_while_typing = {}, scroll_factor = {}, clickfinger_behavior = {} }} }} }})",
        trim_float(p.sensitivity.clamp(-1.0, 1.0)),
        lua_str(&p.accel_profile),
        p.left_handed,
        p.mouse_natural_scroll,
        trim_float(p.mouse_scroll_factor),
        p.follow_mouse,
        p.touchpad_natural_scroll,
        p.tap_to_click,
        p.tap_and_drag,
        p.disable_while_typing,
        trim_float(p.touchpad_scroll_factor),
        p.clickfinger
    )
}

/// Startup programs run once, when Hyprland starts (not on every reload).
pub fn startup_lua(apps: &[StartupApp]) -> Vec<String> {
    let enabled: Vec<&StartupApp> = apps.iter().filter(|a| a.enabled && !a.command.trim().is_empty()).collect();
    if enabled.is_empty() {
        return Vec::new();
    }
    let mut out = vec!["hl.on(\"hyprland.start\", function()".to_string()];
    for app in enabled {
        out.push(format!("  hl.exec_cmd({}) -- {}", lua_str(app.command.trim()), app.name.replace('\n', " ")));
    }
    out.push("end)".into());
    out
}

/// Splits "SUPER + SHIFT + Q" into (["SUPER", "SHIFT"], "Q").
pub fn split_keys(keys: &str) -> (Vec<String>, String) {
    let mut parts: Vec<String> = keys.split('+').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    let key = parts.pop().unwrap_or_default();
    (parts, key)
}

/// Every modifier order of a shortcut, since Hyprland matches unbinds by the exact text.
pub fn key_spellings(keys: &str) -> Vec<String> {
    let (mods, key) = split_keys(keys);
    let mut out = Vec::new();
    permute(&mods, &mut Vec::new(), &mut vec![false; mods.len()], &key, &mut out);
    if out.is_empty() {
        out.push(key);
    }
    out
}

fn permute(mods: &[String], cur: &mut Vec<String>, used: &mut Vec<bool>, key: &str, out: &mut Vec<String>) {
    if cur.len() == mods.len() {
        let mut parts = cur.clone();
        parts.push(key.to_string());
        let s = parts.join(" + ");
        if !out.contains(&s) {
            out.push(s);
        }
        return;
    }
    for i in 0..mods.len() {
        if !used[i] {
            used[i] = true;
            cur.push(mods[i].clone());
            permute(mods, cur, used, key, out);
            cur.pop();
            used[i] = false;
        }
    }
}

pub fn unbind_lua(keys: &str) -> String {
    let list: Vec<String> = key_spellings(keys).iter().map(|k| lua_str(k)).collect();
    format!("for _, k in ipairs({{ {} }}) do pcall(hl.unbind, k) end", list.join(", "))
}

pub fn custom_bind_lua(keys: &str, action: &str) -> String {
    format!(
        "{}\npcall(function() hl.bind({}, {}) end)",
        unbind_lua(keys),
        lua_str(keys.trim()),
        action
    )
}

pub fn shortcuts_lua(s: &Shortcuts) -> Vec<String> {
    let mut out: Vec<String> = s.disabled.iter().map(|k| unbind_lua(k)).collect();
    for c in &s.custom {
        out.push(format!("-- {}", c.label.replace('\n', " ")));
        out.push(custom_bind_lua(&c.keys, &c.action));
    }
    out
}

/// Workspace ranges per monitor, left to right: first monitor gets 1..n, the next n+1..2n.
/// The main screen: the chosen one when connected, otherwise the leftmost.
pub fn primary_screen(settings: &Settings) -> Option<String> {
    let w = &settings.workspaces;
    if settings.monitors.iter().any(|m| m.name == w.primary) {
        return Some(w.primary.clone());
    }
    settings.monitors.iter().min_by_key(|m| (m.x, m.y)).map(|m| m.name.clone())
}

/// Screens that keep a single fixed workspace: every screen but the main one, when
/// "main screen only" is on and more than one screen is connected.
pub fn static_screens(settings: &Settings) -> Vec<String> {
    if !settings.workspaces.primary_only || settings.monitors.len() < 2 {
        return Vec::new();
    }
    let main = primary_screen(settings).unwrap_or_default();
    settings.monitors.iter().filter(|m| m.name != main).map(|m| m.name.clone()).collect()
}

/// (screen, first, last) workspace numbers, left to right. With a fixed screen, the
/// switching screens share 1–9 (Super+1…9) and each fixed screen gets one number after them.
pub fn workspace_ranges(settings: &Settings) -> Vec<(String, u32, u32)> {
    let mut monitors: Vec<&MonitorCfg> = settings.monitors.iter().collect();
    monitors.sort_by_key(|m| (m.x, m.y));
    let fixed = static_screens(settings);
    let dynamic: Vec<&&MonitorCfg> = monitors.iter().filter(|m| !fixed.contains(&m.name)).collect();
    let mut n = settings.workspaces.per_monitor.max(1);
    if !fixed.is_empty() && !dynamic.is_empty() {
        let room = 10u32.saturating_sub(fixed.len() as u32) / dynamic.len() as u32;
        n = n.max(room.max(1));
    }
    let mut out: Vec<(String, u32, u32)> = dynamic
        .iter()
        .enumerate()
        .map(|(i, m)| (m.name.clone(), i as u32 * n + 1, (i as u32 + 1) * n))
        .collect();
    let first_fixed = dynamic.len() as u32 * n + 1;
    for (ws, m) in (first_fixed..).zip(monitors.iter().filter(|m| fixed.contains(&m.name))) {
        out.push((m.name.clone(), ws, ws));
    }
    out
}

pub fn workspaces_lua(settings: &Settings) -> Vec<String> {
    if !settings.workspaces.per_monitor_enabled {
        return Vec::new();
    }
    let mut out = Vec::new();
    let fixed = static_screens(settings);
    for (name, first, last) in workspace_ranges(settings) {
        // A fixed screen's workspace always exists, so the screen is never left empty.
        let persistent = if fixed.contains(&name) { ", persistent = true" } else { "" };
        for ws in first..=last {
            out.push(format!(
                "hl.workspace_rule({{ workspace = \"{ws}\", monitor = {}, default = {}{persistent} }})",
                lua_str(&name),
                ws == first
            ));
        }
    }
    out
}

/// GNOME-style workspace keys. Runs as Lua inside Hyprland so it decides with the live
/// state: you can reach one empty workspace after the last used one, never further, and a
/// fixed screen never switches. The functions are global so the bar can call them through
/// `hyprctl eval`.
pub fn dynamic_lua(settings: &Settings) -> Vec<String> {
    let w = &settings.workspaces;
    if !w.per_monitor_enabled || !w.dynamic {
        return Vec::new();
    }
    let primary = if w.primary_only { primary_screen(settings).unwrap_or_default() } else { String::new() };
    let fixed = static_screens(settings);
    // Highest number Super+N may reach on the switching screen(s).
    let max = if fixed.is_empty() { 10 } else { 10 - fixed.len() as u32 };
    let mut out = vec![
        format!("HS_PRIMARY = {}", lua_str(&primary)),
        format!("HS_MAX = {max}"),
        // Workspaces you can always reach, even empty (GNOME-like, with two to start).
        "HS_ALWAYS = 2".to_string(),
        r#"local function hs_fixed(mon)
  if HS_PRIMARY == "" or mon == nil then return false end
  local mons = hl.get_monitors() or {}
  if #mons < 2 then return false end
  for _, m in ipairs(mons) do
    if m.name == HS_PRIMARY then return mon.name ~= HS_PRIMARY end
  end
  return false
end
local function hs_last_used()
  local last = 0
  for _, ws in ipairs(hl.get_workspaces() or {}) do
    if ws.id and ws.id > 0 and ws.id <= HS_MAX and ws.windows > 0 and not hs_fixed(ws.monitor) then
      last = math.max(last, ws.id)
    end
  end
  return last
end
-- Highest workspace reachable now: 1 and 2 always, after that one past the last used.
local function hs_cap()
  return math.min(math.max(HS_ALWAYS, hs_last_used() + 1), HS_MAX)
end
function hs_workspace_go(n, take_window)
  n = math.max(1, math.min(n, hs_cap()))
  if take_window then
    hl.dispatch(hl.dsp.window.move({ workspace = n }))
  else
    hl.dispatch(hl.dsp.focus({ workspace = n }))
  end
end
function hs_workspace_step(dir, take_window)
  local ws = hl.get_active_workspace()
  if ws == nil or ws.id == nil or hs_fixed(ws.monitor) then return end
  local target = ws.id + dir
  if target < 1 or target > hs_cap() then return end
  -- Carrying the only window past the last used workspace would just shift it along.
  if take_window and ws.windows <= 1 and ws.id >= hs_last_used() and target > HS_ALWAYS then return end
  hs_workspace_go(ws.id + dir, take_window)
end"#
            .to_string(),
    ];
    let mut bind = |keys: &str, call: String| {
        out.push(unbind_lua(keys));
        out.push(format!("hl.bind({}, function() {call} end)", lua_str(keys)));
    };
    for (key, dir) in [("right", 1), ("left", -1)] {
        bind(&format!("SUPER + CTRL + {key}"), format!("hs_workspace_step({dir}, false)"));
        bind(&format!("SUPER + CTRL + SHIFT + {key}"), format!("hs_workspace_step({dir}, true)"));
    }
    // The mouse wheel with Super follows the same rules as Super+Ctrl+arrows.
    bind("SUPER + mouse_down", "hs_workspace_step(1, false)".to_string());
    bind("SUPER + mouse_up", "hs_workspace_step(-1, false)".to_string());
    for n in 1..=max.min(10) {
        let key = n % 10;
        bind(&format!("SUPER + {key}"), format!("hs_workspace_go({n}, false)"));
        bind(&format!("SUPER + SHIFT + {key}"), format!("hs_workspace_go({n}, true)"));
    }
    out
}

pub fn render(settings: &Settings) -> String {
    let mut out = vec![
        "-- Generated by HyprSettings. Edits here are overwritten on Save;".to_string(),
        "-- put hand-written config in hyprland.lua instead.".to_string(),
        String::new(),
        "-- Displays".to_string(),
    ];
    out.extend(settings.monitors.iter().map(monitor_lua));
    out.push(String::new());
    out.push("-- Workspaces".to_string());
    out.extend(workspaces_lua(settings));
    out.push(String::new());
    out.push("-- Appearance".to_string());
    out.push(appearance_lua(&settings.appearance));
    out.push(String::new());
    out.push("-- Keyboard".to_string());
    out.push(keyboard_lua(&settings.keyboard));
    out.push(String::new());
    out.push("-- Accessibility".to_string());
    out.extend(accessibility_lua(&settings.accessibility));
    out.push(String::new());
    out.push("-- Mouse and touchpad".to_string());
    out.push(pointer_lua(&settings.pointer));
    out.push(String::new());
    out.push("-- Workspace keys (GNOME-style)".to_string());
    out.extend(dynamic_lua(settings));
    out.push(String::new());
    out.push("-- Keyboard shortcuts".to_string());
    out.extend(shortcuts_lua(&settings.shortcuts));
    out.push(String::new());
    if crate::pages::asus::is_asus() {
        out.push("-- ASUS keys".to_string());
        out.extend(crate::pages::asus::keys_lua(settings.asus.keys));
        out.push(String::new());
    }
    out.push("-- Startup applications".to_string());
    out.extend(startup_lua(&settings.startup));
    out.push(String::new());
    out.join("\n")
}

fn remove_block(src: &mut String, begin: &str, end: &str) {
    while let Some(start) = src.find(begin) {
        let Some(rel_end) = src[start..].find(end) else { break };
        let mut stop = start + rel_end + end.len();
        if src[stop..].starts_with('\n') {
            stop += 1;
        }
        src.replace_range(start..stop, "");
    }
}

/// Makes `hyprland.lua` load our file last, and drops the old helper-script blocks.
fn ensure_include() -> Result<(), String> {
    let path = hypr_dir().join("hyprland.lua");
    let mut src = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    remove_block(&mut src, INCLUDE_BEGIN, INCLUDE_END);
    remove_block(&mut src, LEGACY_MONITORS_BEGIN, LEGACY_MONITORS_END);
    let file = settings_lua_path();
    let file = lua_str(&file.to_string_lossy());
    let user = lua_str(&hypr_dir().join("user.lua").to_string_lossy());
    let include = format!(
        "{INCLUDE_BEGIN}\n\
         local hyprsettings_file = {file}\n\
         local hyprsettings_ok, hyprsettings_err\n\
         if dofile then\n  hyprsettings_ok, hyprsettings_err = pcall(dofile, hyprsettings_file)\n\
         else\n  package.path = package.path .. \";\" .. hyprsettings_file:gsub(\"hyprsettings%.lua$\", \"?.lua\")\n  \
         package.loaded[\"hyprsettings\"] = nil\n  hyprsettings_ok, hyprsettings_err = pcall(require, \"hyprsettings\")\nend\n\
         if not hyprsettings_ok then\n  \
         pcall(hl.notification.create, {{ text = \"HyprSettings: \" .. tostring(hyprsettings_err), timeout = 8000, icon = \"error\" }})\nend\n\
         -- Your own changes: ~/.config/hypr/user.lua loads last, so it wins over everything above.\n\
         -- Nothing (HyprSettings, hd apply, updates) ever writes to it.\n\
         local user_file = {user}\n\
         if dofile then\n  local user_ok, user_err = pcall(dofile, user_file)\n  \
         if not user_ok and not tostring(user_err):find(\"No such file\", 1, true) then\n    \
         pcall(hl.notification.create, {{ text = \"user.lua: \" .. tostring(user_err), timeout = 8000, icon = \"error\" }})\n  end\nend\n\
         {INCLUDE_END}\n"
    );
    let new_src = format!("{}\n\n{include}", src.trim_end());
    if new_src != src {
        std::fs::write(&path, new_src).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// After an update the generated file can be older than this app (new keys, fixed binds).
/// Rewrites it from the saved settings when it differs, and applies the ASUS keys live.
/// Saved settings only: nothing the user hasn't pressed Save on gets written.
pub fn refresh_generated(settings: &Settings) {
    if !crate::store::saved_exists() {
        return;
    }
    let current = std::fs::read_to_string(settings_lua_path()).unwrap_or_default();
    if current == render(settings) {
        let _ = ensure_include(); // the include block itself can be newer (user.lua)
        return;
    }
    if write(settings).is_ok() && crate::pages::asus::is_asus() {
        for line in crate::pages::asus::keys_lua(settings.asus.keys) {
            let _ = hypr::eval(&line);
        }
    }
}

pub fn write(settings: &Settings) -> Result<(), String> {
    std::fs::create_dir_all(hypr_dir()).map_err(|e| e.to_string())?;
    std::fs::write(settings_lua_path(), render(settings)).map_err(|e| e.to_string())?;
    ensure_include()
}

pub fn apply_monitors(settings: &Settings) -> Result<(), String> {
    let connected = crate::store::connected_names();
    for m in settings.monitors.iter().filter(|m| connected.contains(&m.name)) {
        hypr::eval(&monitor_lua(m))?;
    }
    Ok(())
}

pub fn apply_workspaces(settings: &Settings) -> Result<(), String> {
    for line in workspaces_lua(settings) {
        hypr::eval(&line)?;
    }
    let dynamic = dynamic_lua(settings);
    if !dynamic.is_empty() {
        hypr::eval(&dynamic.join("\n"))?;
    }
    Ok(())
}

pub fn apply_appearance(settings: &Settings) -> Result<(), String> {
    hypr::eval(&appearance_lua(&settings.appearance))
}

pub fn apply_keyboard(settings: &Settings) -> Result<(), String> {
    hypr::eval(&keyboard_lua(&settings.keyboard))
}

pub fn apply_pointer(settings: &Settings) -> Result<(), String> {
    hypr::eval(&pointer_lua(&settings.pointer))
}

fn trim_float(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".into() } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_block_drops_every_copy() {
        let mut s = "a\n-- >>> monitors\nx\n-- <<< monitors\nb\n-- >>> monitors\ny\n-- <<< monitors\n".to_string();
        remove_block(&mut s, LEGACY_MONITORS_BEGIN, LEGACY_MONITORS_END);
        assert_eq!(s, "a\nb\n");
    }

    #[test]
    fn workspace_ranges_follow_left_to_right_order() {
        let mk = |name: &str, x| MonitorCfg {
            name: name.into(),
            description: String::new(),
            width: 1920,
            height: 1080,
            refresh: 60.0,
            x,
            y: 0,
            scale: 1.0,
            transform: 0,
            enabled: true,
            mirror: String::new(),
            vrr: -1,
            modes: vec![],
        };
        let mut s = Settings::default();
        s.monitors = vec![mk("eDP-1", 1920), mk("HDMI-A-1", 0)];
        let r = workspace_ranges(&s);
        assert_eq!(r[0], ("HDMI-A-1".into(), 1, 5));
        assert_eq!(r[1], ("eDP-1".into(), 6, 10));

        // GNOME-style: the non-main screen keeps one workspace, the main screen gets 1–9.
        s.workspaces.primary_only = true;
        s.workspaces.primary = "HDMI-A-1".into();
        let r = workspace_ranges(&s);
        assert_eq!(r, vec![("HDMI-A-1".into(), 1, 9), ("eDP-1".into(), 10, 10)]);
        assert!(workspaces_lua(&s).iter().any(|l| l.contains("\"10\"") && l.contains("persistent = true")));

        // Either screen can be the main one.
        s.workspaces.primary = "eDP-1".into();
        assert_eq!(workspace_ranges(&s), vec![("eDP-1".into(), 1, 9), ("HDMI-A-1".into(), 10, 10)]);
        let keys = dynamic_lua(&s).join("\n");
        assert!(keys.contains("HS_PRIMARY = \"eDP-1\""));
        assert!(keys.contains("HS_MAX = 9"));
        assert!(keys.contains("hl.bind(\"SUPER + 9\", function() hs_workspace_go(9, false) end)"));
        assert!(!keys.contains("\"SUPER + 0\""), "0 stays on the fixed screen's own bind");

        // Alone, the laptop switches normally again.
        s.monitors.retain(|m| m.name == "eDP-1");
        assert_eq!(workspace_ranges(&s), vec![("eDP-1".into(), 1, 5)]);
    }

    #[test]
    fn shortcut_spellings_cover_every_modifier_order() {
        let all = key_spellings("SUPER + SHIFT + Q");
        assert_eq!(all, vec!["SUPER + SHIFT + Q", "SHIFT + SUPER + Q"]);
        assert_eq!(key_spellings("Print"), vec!["Print"]);
        assert_eq!(key_spellings("SUPER + CTRL + ALT + T").len(), 6);
    }

    #[test]
    fn startup_runs_once_on_start() {
        let apps = vec![
            StartupApp { name: "Discord".into(), command: "discord --start-minimized".into(), enabled: true },
            StartupApp { name: "Off".into(), command: "x".into(), enabled: false },
        ];
        let lua = startup_lua(&apps).join("\n");
        assert!(lua.starts_with("hl.on(\"hyprland.start\""));
        assert!(lua.contains("hl.exec_cmd(\"discord --start-minimized\")"));
        assert!(!lua.contains("\"x\""));
        assert!(startup_lua(&apps[1..]).is_empty());
    }

    #[test]
    fn pointer_uses_lua_touchpad_names() {
        let lua = pointer_lua(&Pointer::default());
        // Lua config names use underscores (Hyprland maps tap-to-click to tap_to_click).
        assert!(lua.contains("tap_to_click = true") && !lua.contains("tap-to-click"));
        assert!(lua.contains("accel_profile = \"adaptive\""));
    }

    #[test]
    fn floats_render_compactly() {
        assert_eq!(trim_float(1.0), "1");
        assert_eq!(trim_float(1.25), "1.25");
        assert_eq!(trim_float(0.92), "0.92");
    }
}

#[cfg(test)]
mod write_tests {
    use super::*;

    #[test]
    fn write_appends_include_once_and_drops_legacy_blocks() {
        let dir = std::env::temp_dir().join(format!("hyprsettings-test-{}", std::process::id()));
        let hypr = dir.join(".config/hypr");
        std::fs::create_dir_all(&hypr).unwrap();
        std::fs::write(
            hypr.join("hyprland.lua"),
            "local mainMod = \"SUPER\"\n\n-- >>> monitors (fix-monitors)\nhl.monitor({ output = \"eDP-1\" })\n-- <<< monitors\n",
        )
        .unwrap();
        std::env::set_var("HOME", &dir);
        let settings = Settings::default();
        write(&settings).unwrap();
        write(&settings).unwrap();
        let src = std::fs::read_to_string(hypr.join("hyprland.lua")).unwrap();
        assert_eq!(src.matches(INCLUDE_BEGIN).count(), 1);
        assert!(!src.contains(LEGACY_MONITORS_BEGIN));
        assert!(src.starts_with("local mainMod"));
        assert!(hypr.join("hyprsettings.lua").exists());
        std::fs::remove_dir_all(&dir).ok();
    }
}

