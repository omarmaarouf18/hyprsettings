//! Network: Wi-Fi, Ethernet and VPN through NetworkManager (`nmcli`).

use super::{group, icon_button, status_row, Ctx, Dynamic};
use crate::cmd;
use adw::prelude::*;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub struct WifiNet {
    pub ssid: String,
    pub signal: u8,
    pub secure: bool,
    pub active: bool,
    pub known: bool,
}

#[derive(Debug, Clone)]
struct Wired {
    device: String,
    state: String,
}

#[derive(Debug, Clone)]
struct Vpn {
    name: String,
    active: bool,
}

#[derive(Debug, Default)]
struct State {
    error: Option<String>,
    wifi_device: bool,
    wifi_on: bool,
    networks: Vec<WifiNet>,
    wired: Vec<Wired>,
    vpns: Vec<Vpn>,
}

/// Merges `nmcli dev wifi list` rows: one entry per SSID (strongest signal),
/// connected first, then by signal. Hidden networks (empty SSID) are skipped.
pub fn parse_wifi(list: &str, known: &[String]) -> Vec<WifiNet> {
    let mut nets: Vec<WifiNet> = Vec::new();
    for line in list.lines().filter(|l| !l.trim().is_empty()) {
        let f = cmd::split_terse(line);
        if f.len() < 4 || f[1].is_empty() {
            continue;
        }
        let net = WifiNet {
            active: f[0].trim() == "*",
            ssid: f[1].clone(),
            signal: f[2].parse().unwrap_or(0),
            secure: !f[3].trim().is_empty() && f[3].trim() != "--",
            known: known.contains(&f[1]),
        };
        match nets.iter_mut().find(|n| n.ssid == net.ssid) {
            Some(existing) => {
                existing.active |= net.active;
                existing.signal = existing.signal.max(net.signal);
            }
            None => nets.push(net),
        }
    }
    nets.sort_by(|a, b| b.active.cmp(&a.active).then(b.signal.cmp(&a.signal)));
    nets
}

fn gather(rescan: bool) -> State {
    let mut st = State::default();
    let devices = match cmd::run_str("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE", "device"]) {
        Ok(d) => d,
        Err(e) => {
            st.error = Some(format!("NetworkManager is not available: {e}"));
            return st;
        }
    };
    for line in devices.lines() {
        let f = cmd::split_terse(line);
        if f.len() < 3 {
            continue;
        }
        match f[1].as_str() {
            "wifi" => st.wifi_device = true,
            "ethernet" => st.wired.push(Wired { device: f[0].clone(), state: f[2].clone() }),
            _ => {}
        }
    }
    st.wifi_on = cmd::run_str("nmcli", &["radio", "wifi"]).map(|s| s.trim() == "enabled").unwrap_or(false);

    let connections = cmd::run_str("nmcli", &["-t", "-f", "NAME,TYPE,ACTIVE", "connection", "show"]).unwrap_or_default();
    let mut known = Vec::new();
    for line in connections.lines() {
        let f = cmd::split_terse(line);
        if f.len() < 3 {
            continue;
        }
        match f[1].as_str() {
            "802-11-wireless" => known.push(f[0].clone()),
            "vpn" | "wireguard" => st.vpns.push(Vpn { name: f[0].clone(), active: f[2] == "yes" }),
            _ => {}
        }
    }

    if st.wifi_device && st.wifi_on {
        let rescan = if rescan { "yes" } else { "no" };
        let list = cmd::run_str(
            "nmcli",
            &["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", rescan],
        )
        .unwrap_or_default();
        st.networks = parse_wifi(&list, &known);
    }
    st
}

fn signal_icon(signal: u8) -> &'static str {
    match signal {
        75.. => "network-wireless-signal-excellent-symbolic",
        50..=74 => "network-wireless-signal-good-symbolic",
        25..=49 => "network-wireless-signal-ok-symbolic",
        _ => "network-wireless-signal-weak-symbolic",
    }
}

fn after(ctx: &Ctx, dynp: &Rc<Dynamic>, ok: &str) -> impl FnOnce(Result<String, String>) + 'static {
    let (ctx, dynp, ok) = (ctx.clone(), dynp.clone(), ok.to_string());
    move |result| {
        match result {
            Ok(_) => ctx.toast(&ok),
            Err(e) => ctx.toast(&e),
        }
        refresh(&ctx, &dynp, false);
    }
}

fn ask_password(ctx: &Ctx, dynp: &Rc<Dynamic>, ssid: String) {
    let dialog = adw::AlertDialog::new(Some(&format!("Connect to {ssid}")), Some("Enter the network password"));
    let entry = gtk::PasswordEntry::new();
    entry.set_show_peek_icon(true);
    entry.set_activates_default(true);
    dialog.set_extra_child(Some(&entry));
    dialog.add_responses(&[("cancel", "Cancel"), ("connect", "Connect")]);
    dialog.set_response_appearance("connect", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("connect"));
    dialog.set_close_response("cancel");
    // WPA passwords are at least 8 characters; keep Connect off until then.
    dialog.set_response_enabled("connect", false);
    {
        let dialog = dialog.clone();
        entry.connect_changed(move |e| dialog.set_response_enabled("connect", e.text().chars().count() >= 8));
    }
    let (ctx2, dynp2, entry2) = (ctx.clone(), dynp.clone(), entry.clone());
    dialog.connect_response(None, move |_, response| {
        if response != "connect" {
            return;
        }
        let password = entry2.text().to_string();
        ctx2.toast(&format!("Connecting to {ssid}…"));
        cmd::spawn(
            "nmcli",
            &["device", "wifi", "connect", &ssid, "password", &password],
            after(&ctx2, &dynp2, &format!("Connected to {ssid}")),
        );
    });
    dialog.present(Some(&dynp.page));
    entry.grab_focus();
}

fn connect(ctx: &Ctx, dynp: &Rc<Dynamic>, net: &WifiNet) {
    if net.active {
        return;
    }
    if net.known {
        ctx.toast(&format!("Connecting to {}…", net.ssid));
        cmd::spawn("nmcli", &["connection", "up", "id", &net.ssid], after(ctx, dynp, &format!("Connected to {}", net.ssid)));
    } else if net.secure {
        ask_password(ctx, dynp, net.ssid.clone());
    } else {
        ctx.toast(&format!("Connecting to {}…", net.ssid));
        cmd::spawn("nmcli", &["device", "wifi", "connect", &net.ssid], after(ctx, dynp, &format!("Connected to {}", net.ssid)));
    }
}

fn render(ctx: &Ctx, dynp: &Rc<Dynamic>, st: State) -> Vec<adw::PreferencesGroup> {
    if let Some(error) = st.error {
        return vec![group("Network", Some(&error))];
    }
    let mut groups = Vec::new();

    if st.wifi_device {
        let wifi = group("Wi-Fi", if st.wifi_on { None } else { Some("Wi-Fi is off") });
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let rescan = icon_button("view-refresh-symbolic", "Search again");
        rescan.set_sensitive(st.wifi_on);
        {
            let (ctx, dynp) = (ctx.clone(), dynp.clone());
            rescan.connect_clicked(move |_| refresh(&ctx, &dynp, true));
        }
        let switch = gtk::Switch::new();
        switch.set_valign(gtk::Align::Center);
        switch.set_active(st.wifi_on);
        {
            let (ctx, dynp) = (ctx.clone(), dynp.clone());
            switch.connect_active_notify(move |sw| {
                let state = if sw.is_active() { "on" } else { "off" };
                cmd::spawn("nmcli", &["radio", "wifi", state], after(&ctx, &dynp, &format!("Wi-Fi {state}")));
            });
        }
        header.append(&rescan);
        header.append(&switch);
        wifi.set_header_suffix(Some(&header));

        for net in st.networks.iter().take(25) {
            let subtitle = match (net.active, net.known) {
                (true, _) => "Connected",
                (false, true) => "Saved",
                _ => "",
            };
            let row = status_row(&net.ssid, subtitle);
            row.add_prefix(&gtk::Image::from_icon_name(signal_icon(net.signal)));
            if net.secure {
                row.add_suffix(&gtk::Image::from_icon_name("system-lock-screen-symbolic"));
            }
            if net.active {
                row.add_suffix(&gtk::Image::from_icon_name("object-select-symbolic"));
            }
            if net.known {
                let forget = icon_button("user-trash-symbolic", "Forget this network");
                let (ctx, dynp, ssid) = (ctx.clone(), dynp.clone(), net.ssid.clone());
                forget.connect_clicked(move |_| {
                    cmd::spawn("nmcli", &["connection", "delete", "id", &ssid], after(&ctx, &dynp, &format!("Forgot {ssid}")));
                });
                row.add_suffix(&forget);
            }
            if !net.active {
                row.set_activatable(true);
                let (ctx, dynp, net) = (ctx.clone(), dynp.clone(), net.clone());
                row.connect_activated(move |_| connect(&ctx, &dynp, &net));
            }
            wifi.add(&row);
        }
        groups.push(wifi);
    }

    if !st.wired.is_empty() {
        let wired = group("Ethernet", None);
        for dev in &st.wired {
            let (subtitle, connected, plugged) = match dev.state.as_str() {
                s if s.starts_with("connected") => ("Connected", true, true),
                "unavailable" => ("Cable unplugged", false, false),
                s if s.contains("connecting") => ("Connecting…", true, true),
                _ => ("Disconnected", false, true),
            };
            let row = status_row(&format!("Wired ({})", dev.device), subtitle);
            row.add_prefix(&gtk::Image::from_icon_name("network-wired-symbolic"));
            let switch = gtk::Switch::new();
            switch.set_valign(gtk::Align::Center);
            switch.set_active(connected);
            switch.set_sensitive(plugged);
            let (ctx, dynp, device) = (ctx.clone(), dynp.clone(), dev.device.clone());
            switch.connect_active_notify(move |sw| {
                let action = if sw.is_active() { "connect" } else { "disconnect" };
                cmd::spawn("nmcli", &["device", action, &device], after(&ctx, &dynp, "Done"));
            });
            row.add_suffix(&switch);
            wired.add(&row);
        }
        groups.push(wired);
    }

    let vpn = group(
        "VPN",
        if st.vpns.is_empty() { Some("No VPN connections yet. Add one from Advanced settings below.") } else { None },
    );
    for v in &st.vpns {
        let row = adw::SwitchRow::new();
        row.set_use_markup(false);
        row.set_title(&v.name);
        row.set_active(v.active);
        let (ctx, dynp, name) = (ctx.clone(), dynp.clone(), v.name.clone());
        row.connect_active_notify(move |r| {
            let action = if r.is_active() { "up" } else { "down" };
            cmd::spawn("nmcli", &["connection", action, "id", &name], after(&ctx, &dynp, &format!("VPN {name}: {action}")));
        });
        vpn.add(&row);
    }
    groups.push(vpn);

    let advanced = group("Advanced", None);
    let row = status_row("Advanced network settings", "Static IP, DNS, proxy, hidden networks, new VPN");
    row.set_activatable(true);
    row.add_suffix(&gtk::Image::from_icon_name("adw-external-link-symbolic"));
    {
        let ctx = ctx.clone();
        row.connect_activated(move |_| {
            if let Err(e) = cmd::launch("nm-connection-editor", &[]) {
                ctx.toast(&e);
            }
        });
    }
    advanced.add(&row);
    groups.push(advanced);
    groups
}

fn refresh(ctx: &Ctx, dynp: &Rc<Dynamic>, rescan: bool) {
    if !dynp.begin() {
        return;
    }
    let (ctx, dynp) = (ctx.clone(), dynp.clone());
    cmd::bg(move || gather(rescan), move |st| {
        let groups = render(&ctx, &dynp, st);
        dynp.replace(groups);
        if dynp.finish() {
            refresh(&ctx, &dynp, false);
        }
    });
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let dynp = Dynamic::new();
    let (c, d) = (ctx.clone(), dynp.clone());
    dynp.auto_refresh(8, Rc::new(move || refresh(&c, &d, false)));
    refresh(ctx, &dynp, false);
    dynp.page.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wifi_list_merges_and_sorts() {
        let list = "\
 :Cafe:40:
 :Home\\:5G:70:WPA2
*:Office:55:WPA2 WPA3
 :Home\\:5G:82:WPA2
 ::90:WPA2
";
        let nets = parse_wifi(list, &["Home:5G".to_string()]);
        let names: Vec<&str> = nets.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(names, vec!["Office", "Home:5G", "Cafe"]);
        assert!(nets[0].active);
        assert_eq!(nets[1].signal, 82);
        assert!(nets[1].known && nets[1].secure);
        assert!(!nets[2].secure);
    }
}
