//! What two or more screens show: one big desktop (join), the same picture (mirror), or only
//! one of them. Used by the Displays page and by `hyprsettings --display-mode` (Super+P).

use crate::store::{MonitorCfg, Settings};

#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    Join,
    Mirror,
    Only(String),
}

impl Mode {
    pub fn key(&self) -> String {
        match self {
            Mode::Join => "join".into(),
            Mode::Mirror => "mirror".into(),
            Mode::Only(name) => format!("only:{name}"),
        }
    }

    pub fn parse(text: &str) -> Option<Mode> {
        match text {
            "join" => Some(Mode::Join),
            "mirror" => Some(Mode::Mirror),
            _ => text.strip_prefix("only:").map(|n| Mode::Only(n.to_string())),
        }
    }
}

/// Built-in panels (eDP, LVDS, DSI) count as "laptop"; everything else as external.
pub fn is_laptop(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("edp") || n.starts_with("lvds") || n.starts_with("dsi")
}

pub fn label(mode: &Mode) -> String {
    match mode {
        Mode::Join => "Join displays".into(),
        Mode::Mirror => "Mirror".into(),
        Mode::Only(name) if is_laptop(name) => format!("Only the laptop screen ({name})"),
        Mode::Only(name) => format!("Only {name}"),
    }
}

/// Every mode that makes sense for these screens, in the Super+P order.
pub fn modes(monitors: &[MonitorCfg]) -> Vec<Mode> {
    if monitors.len() < 2 {
        return Vec::new();
    }
    let mut out = vec![Mode::Join, Mode::Mirror];
    let mut names: Vec<&MonitorCfg> = monitors.iter().collect();
    // External screens first, then the laptop.
    names.sort_by_key(|m| is_laptop(&m.name));
    out.extend(names.iter().map(|m| Mode::Only(m.name.clone())));
    out
}

pub fn current(monitors: &[MonitorCfg]) -> Mode {
    let on: Vec<&MonitorCfg> = monitors.iter().filter(|m| m.enabled).collect();
    if on.len() == 1 && monitors.len() > 1 {
        return Mode::Only(on[0].name.clone());
    }
    if on.iter().any(|m| !m.mirror.is_empty()) {
        return Mode::Mirror;
    }
    Mode::Join
}

/// The screen the others copy in mirror mode: the main screen when set, else external first.
fn main_screen(settings: &Settings) -> Option<String> {
    let wanted = &settings.workspaces.primary;
    if !wanted.is_empty() && settings.monitors.iter().any(|m| &m.name == wanted) {
        return Some(wanted.clone());
    }
    let mut names: Vec<&MonitorCfg> = settings.monitors.iter().collect();
    names.sort_by_key(|m| is_laptop(&m.name));
    names.first().map(|m| m.name.clone())
}

pub fn apply(settings: &mut Settings, mode: &Mode) {
    let main = main_screen(settings).unwrap_or_default();
    for m in &mut settings.monitors {
        match mode {
            Mode::Join => {
                m.enabled = true;
                m.mirror.clear();
            }
            Mode::Mirror => {
                m.enabled = true;
                m.mirror = if m.name == main { String::new() } else { main.clone() };
            }
            Mode::Only(name) => {
                m.enabled = &m.name == name;
                m.mirror.clear();
            }
        }
    }
}

pub fn next(settings: &Settings) -> Option<Mode> {
    let all = modes(&settings.monitors);
    if all.is_empty() {
        return None;
    }
    let now = current(&settings.monitors);
    let i = all.iter().position(|m| *m == now).map_or(0, |i| (i + 1) % all.len());
    Some(all[i].clone())
}

/// `hyprsettings --display-mode next|join|mirror|only:<name>`: applies it, saves it, says so.
pub fn run_cli(arg: &str) -> Result<String, String> {
    let mut settings = crate::store::load();
    let mode = if arg == "next" { next(&settings) } else { Mode::parse(arg) }
        .ok_or("needs two screens, or one of: next, join, mirror, only:<screen>")?;
    if let Mode::Only(name) = &mode {
        if !settings.monitors.iter().any(|m| &m.name == name) {
            return Err(format!("no screen called {name}"));
        }
    }
    apply(&mut settings, &mode);
    crate::store::save(&settings)?;
    crate::lua::write(&settings)?;
    crate::lua::apply_monitors(&settings)?;
    Ok(label(&mode))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(name: &str) -> MonitorCfg {
        MonitorCfg {
            name: name.into(),
            description: String::new(),
            width: 1920,
            height: 1080,
            refresh: 60.0,
            x: 0,
            y: 0,
            scale: 1.0,
            transform: 0,
            enabled: true,
            mirror: String::new(),
            vrr: -1,
            modes: vec![],
        }
    }

    #[test]
    fn cycles_join_mirror_external_laptop() {
        let mut s = Settings { monitors: vec![mon("eDP-1"), mon("HDMI-A-1")], ..Default::default() };
        let order: Vec<String> = modes(&s.monitors).iter().map(Mode::key).collect();
        assert_eq!(order, vec!["join", "mirror", "only:HDMI-A-1", "only:eDP-1"]);
        apply(&mut s, &Mode::Mirror);
        assert_eq!(current(&s.monitors), Mode::Mirror);
        assert_eq!(s.monitors[0].mirror, "HDMI-A-1");
        assert_eq!(next(&s), Some(Mode::Only("HDMI-A-1".into())));
        apply(&mut s, &Mode::Only("HDMI-A-1".into()));
        assert!(!s.monitors[0].enabled && s.monitors[1].enabled);
        apply(&mut s, &Mode::Join);
        assert!(s.monitors.iter().all(|m| m.enabled && m.mirror.is_empty()));
    }

    #[test]
    fn one_screen_has_no_modes() {
        assert!(modes(&[mon("eDP-1")]).is_empty());
    }
}
