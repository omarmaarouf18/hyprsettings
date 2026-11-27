use super::{ask_text, button_row, group, status_row, text_button, Ctx, Dynamic};
use crate::{cmd, hypr, noctalia};
use adw::prelude::*;
use std::process::Command;
use std::rc::Rc;

#[derive(Debug, Clone, Default)]
pub struct Info {
    pub hostname: String,
    pub os: String,
    pub kernel: String,
    pub cpu: String,
    pub memory: String,
    pub gpus: Vec<String>,
    pub disk: String,
    pub hyprland: String,
    pub noctalia: String,
}

pub fn os_name(os_release: &str) -> String {
    os_release
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_else(|| "Linux".into())
}

pub fn cpu_name(cpuinfo: &str) -> String {
    let name = cpuinfo
        .lines()
        .find_map(|l| l.strip_prefix("model name").and_then(|r| r.split_once(':')).map(|(_, v)| v.trim().to_string()))
        .unwrap_or_default();
    let threads = cpuinfo.lines().filter(|l| l.starts_with("processor")).count();
    if threads > 0 {
        format!("{name} × {threads}")
    } else {
        name
    }
}

pub fn memory(meminfo: &str) -> String {
    let kb: f64 = meminfo
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))
        .and_then(|v| v.split_whitespace().next()?.parse().ok())
        .unwrap_or(0.0);
    format!("{:.1} GB", kb / 1024.0 / 1024.0)
}

/// `lspci` lines for display controllers, trimmed to the product name.
pub fn gpus(lspci: &str) -> Vec<String> {
    lspci
        .lines()
        .filter(|l| l.contains("VGA compatible controller") || l.contains("3D controller") || l.contains("Display controller"))
        .filter_map(|l| l.splitn(3, ':').nth(2).map(|s| s.trim().to_string()))
        .map(|s| s.split(" (rev").next().unwrap_or(&s).to_string())
        .collect()
}

fn gather() -> Info {
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
    let disk = cmd::run_str("df", &["-h", "--output=used,size", "/"])
        .ok()
        .and_then(|o| {
            let line = o.lines().nth(1)?.to_string();
            let mut it = line.split_whitespace();
            Some(format!("{} used of {}", it.next()?, it.next()?))
        })
        .unwrap_or_default();
    let hyprland = cmd::run_str("hyprctl", &["version", "-j"])
        .ok()
        .and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok())
        .and_then(|v| v.get("tag").or_else(|| v.get("version")).and_then(|t| t.as_str().map(str::to_string)))
        .unwrap_or_default();
    Info {
        hostname: cmd::run_str("hostnamectl", &["hostname"])
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| read("/etc/hostname").trim().to_string()),
        os: os_name(&read("/etc/os-release")),
        kernel: cmd::run_str("uname", &["-r"]).unwrap_or_default().trim().to_string(),
        cpu: cpu_name(&read("/proc/cpuinfo")),
        memory: memory(&read("/proc/meminfo")),
        gpus: gpus(&cmd::run_str("lspci", &[]).unwrap_or_default()),
        disk,
        hyprland,
        noctalia: cmd::run_str(&noctalia::bin(), &["--version"]).unwrap_or_default().trim().to_string(),
    }
}

/// Counts packages waiting for an update (dnf exits 100 when there are some).
fn count_updates() -> (Option<usize>, Option<usize>) {
    let dnf = Command::new("dnf")
        .args(["check-update", "-q", "--refresh"])
        .env("LC_ALL", "C")
        .output()
        .ok()
        .and_then(|o| match o.status.code() {
            Some(0) => Some(0),
            Some(100) => Some(
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter(|l| l.split_whitespace().count() >= 3 && !l.starts_with("Obsoleting") && l.contains('.'))
                    .count(),
            ),
            _ => None,
        });
    let flatpak = if cmd::exists("flatpak") {
        cmd::run_str("flatpak", &["remote-ls", "--updates", "--columns=application"])
            .ok()
            .map(|o| o.lines().filter(|l| !l.trim().is_empty()).count())
    } else {
        None
    };
    (dnf, flatpak)
}

/// Opens a terminal that runs the safe updater (or dnf) and waits for Enter.
fn run_update_in_terminal() -> Result<(), String> {
    let upgrader = crate::store::home().join(".local/bin/hypr-upgrade");
    let mut script = if upgrader.is_file() { upgrader.to_string_lossy().to_string() } else { "sudo dnf upgrade --refresh".into() };
    if cmd::exists("flatpak") {
        script.push_str("; flatpak update -y");
    }
    script.push_str("; echo; read -rp 'Done. Press Enter to close… '");
    let terms: &[(&str, &[&str])] = &[
        ("kitty", &["--title", "System update", "--", "bash", "-lc"]),
        ("foot", &["--title=System update", "bash", "-lc"]),
        ("ghostty", &["-e", "bash", "-lc"]),
        ("alacritty", &["--title", "System update", "-e", "bash", "-lc"]),
        ("wezterm", &["start", "--", "bash", "-lc"]),
        ("gnome-terminal", &["--", "bash", "-lc"]),
        ("konsole", &["-e", "bash", "-lc"]),
        ("xterm", &["-e", "bash", "-lc"]),
    ];
    let (term, args) = terms.iter().find(|(t, _)| cmd::exists(t)).ok_or("no terminal app found")?;
    let mut all: Vec<&str> = args.to_vec();
    all.push(&script);
    cmd::launch(term, &all)
}

fn info_row(title: &str, value: &str) -> adw::ActionRow {
    let row = status_row(title, value);
    row.add_css_class("property");
    row.set_subtitle_selectable(true);
    row
}

fn build_groups(ctx: &Ctx, refresh: &Rc<dyn Fn()>, i: &Info) -> Vec<adw::PreferencesGroup> {
    let device = group("This computer", None);
    let (name_row, rename) = button_row("Device name", &i.hostname, "Rename…");
    name_row.add_css_class("property");
    {
        let (ctx, refresh, current) = (ctx.clone(), refresh.clone(), i.hostname.clone());
        rename.connect_clicked(move |b| {
            let (ctx, refresh) = (ctx.clone(), refresh.clone());
            ask_text(b, "Rename this computer", "Shown to other devices on the network and over Bluetooth", &current, "Rename", move |name| {
                let (ctx, refresh) = (ctx.clone(), refresh.clone());
                cmd::spawn("hostnamectl", &["set-hostname", &name], move |r| {
                    if let Err(e) = r {
                        ctx.toast(&format!("Could not rename: {e}"));
                    }
                    refresh();
                });
            });
        });
    }
    device.add(&name_row);
    device.add(&info_row("System", &i.os));
    device.add(&info_row("Processor", &i.cpu));
    device.add(&info_row("Memory", &i.memory));
    for (n, gpu) in i.gpus.iter().enumerate() {
        device.add(&info_row(if n == 0 { "Graphics" } else { "" }, gpu));
    }
    device.add(&info_row("Disk", &i.disk));

    let software = group("Software", None);
    software.add(&info_row("Kernel", &i.kernel));
    software.add(&info_row("Hyprland", if i.hyprland.is_empty() { "—" } else { &i.hyprland }));
    software.add(&info_row("Noctalia", if i.noctalia.is_empty() { "—" } else { &i.noctalia }));

    let updates = group("Updates", Some("Updates run in a terminal so you can type your password. Hyprland is checked after updating and rolled back if it breaks."));
    let status = status_row("Check for updates", "Looks for system and Flatpak updates");
    let check = text_button("Check");
    status.add_suffix(&check);
    {
        let status = status.clone();
        check.connect_clicked(move |b| {
            b.set_sensitive(false);
            status.set_subtitle("Checking…");
            let (status, b) = (status.clone(), b.clone());
            cmd::bg(count_updates, move |(dnf, flatpak)| {
                b.set_sensitive(true);
                let text = match (dnf, flatpak) {
                    (None, None) => "Could not check for updates".to_string(),
                    (d, f) => {
                        let total = d.unwrap_or(0) + f.unwrap_or(0);
                        if total == 0 {
                            "Everything is up to date".into()
                        } else {
                            format!("{total} update{} available", if total == 1 { "" } else { "s" })
                        }
                    }
                };
                status.set_title(&text);
                status.set_subtitle("");
            });
        });
    }
    updates.add(&status);
    let (run_row, run) = button_row("Update now", "Installs everything safely", "Update");
    run.add_css_class("suggested-action");
    {
        let ctx = ctx.clone();
        run.connect_clicked(move |_| {
            if let Err(e) = run_update_in_terminal() {
                ctx.toast(&format!("Could not start the update: {e}"));
            }
        });
    }
    updates.add(&run_row);

    let advanced = group("Advanced", None);
    let (row, open) = button_row("All desktop shell settings", "Noctalia's full settings window, for rarely used options", "Open");
    {
        let ctx = ctx.clone();
        open.connect_clicked(move |_| {
            let ctx = ctx.clone();
            noctalia::msg_async(&["settings-open"], move |r| {
                if let Err(e) = r {
                    ctx.toast(&format!("Could not open: {e}"));
                }
            });
        });
    }
    advanced.add(&row);
    let (row, reload) = button_row("Reload Hyprland", "Re-reads hyprland.lua and the settings saved here", "Reload");
    {
        let ctx = ctx.clone();
        reload.connect_clicked(move |_| match hypr::reload() {
            Ok(()) => ctx.toast("Hyprland reloaded"),
            Err(e) => ctx.toast(&format!("Reload failed: {e}")),
        });
    }
    advanced.add(&row);
    advanced.add(&info_row("Hyprland settings file", &crate::lua::settings_lua_path().to_string_lossy()));
    advanced.add(&info_row("Shell settings file", &noctalia::settings_path().to_string_lossy()));

    vec![device, software, updates, advanced]
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let dynamic = Dynamic::new();
    let refresh: super::Slot = Rc::default();
    let loaded = Rc::new(std::cell::Cell::new(false));
    let f: Rc<dyn Fn()> = {
        let (ctx, dynamic, refresh, loaded) = (ctx.clone(), dynamic.clone(), refresh.clone(), loaded.clone());
        Rc::new(move || {
            if !dynamic.begin() {
                return;
            }
            let (ctx, dynamic, refresh, loaded) = (ctx.clone(), dynamic.clone(), refresh.clone(), loaded.clone());
            cmd::bg(gather, move |info| {
                let r = refresh.borrow().clone().unwrap_or_else(|| Rc::new(|| {}));
                dynamic.replace(build_groups(&ctx, &r, &info));
                loaded.set(true);
                if dynamic.finish() {
                    r();
                }
            });
        })
    };
    *refresh.borrow_mut() = Some(f.clone());
    // Load once when shown; the info rarely changes.
    {
        let (f, loaded) = (f.clone(), loaded.clone());
        dynamic.page.connect_map(move |_| {
            if !loaded.get() {
                f();
            }
        });
    }
    dynamic.page.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_info_parses() {
        assert_eq!(os_name("NAME=Fedora\nPRETTY_NAME=\"Fedora Linux 43 (Forty Three)\"\n"), "Fedora Linux 43 (Forty Three)");
        let cpu = "processor\t: 0\nmodel name\t: AMD Ryzen 9 7940HS\nprocessor\t: 1\nmodel name\t: AMD Ryzen 9 7940HS\n";
        assert_eq!(cpu_name(cpu), "AMD Ryzen 9 7940HS × 2");
        assert_eq!(memory("MemTotal:       32617644 kB\n"), "31.1 GB");
        let lspci = "01:00.0 VGA compatible controller: NVIDIA Corporation AD106M [GeForce RTX 4070 Max-Q / Mobile] (rev a1)\n65:00.0 Display controller: Advanced Micro Devices, Inc. [AMD/ATI] Phoenix1 (rev c4)\n00:14.0 USB controller: x\n";
        assert_eq!(gpus(lspci), vec!["NVIDIA Corporation AD106M [GeForce RTX 4070 Max-Q / Mobile]", "Advanced Micro Devices, Inc. [AMD/ATI] Phoenix1"]);
    }
}
