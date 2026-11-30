use super::{ask_text, button_row, group, icon_button, status_row, text_button, Ctx, Dynamic};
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
    cmd::run_in_terminal("System update", &script)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub status: String,
    pub title: String,
    pub detail: String,
    pub fix: String,
}

/// Lines of `hypr-doctor --tsv`: status, area, title, detail, fix.
pub fn parse_checks(text: &str) -> Vec<Check> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let status = *f.first()?;
            if !matches!(status, "ok" | "warn" | "fail") {
                return None;
            }
            Some(Check {
                status: status.to_string(),
                title: f.get(2).unwrap_or(&"").to_string(),
                detail: f.get(3).unwrap_or(&"").to_string(),
                fix: f.get(4).unwrap_or(&"").to_string(),
            })
        })
        .collect()
}

fn doctor_path() -> Option<std::path::PathBuf> {
    let local = crate::store::home().join(".local/bin/hypr-doctor");
    if local.is_file() {
        return Some(local);
    }
    let beside = std::env::current_exe().ok()?.parent()?.join("hypr-doctor");
    beside.is_file().then_some(beside)
}

fn health_group(ctx: &Ctx) -> adw::PreferencesGroup {
    let g = group("System health", Some("Checks Hyprland, the desktop shell, login, sound, network, drivers and services."));
    let run = text_button("Check Now");
    g.set_header_suffix(Some(&run));
    let summary = status_row("Not checked yet", "Takes a few seconds");
    g.add(&summary);
    let rows: Rc<std::cell::RefCell<Vec<gtk::Widget>>> = Rc::default();
    let ctx = ctx.clone();
    let g2 = g.clone();
    run.connect_clicked(move |b| {
        let Some(path) = doctor_path() else {
            summary.set_title("Health check not installed");
            summary.set_subtitle("Run ./install.sh from the hyprsettings folder again");
            return;
        };
        b.set_sensitive(false);
        summary.set_title("Checking…");
        summary.set_subtitle("");
        let (b, summary, rows, g, ctx) = (b.clone(), summary.clone(), rows.clone(), g2.clone(), ctx.clone());
        let p = path.to_string_lossy().to_string();
        cmd::spawn(&p, &["--tsv"], move |res| {
            b.set_sensitive(true);
            for w in rows.borrow_mut().drain(..) {
                g.remove(&w);
            }
            let checks = parse_checks(&res.unwrap_or_default());
            let bad: Vec<&Check> = checks.iter().filter(|c| c.status != "ok").collect();
            let fails = bad.iter().filter(|c| c.status == "fail").count();
            summary.set_title(&if bad.is_empty() {
                format!("Everything looks good — {} checks passed", checks.len())
            } else {
                format!("{} broken, {} to improve", fails, bad.len() - fails)
            });
            summary.set_subtitle(&format!("{} of {} checks passed", checks.len() - bad.len(), checks.len()));
            // Broken first, then the rest.
            let mut sorted = bad.clone();
            sorted.sort_by_key(|c| c.status != "fail");
            for c in sorted {
                let row = adw::ActionRow::new();
                row.set_use_markup(false);
                row.set_title(&c.title);
                let sub = match (c.detail.is_empty(), c.fix.is_empty()) {
                    (false, false) => format!("{}\nFix: {}", c.detail, c.fix),
                    (true, false) => format!("Fix: {}", c.fix),
                    (false, true) => c.detail.clone(),
                    _ => String::new(),
                };
                row.set_subtitle(&sub);
                row.set_subtitle_selectable(true);
                let icon = gtk::Image::from_icon_name(if c.status == "fail" { "dialog-error-symbolic" } else { "dialog-warning-symbolic" });
                icon.add_css_class(if c.status == "fail" { "error" } else { "warning" });
                row.add_prefix(&icon);
                if c.title.contains("password prompt") && ctx.shell.available() {
                    let fix = text_button("Turn On");
                    fix.add_css_class("suggested-action");
                    let (ctx, row_c) = (ctx.clone(), row.clone());
                    fix.connect_clicked(move |btn| {
                        ctx.shell.set(&["shell", "polkit_agent"], true);
                        ctx.shell.flush();
                        btn.set_sensitive(false);
                        row_c.set_subtitle("Turned on. Password prompts now come from the desktop shell.");
                    });
                    row.add_suffix(&fix);
                } else if !c.fix.is_empty() && !c.fix.contains(" → ") && !c.fix.starts_with("Open ") && !c.fix.starts_with("Install ") && !c.fix.starts_with("Run ") && !c.fix.starts_with("Delete ") && !c.fix.starts_with("Comment ") {
                    let copy = icon_button("edit-copy-symbolic", "Copy the command");
                    let fix = c.fix.clone();
                    let ctx = ctx.clone();
                    copy.connect_clicked(move |btn| {
                        btn.clipboard().set_text(&fix);
                        ctx.toast("Copied — paste it in a terminal");
                    });
                    row.add_suffix(&copy);
                }
                g.add(&row);
                rows.borrow_mut().push(row.upcast());
            }
        });
    });
    g
}

/// Things the desktop shell does in the background that not everyone needs.
fn services_group(ctx: &Ctx) -> adw::PreferencesGroup {
    let g = group("Background services", Some("Turn off what you don't use: less network traffic, memory and battery."));
    if !ctx.shell.available() {
        return g;
    }
    g.add(&super::shell_switch(ctx, "Weather", "Checks the weather every 30 minutes", &["weather", "enabled"], true));
    g.add(&super::shell_switch(ctx, "Find my location from my IP", "Used for weather, night light and automatic dark mode", &["location", "auto_locate"], false));
    let updates = super::combo(
        "Plugin updates",
        "Only runs when a plugin is enabled",
        &[("all", "All plugins"), ("official", "Official plugins only"), ("none", "Never")],
        &ctx.shell.string(&["plugins", "auto_update"], "all"),
    );
    {
        let shell = ctx.shell.clone();
        super::on_selected(&updates, move |i| shell.set(&["plugins", "auto_update"], ["all", "official", "none"][i]));
    }
    g.add(&updates);
    g.add(&super::shell_switch(ctx, "Screen time tracking", "Records how long you use each app", &["shell", "screen_time_enabled"], false));
    g.add(&super::shell_switch(ctx, "Desktop widgets", "Clock and other widgets on the wallpaper", &["desktop_widgets", "enabled"], false));
    g.add(&super::shell_switch(ctx, "Welcome wizard", "The first-run setup screen", &["shell", "setup_wizard_enabled"], true));
    g
}

/// Firmware (BIOS, SSD, dock, keyboard…) from the vendor through fwupd / LVFS.
fn firmware_group(ctx: &Ctx) -> adw::PreferencesGroup {
    let g = group("Firmware", Some("BIOS and device updates from the manufacturer. They can fix sleep, battery and hardware bugs."));
    if !cmd::exists("fwupdmgr") {
        let (row, install) = button_row("Firmware updates aren't set up", "fwupd", "Install");
        let ctx = ctx.clone();
        install.connect_clicked(move |_| {
            if let Err(e) = cmd::run_in_terminal("Firmware", "sudo dnf install -y fwupd") {
                ctx.toast(&format!("Could not open a terminal: {e}"));
            }
        });
        g.add(&row);
        return g;
    }
    let (row, check) = button_row("Firmware updates", "Not checked yet", "Check");
    {
        let (ctx, row) = (ctx.clone(), row.clone());
        check.connect_clicked(move |b| {
            b.set_sensitive(false);
            row.set_subtitle("Checking…");
            let (ctx, row, b) = (ctx.clone(), row.clone(), b.clone());
            cmd::bg(
                || {
                    let _ = cmd::run_str("fwupdmgr", &["refresh", "--force"]);
                    cmd::run_str("fwupdmgr", &["get-updates", "--json"]).map(|j| j.matches("\"Version\"").count())
                },
                move |r| {
                    b.set_sensitive(true);
                    match r {
                        Ok(0) | Err(_) => row.set_subtitle("Everything is up to date"),
                        Ok(n) => {
                            row.set_subtitle(&format!("{n} update(s) available"));
                            ctx.toast("Firmware updates found: press Update");
                        }
                    }
                },
            );
        });
    }
    g.add(&row);
    let (row, update) = button_row("Install firmware updates", "Runs in a terminal; some need a restart, keep the charger plugged in", "Update");
    {
        let ctx = ctx.clone();
        update.connect_clicked(move |_| {
            if let Err(e) = cmd::run_in_terminal("Firmware", "fwupdmgr refresh --force; fwupdmgr update") {
                ctx.toast(&format!("Could not open a terminal: {e}"));
            }
        });
    }
    g.add(&row);
    g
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
    let (row, open) = button_row("Advanced shell settings", "Noctalia's own window, for rarely used options (templates, plugins, hooks)", "Open");
    {
        let ctx = ctx.clone();
        open.connect_clicked(move |_| {
            let ctx = ctx.clone();
            // settings-open may be redirected back to this app; ask for Noctalia's own window.
            noctalia::msg_async(&["settings-open-builtin"], move |r| {
                if let Err(e) = r {
                    ctx.toast(&format!("Could not open: {e}"));
                }
            });
        });
    }
    advanced.add(&row);
    let unified = adw::SwitchRow::new();
    unified.set_title("Use this app for all settings");
    unified.set_subtitle("Settings buttons in the bar, control center and launcher open this app");
    unified.set_active(ctx.shell.string(&["shell", "settings_command"], "").contains("hyprsettings"));
    {
        let shell = ctx.shell.clone();
        unified.connect_active_notify(move |r| {
            shell.set(&["shell", "settings_command"], if r.is_active() { "$HOME/.local/bin/hyprsettings --page {page}" } else { "" });
        });
    }
    advanced.add(&unified);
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

    vec![health_group(ctx), device, software, updates, firmware_group(ctx), services_group(ctx), advanced]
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
    fn health_checks_parse() {
        let out = "ok\thyprland\tHyprland running\tv0.57.2\t\nwarn\tdevices\tpactl missing\t\tsudo dnf install pulseaudio-utils\ngarbage\n";
        let c = parse_checks(out);
        assert_eq!(c.len(), 2);
        assert_eq!(c[1].fix, "sudo dnf install pulseaudio-utils");
    }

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
