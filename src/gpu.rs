//! Graphics Mode window: the GPU tile in the control center runs `hyprsettings --gpu-dialog`.
//! It lists the modes supergfxd supports, switches with `supergfxctl -m`, and then offers the
//! restart or log out the change needs. Power → Graphics has the same setting as a combo row.

use crate::cmd;
use crate::pages::power::{gpu_help, gpu_label, parse_gpu_modes};
use adw::prelude::*;

pub const APP_ID: &str = "io.github.omarmaarouf18.HyprSettings.Gpu";

/// What supergfxd needs before a mode change takes effect.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Action {
    None,
    Logout,
    Reboot,
}

/// Reads the action from `supergfxctl -m` or `supergfxctl -p` output.
pub fn parse_action(text: &str) -> Action {
    let t = text.to_ascii_lowercase();
    if t.contains("reboot") || t.contains("restart") {
        Action::Reboot
    } else if t.contains("logout") || t.contains("log out") {
        Action::Logout
    } else {
        Action::None
    }
}

/// MUX switch in the firmware (0 = NVIDIA only, 1 = hybrid). Newer kernels expose it through
/// asus-armoury, older ones through asus-nb-wmi.
const MUX_PATHS: &[&str] = &[
    "/sys/class/firmware-attributes/asus-armoury/attributes/gpu_mux_mode/current_value",
    "/sys/devices/platform/asus-nb-wmi/gpu_mux_mode",
];

pub fn has_mux() -> bool {
    mux_path().is_some()
}

fn mux_path() -> Option<&'static str> {
    MUX_PATHS.iter().copied().find(|p| std::path::Path::new(p).exists())
}

/// The modes to offer. With the MUX on NVIDIA only, supergfxd reports just that mode, but the
/// switch back to Hybrid is still there.
pub fn offered_modes(supported: &[String], current: &str, has_mux: bool) -> Vec<String> {
    let mut modes: Vec<String> = supported
        .iter()
        .filter(|m| m.as_str() != "Vfio" && m.as_str() != "NvidiaNoModeset")
        .cloned()
        .collect();
    let muxed = current == "AsusMuxDgpu" || modes.iter().any(|m| m == "AsusMuxDgpu");
    if muxed || has_mux {
        for m in ["Hybrid", "AsusMuxDgpu"] {
            if !modes.iter().any(|x| x == m) {
                modes.push(m.to_string());
            }
        }
    }
    // With the MUX on NVIDIA only, Integrated needs Hybrid first.
    if current == "AsusMuxDgpu" {
        modes.retain(|m| m != "Integrated");
    }
    let order = |m: &String| ["Integrated", "Hybrid", "AsusMuxDgpu", "AsusEgpu"].iter().position(|x| x == m).unwrap_or(9);
    modes.sort_by_key(order);
    modes
}

/// Switches the mode (blocking). supergfxctl first; if it refuses a MUX change, the firmware
/// switch is set directly (asks for the password) and supergfxd's saved mode follows it.
pub fn set_mode(mode: &str, current: &str) -> Result<Action, String> {
    match cmd::run_str("supergfxctl", &["-m", mode]) {
        Ok(out) => Ok(parse_action(&out)),
        Err(e) => {
            let mux_change = (mode == "AsusMuxDgpu") != (current == "AsusMuxDgpu");
            let Some(path) = mux_path().filter(|_| mux_change) else {
                return Err(e);
            };
            let value = if mode == "AsusMuxDgpu" { "0" } else { "1" };
            let script = format!(
                "echo {value} > '{path}' && sed -i 's/\\(\"mode\": *\"\\)[A-Za-z]*\"/\\1{mode}\"/' /etc/supergfxd.conf"
            );
            cmd::run_str("pkexec", &["sh", "-c", &script]).map(|_| Action::Reboot).map_err(|e2| format!("{e}\n{e2}"))
        }
    }
}

fn icon(mode: &str) -> &'static str {
    match mode {
        "Integrated" => "battery-full-symbolic",
        "Hybrid" => "power-profile-balanced-symbolic",
        "AsusMuxDgpu" => "power-profile-performance-symbolic",
        "AsusEgpu" => "video-display-symbolic",
        _ => "applications-system-symbolic",
    }
}

fn card(mode: &str, current: bool) -> gtk::Button {
    let image = gtk::Image::from_icon_name(icon(mode));
    image.set_pixel_size(40);
    let title = gtk::Label::new(Some(&gpu_label(mode)));
    title.add_css_class("heading");
    let sub = gtk::Label::new(Some(if current { "Current" } else { gpu_help(mode) }));
    sub.add_css_class("dim-label");
    sub.add_css_class("caption");
    sub.set_wrap(true);
    sub.set_justify(gtk::Justification::Center);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&image);
    content.append(&title);
    content.append(&sub);
    content.set_margin_top(14);
    content.set_margin_bottom(14);
    content.set_margin_start(8);
    content.set_margin_end(8);
    let button = gtk::Button::new();
    button.set_child(Some(&content));
    button.set_hexpand(true);
    button.add_css_class("card");
    if current {
        button.add_css_class("suggested-action");
    } else {
        button.add_css_class("flat");
    }
    button
}

fn finish_now(action: Action) {
    match action {
        Action::Reboot => {
            let _ = cmd::run_str("systemctl", &["reboot"]);
        }
        Action::Logout => {
            let id = std::env::var("XDG_SESSION_ID").unwrap_or_default();
            if id.is_empty() || cmd::run_str("loginctl", &["terminate-session", &id]).is_err() {
                let _ = cmd::run_str("hyprctl", &["eval", "hl.dispatch(hl.dsp.exit())"]);
            }
        }
        Action::None => {}
    }
}

/// Swaps the window body for "restart to finish" with Restart Now / Later.
fn show_finish(window: &adw::ApplicationWindow, body: &gtk::Box, mode: &str, action: Action) {
    while let Some(child) = body.first_child() {
        body.remove(&child);
    }
    let (heading, verb) = match action {
        Action::Reboot => ("Restart to finish", "Restart Now"),
        _ => ("Log out to finish", "Log Out"),
    };
    let status = adw::StatusPage::builder()
        .icon_name(icon(mode))
        .title(heading)
        .description(format!("{} starts after you {}. Save your work first.", gpu_label(mode), if action == Action::Reboot { "restart" } else { "log out" }))
        .build();
    status.add_css_class("compact");
    let now = gtk::Button::with_label(verb);
    now.add_css_class("pill");
    now.add_css_class("destructive-action");
    let later = gtk::Button::with_label("Later");
    later.add_css_class("pill");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_halign(gtk::Align::Center);
    row.append(&later);
    row.append(&now);
    {
        let window = window.clone();
        later.connect_clicked(move |_| window.close());
    }
    now.connect_clicked(move |_| finish_now(action));
    body.append(&status);
    body.append(&row);
}

fn build(app: &adw::Application) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Graphics Mode")
        .default_width(520)
        .resizable(false)
        .build();

    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    body.set_margin_top(12);
    body.set_margin_bottom(24);
    body.set_margin_start(24);
    body.set_margin_end(24);

    let title = gtk::Label::new(Some("Graphics Mode"));
    title.add_css_class("title-2");
    body.append(&title);

    let modes = cmd::run_str("supergfxctl", &["-s"]).map(|o| parse_gpu_modes(&o)).unwrap_or_default();
    let current = cmd::run_str("supergfxctl", &["-g"]).unwrap_or_default().trim().to_string();
    let pending = cmd::run_str("supergfxctl", &["-p"]).unwrap_or_default();

    if modes.is_empty() {
        let status = adw::StatusPage::builder()
            .icon_name("dialog-warning-symbolic")
            .title("Graphics switching unavailable")
            .description("supergfxd is not running.")
            .build();
        status.add_css_class("compact");
        body.append(&status);
    } else {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.set_homogeneous(true);
        let error = gtk::Label::new(None);
        error.add_css_class("error");
        error.set_wrap(true);
        error.set_visible(false);
        for mode in offered_modes(&modes, &current, mux_path().is_some()).iter() {
            let is_current = *mode == current;
            let button = card(mode, is_current);
            if !is_current {
                let current = current.clone();
                let (window, body, error, mode) = (window.clone(), body.clone(), error.clone(), mode.clone());
                button.connect_clicked(move |b| {
                    b.set_sensitive(false);
                    let (window, body, error, mode, current) =
                        (window.clone(), body.clone(), error.clone(), mode.clone(), current.clone());
                    let b = b.clone();
                    let (arg, cur) = (mode.clone(), current.clone());
                    gtk::glib::spawn_future_local(async move {
                        let r = gtk::gio::spawn_blocking(move || set_mode(&arg, &cur))
                            .await
                            .unwrap_or_else(|_| Err("command crashed".into()));
                        match r {
                        Ok(Action::None) => window.close(),
                        Ok(action) => show_finish(&window, &body, &mode, action),
                        Err(e) => {
                            b.set_sensitive(true);
                            error.set_label(e.trim());
                            error.set_visible(true);
                        }
                        }
                    });
                });
            }
            row.append(&button);
        }
        body.append(&row);
        body.append(&error);

        let waiting = parse_action(&pending);
        if waiting != Action::None {
            let note = gtk::Label::new(Some(if waiting == Action::Reboot {
                "A mode change is waiting for a restart."
            } else {
                "A mode change is waiting for you to log out."
            }));
            note.add_css_class("dim-label");
            body.append(&note);
        }
    }

    let view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_title(false);
    view.add_top_bar(&header);
    view.set_content(Some(&body));
    window.set_content(Some(&view));

    let keys = gtk::EventControllerKey::new();
    {
        let window = window.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape {
                window.close();
                return gtk::glib::Propagation::Stop;
            }
            gtk::glib::Propagation::Proceed
        });
    }
    window.add_controller(keys);
    window.present();
}

pub fn run() -> gtk::glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(build);
    app.run_with_args(&["hyprsettings"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hybrid_offered_from_nvidia_only() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(offered_modes(&s(&["AsusMuxDgpu"]), "AsusMuxDgpu", true), s(&["Hybrid", "AsusMuxDgpu"]));
        assert_eq!(offered_modes(&s(&["Integrated", "Hybrid", "AsusMuxDgpu"]), "Hybrid", true), s(&["Integrated", "Hybrid", "AsusMuxDgpu"]));
        assert_eq!(offered_modes(&s(&["Integrated", "Hybrid"]), "Hybrid", false), s(&["Integrated", "Hybrid"]));
    }

    #[test]
    fn actions_from_supergfxctl_output() {
        assert_eq!(parse_action("Graphics mode changed to AsusMuxDgpu. Required user action is: Reboot"), Action::Reboot);
        assert_eq!(parse_action("Required user action is: Logout"), Action::Logout);
        assert_eq!(parse_action("Graphics mode changed to Hybrid. Required user action is: Nothing"), Action::None);
        assert_eq!(parse_action("No action required"), Action::None);
    }
}
