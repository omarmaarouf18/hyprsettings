use super::{combo, group, on_selected, shell_int, status_row, Ctx, Dynamic};
use crate::cmd;
use adw::prelude::*;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Debug, Clone, Default)]
pub struct Battery {
    pub percent: u32,
    pub status: String,
    pub limit: Option<u32>,
    pub limit_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub battery: Option<Battery>,
    pub profiles: Vec<String>,
    pub profile: String,
    pub gpu_modes: Vec<String>,
    pub gpu_mode: String,
    pub gpu_pending: String,
}

fn read(path: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn battery() -> Option<Battery> {
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?;
    let bat = dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| read(&p.join("type")).as_deref() == Some("Battery"))
        .min()?;
    let limit_path = bat.join("charge_control_end_threshold");
    Some(Battery {
        percent: read(&bat.join("capacity")).and_then(|s| s.parse().ok()).unwrap_or(0),
        status: read(&bat.join("status")).unwrap_or_default(),
        limit: read(&limit_path).and_then(|s| s.parse().ok()),
        limit_path: limit_path.exists().then_some(limit_path),
    })
}

/// `powerprofilesctl list` prints "* balanced:" for the active one, "  performance:" for others.
pub fn parse_profiles(text: &str) -> (Vec<String>, String) {
    let mut all = Vec::new();
    let mut active = String::new();
    for line in text.lines() {
        let t = line.trim_end();
        if !t.ends_with(':') || t.starts_with("    ") {
            continue;
        }
        let is_active = t.trim_start().starts_with('*');
        let name = t.trim_start().trim_start_matches('*').trim().trim_end_matches(':').to_string();
        if name.is_empty() || name.contains(' ') {
            continue;
        }
        if is_active {
            active = name.clone();
        }
        all.push(name);
    }
    (all, active)
}

/// `supergfxctl -s` prints "[Integrated, Hybrid, AsusMuxDgpu]".
pub fn parse_gpu_modes(text: &str) -> Vec<String> {
    text.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn gather() -> State {
    let mut s = State { battery: battery(), ..Default::default() };
    if let Ok(out) = cmd::run_str("powerprofilesctl", &["list"]) {
        let (all, active) = parse_profiles(&out);
        s.profiles = all;
        s.profile = cmd::run_str("powerprofilesctl", &["get"]).map(|o| o.trim().to_string()).unwrap_or(active);
    }
    if let Ok(out) = cmd::run_str("supergfxctl", &["-s"]) {
        s.gpu_mode = cmd::run_str("supergfxctl", &["-g"]).unwrap_or_default().trim().to_string();
        s.gpu_modes = crate::gpu::offered_modes(&parse_gpu_modes(&out), &s.gpu_mode, crate::gpu::has_mux());
        s.gpu_pending = cmd::run_str("supergfxctl", &["-p"]).unwrap_or_default().trim().to_string();
    }
    s
}

fn profile_label(p: &str) -> &str {
    match p {
        "power-saver" => "Power Saver",
        "balanced" => "Balanced",
        "performance" => "Performance",
        other => other,
    }
}

pub fn gpu_label(m: &str) -> String {
    match m {
        "Integrated" => "Integrated".into(),
        "Hybrid" => "Hybrid".into(),
        "AsusMuxDgpu" => "NVIDIA only".into(),
        "Vfio" => "Virtual machines".into(),
        "AsusEgpu" => "External GPU".into(),
        other => other.to_string(),
    }
}

pub fn gpu_help(m: &str) -> &'static str {
    match m {
        "Integrated" => "Integrated graphics only",
        "Hybrid" => "Discrete GPU on demand",
        "AsusMuxDgpu" => "Discrete GPU only",
        "Vfio" => "Discrete GPU reserved for VMs",
        _ => "",
    }
}

fn set_charge_limit(limit: u32, path: Option<PathBuf>) -> Result<(), String> {
    let n = limit.to_string();
    if cmd::exists("asusctl")
        && (cmd::run_str("asusctl", &["battery", "limit", &n]).is_ok() || cmd::run_str("asusctl", &["-c", &n]).is_ok())
    {
        return Ok(());
    }
    let path = path.ok_or("this laptop has no charge limit")?;
    let script = format!("echo {n} > '{}'", path.display());
    cmd::run_str("pkexec", &["sh", "-c", &script]).map(|_| ())
}

fn build_groups(ctx: &Ctx, refresh: &Rc<dyn Fn()>, s: &State) -> Vec<adw::PreferencesGroup> {
    let mut groups = Vec::new();

    let bat = group("Battery", None);
    match &s.battery {
        Some(b) => {
            let status = match b.status.as_str() {
                "Charging" => "Charging",
                "Discharging" => "On battery",
                "Full" => "Fully charged",
                "Not charging" => "Plugged in, not charging",
                other => other,
            };
            let row = status_row(&format!("{}%", b.percent), status);
            let level = gtk::LevelBar::for_interval(0.0, 100.0);
            level.set_value(b.percent as f64);
            level.set_width_request(160);
            level.set_valign(gtk::Align::Center);
            row.add_suffix(&level);
            bat.add(&row);
            if b.limit.is_some() || cmd::exists("asusctl") {
                let current = b.limit.unwrap_or(100);
                let options = [("60", "60%"), ("80", "80%"), ("100", "100%")];
                let closest = [60u32, 80, 100].into_iter().min_by_key(|o| o.abs_diff(current)).unwrap_or(100);
                let limit = combo("Charge Limit", "", &options, &closest.to_string());
                let (ctx, path) = (ctx.clone(), b.limit_path.clone());
                on_selected(&limit, move |i| {
                    let value = [60u32, 80, 100][i];
                    let (ctx, path) = (ctx.clone(), path.clone());
                    cmd::bg(move || set_charge_limit(value, path), move |r| match r {
                        Ok(()) => ctx.toast(&format!("Battery charges up to {value}%")),
                        Err(e) => ctx.toast(&format!("Could not set the charge limit: {e}")),
                    });
                });
                bat.add(&limit);
            }
        }
        None => bat.add(&status_row("No battery", "")),
    }
    if ctx.shell.available() {
        bat.add(&shell_int(ctx, "Low Battery Warning (%)", "", &["battery", "warning_threshold"], 0, 50, 5, 15));
    }
    groups.push(bat);

    let mode = group("Power Mode", None);
    if s.profiles.is_empty() {
        mode.add(&status_row("Power Modes Unavailable", "Requires power-profiles-daemon or tuned-ppd"));
    } else {
        let labels: Vec<(&str, &str)> = s.profiles.iter().map(|p| (p.as_str(), profile_label(p))).collect();
        let row = combo("Mode", "", &labels, &s.profile);
        let profiles = s.profiles.clone();
        let current = s.profile.clone();
        let ctx = ctx.clone();
        on_selected(&row, move |i| {
            let p = profiles[i].clone();
            if p == current {
                return;
            }
            let ctx = ctx.clone();
            cmd::spawn("powerprofilesctl", &["set", &p], move |r| {
                if let Err(e) = r {
                    ctx.toast(&format!("Could not change power mode: {e}"));
                }
            });
        });
        mode.add(&row);
    }
    groups.push(mode);

    if !s.gpu_modes.is_empty() {
        let gpu = group("Graphics", None);
        let labels: Vec<String> = s.gpu_modes.iter().map(|m| gpu_label(m)).collect();
        let opts: Vec<(&str, &str)> = s.gpu_modes.iter().zip(&labels).map(|(m, l)| (m.as_str(), l.as_str())).collect();
        let row = combo("GPU Mode", gpu_help(&s.gpu_mode), &opts, &s.gpu_mode);
        if !s.gpu_pending.is_empty() && !s.gpu_pending.eq_ignore_ascii_case("none") {
            row.set_subtitle(match crate::gpu::parse_action(&s.gpu_pending) {
                crate::gpu::Action::Reboot => "Change waiting for a restart",
                _ => "Change waiting for you to log out",
            });
        }
        let modes = s.gpu_modes.clone();
        let current = s.gpu_mode.clone();
        let (ctx, refresh) = (ctx.clone(), refresh.clone());
        let row_c = row.clone();
        on_selected(&row, move |i| {
            let m = modes[i].clone();
            if m == current {
                return;
            }
            let dialog = adw::AlertDialog::new(
                Some("Change the GPU mode?"),
                Some("Save your work first. The change applies after logging out, or after a restart for NVIDIA only."),
            );
            dialog.add_response("cancel", "Cancel");
            dialog.add_response("ok", "Change");
            dialog.set_response_appearance("ok", adw::ResponseAppearance::Destructive);
            dialog.set_close_response("cancel");
            let (ctx, refresh) = (ctx.clone(), refresh.clone());
            let m2 = m.clone();
            let current_c = current.clone();
            dialog.connect_response(None, move |_, resp| {
                if resp != "ok" {
                    refresh();
                    return;
                }
                let (ctx, refresh) = (ctx.clone(), refresh.clone());
                let (cur, m2) = (current_c.clone(), m2.clone());
                gtk::glib::spawn_future_local(async move {
                    let r = gtk::gio::spawn_blocking(move || crate::gpu::set_mode(&m2, &cur))
                        .await
                        .unwrap_or_else(|_| Err("command crashed".into()));
                    match r {
                        Ok(action) => ctx.toast(match action {
                            crate::gpu::Action::Reboot => "Restart to finish changing the GPU mode",
                            crate::gpu::Action::Logout => "Log out to finish changing the GPU mode",
                            crate::gpu::Action::None => "GPU mode changed",
                        }),
                        Err(e) => ctx.toast(&format!("Could not change GPU mode: {e}")),
                    }
                    refresh();
                });
            });
            dialog.present(Some(&row_c));
        });
        gpu.add(&row);
        groups.push(gpu);
    }
    groups
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let dynamic = Dynamic::new();
    let refresh: super::Slot = Rc::default();
    let f: Rc<dyn Fn()> = {
        let (ctx, dynamic, refresh) = (ctx.clone(), dynamic.clone(), refresh.clone());
        Rc::new(move || {
            if !dynamic.begin() {
                return;
            }
            let (ctx, dynamic, refresh) = (ctx.clone(), dynamic.clone(), refresh.clone());
            cmd::bg(gather, move |state| {
                let r = refresh.borrow().clone().unwrap_or_else(|| Rc::new(|| {}));
                dynamic.replace(build_groups(&ctx, &r, &state));
                if dynamic.finish() {
                    r();
                }
            });
        })
    };
    *refresh.borrow_mut() = Some(f.clone());
    dynamic.auto_refresh(30, f);
    dynamic.page.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_mark_the_active_one() {
        let text = "  performance:\n    CpuDriver:\tamd_pstate\n    Degraded:   no\n\n* balanced:\n    CpuDriver:\tamd_pstate\n\n  power-saver:\n    CpuDriver:\tamd_pstate\n";
        let (all, active) = parse_profiles(text);
        assert_eq!(all, vec!["performance", "balanced", "power-saver"]);
        assert_eq!(active, "balanced");
    }

    #[test]
    fn gpu_modes_parse_from_brackets() {
        assert_eq!(parse_gpu_modes("[Integrated, Hybrid, AsusMuxDgpu]\n"), vec!["Integrated", "Hybrid", "AsusMuxDgpu"]);
    }
}
