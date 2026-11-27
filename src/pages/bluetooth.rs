//! Bluetooth through BlueZ (`bluetoothctl`): power, paired devices, pairing new ones.

use super::{group, icon_button, status_row, text_button, Ctx, Dynamic};
use crate::cmd;
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub mac: String,
    pub name: String,
    pub connected: bool,
    pub icon: String,
    pub battery: Option<u8>,
}

#[derive(Debug, Default)]
struct State {
    error: Option<String>,
    powered: bool,
    paired: Vec<Device>,
}

/// `bluetoothctl devices` lines: "Device AA:BB:CC:DD:EE:FF Name".
pub fn parse_devices(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("Device "))
        .filter_map(|rest| {
            let (mac, name) = rest.split_once(' ').unwrap_or((rest, ""));
            (mac.len() == 17).then(|| (mac.to_string(), name.trim().to_string()))
        })
        .collect()
}

/// Fills connection state, icon and battery from `bluetoothctl info MAC`.
pub fn parse_info(mac: &str, name: &str, info: &str) -> Device {
    let mut d = Device {
        mac: mac.into(),
        name: name.into(),
        connected: false,
        icon: "bluetooth-symbolic".into(),
        battery: None,
    };
    for line in info.lines().map(str::trim) {
        if let Some(v) = line.strip_prefix("Connected: ") {
            d.connected = v == "yes";
        } else if let Some(v) = line.strip_prefix("Icon: ") {
            d.icon = format!("{v}-symbolic");
        } else if let Some(v) = line.strip_prefix("Alias: ") {
            if !v.is_empty() {
                d.name = v.into();
            }
        } else if let Some(v) = line.strip_prefix("Battery Percentage: ") {
            // "0x55 (85)"
            d.battery = v.split('(').nth(1).and_then(|p| p.trim_end_matches(')').parse().ok());
        }
    }
    if d.name.is_empty() {
        d.name = d.mac.clone();
    }
    d
}

fn gather() -> State {
    let mut st = State::default();
    match cmd::run_str("bluetoothctl", &["show"]) {
        Ok(show) if show.contains("Controller") => {
            st.powered = show.lines().any(|l| l.trim() == "Powered: yes");
        }
        Ok(_) => {
            st.error = Some("No Bluetooth adapter found.".into());
            return st;
        }
        Err(e) => {
            st.error = Some(format!("Bluetooth is not available: {e}"));
            return st;
        }
    }
    if st.powered {
        let paired = cmd::run_str("bluetoothctl", &["devices", "Paired"]).unwrap_or_default();
        for (mac, name) in parse_devices(&paired) {
            let info = cmd::run_str("bluetoothctl", &["info", &mac]).unwrap_or_default();
            st.paired.push(parse_info(&mac, &name, &info));
        }
        st.paired.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
    }
    st
}

struct Page {
    dynp: Rc<Dynamic>,
    nearby: RefCell<Vec<(String, String)>>,
    scanning: std::cell::Cell<bool>,
}

fn done(ctx: &Ctx, page: &Rc<Page>, ok: String) -> impl FnOnce(Result<String, String>) + 'static {
    let (ctx, page) = (ctx.clone(), page.clone());
    move |result| {
        match result {
            Ok(_) => ctx.toast(&ok),
            Err(e) => ctx.toast(&e),
        }
        refresh(&ctx, &page);
    }
}

fn scan(ctx: &Ctx, page: &Rc<Page>) {
    if page.scanning.replace(true) {
        return;
    }
    refresh(ctx, page);
    let (ctx, page) = (ctx.clone(), page.clone());
    cmd::bg(
        || {
            let _ = cmd::run_str("bluetoothctl", &["--timeout", "10", "scan", "on"]);
            let all = parse_devices(&cmd::run_str("bluetoothctl", &["devices"]).unwrap_or_default());
            let paired = parse_devices(&cmd::run_str("bluetoothctl", &["devices", "Paired"]).unwrap_or_default());
            all.into_iter()
                .filter(|(mac, _)| !paired.iter().any(|(p, _)| p == mac))
                // Unnamed devices show only their address, which is rarely useful.
                .filter(|(mac, name)| !name.is_empty() && name.replace('-', ":") != *mac)
                .collect::<Vec<_>>()
        },
        move |found| {
            *page.nearby.borrow_mut() = found;
            page.scanning.set(false);
            refresh(&ctx, &page);
        },
    );
}

fn pair(ctx: &Ctx, page: &Rc<Page>, mac: String, name: String) {
    ctx.toast(&format!("Pairing with {name}…"));
    let (ctx, page) = (ctx.clone(), page.clone());
    cmd::bg(
        move || {
            cmd::run_str("bluetoothctl", &["pair", &mac])?;
            cmd::run_str("bluetoothctl", &["trust", &mac])?;
            cmd::run_str("bluetoothctl", &["connect", &mac])
        },
        move |result: Result<String, String>| {
            match result {
                Ok(_) => ctx.toast(&format!("Connected to {name}")),
                Err(e) => ctx.toast(&format!("Could not pair with {name}: {e}")),
            }
            page.nearby.borrow_mut().retain(|(_, n)| n != &name);
            refresh(&ctx, &page);
        },
    );
}

fn render(ctx: &Ctx, page: &Rc<Page>, st: State) -> Vec<adw::PreferencesGroup> {
    if let Some(error) = st.error {
        return vec![group("Bluetooth", Some(&error))];
    }
    let mut groups = Vec::new();

    let power = group("Bluetooth", if st.powered { None } else { Some("Bluetooth is off") });
    let switch = gtk::Switch::new();
    switch.set_valign(gtk::Align::Center);
    switch.set_active(st.powered);
    {
        let (ctx, page) = (ctx.clone(), page.clone());
        switch.connect_active_notify(move |sw| {
            let state = if sw.is_active() { "on" } else { "off" };
            cmd::spawn("bluetoothctl", &["power", state], done(&ctx, &page, format!("Bluetooth {state}")));
        });
    }
    power.set_header_suffix(Some(&switch));
    groups.push(power);
    if !st.powered {
        return groups;
    }

    let devices = group("My devices", if st.paired.is_empty() { Some("No paired devices yet.") } else { None });
    for d in &st.paired {
        let mut subtitle = if d.connected { "Connected".to_string() } else { "Not connected".to_string() };
        if let Some(b) = d.battery {
            subtitle.push_str(&format!(" · Battery {b}%"));
        }
        let row = status_row(&d.name, &subtitle);
        row.add_prefix(&gtk::Image::from_icon_name(&d.icon));
        let toggle = text_button(if d.connected { "Disconnect" } else { "Connect" });
        {
            let (ctx, page, mac, name, connected) = (ctx.clone(), page.clone(), d.mac.clone(), d.name.clone(), d.connected);
            toggle.connect_clicked(move |b| {
                b.set_sensitive(false);
                let action = if connected { "disconnect" } else { "connect" };
                let ok = if connected { format!("Disconnected {name}") } else { format!("Connected to {name}") };
                cmd::spawn("bluetoothctl", &[action, &mac], done(&ctx, &page, ok));
            });
        }
        let forget = icon_button("user-trash-symbolic", "Remove this device");
        {
            let (ctx, page, mac, name) = (ctx.clone(), page.clone(), d.mac.clone(), d.name.clone());
            forget.connect_clicked(move |_| {
                cmd::spawn("bluetoothctl", &["remove", &mac], done(&ctx, &page, format!("Removed {name}")));
            });
        }
        row.add_suffix(&toggle);
        row.add_suffix(&forget);
        devices.add(&row);
    }
    groups.push(devices);

    let scanning = page.scanning.get();
    let nearby = group(
        "Nearby devices",
        Some(if scanning {
            "Searching… put the device in pairing mode."
        } else {
            "Put the device in pairing mode, then search."
        }),
    );
    let search = text_button(if scanning { "Searching…" } else { "Search" });
    search.set_sensitive(!scanning);
    {
        let (ctx, page) = (ctx.clone(), page.clone());
        search.connect_clicked(move |_| scan(&ctx, &page));
    }
    nearby.set_header_suffix(Some(&search));
    for (mac, name) in page.nearby.borrow().iter() {
        let row = status_row(name, mac);
        let pair_button = text_button("Pair");
        pair_button.add_css_class("suggested-action");
        let (ctx, page, mac, name) = (ctx.clone(), page.clone(), mac.clone(), name.clone());
        pair_button.connect_clicked(move |b| {
            b.set_sensitive(false);
            pair(&ctx, &page, mac.clone(), name.clone());
        });
        row.add_suffix(&pair_button);
        nearby.add(&row);
    }
    groups.push(nearby);
    groups
}

fn refresh(ctx: &Ctx, page: &Rc<Page>) {
    if !page.dynp.begin() {
        return;
    }
    let (ctx, page) = (ctx.clone(), page.clone());
    cmd::bg(gather, move |st| {
        let groups = render(&ctx, &page, st);
        page.dynp.replace(groups);
        if page.dynp.finish() {
            refresh(&ctx, &page);
        }
    });
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let page = Rc::new(Page {
        dynp: Dynamic::new(),
        nearby: RefCell::new(Vec::new()),
        scanning: std::cell::Cell::new(false),
    });
    let (c, p) = (ctx.clone(), page.clone());
    page.dynp.auto_refresh(10, Rc::new(move || refresh(&c, &p)));
    refresh(ctx, &page);
    page.dynp.page.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_device_lines() {
        let text = "Device 11:22:33:44:55:66 WH-1000XM4\nDevice AA:BB:CC:DD:EE:FF\nController 00:11:22:33:44:55 fedora";
        assert_eq!(
            parse_devices(text),
            vec![("11:22:33:44:55:66".into(), "WH-1000XM4".into()), ("AA:BB:CC:DD:EE:FF".into(), String::new())]
        );
    }

    #[test]
    fn parses_info_battery_and_state() {
        let info = "Device 11:22:33:44:55:66 (public)\n\tName: WH-1000XM4\n\tAlias: My Headphones\n\tIcon: audio-headset\n\tConnected: yes\n\tBattery Percentage: 0x55 (85)\n";
        let d = parse_info("11:22:33:44:55:66", "WH-1000XM4", info);
        assert!(d.connected);
        assert_eq!(d.name, "My Headphones");
        assert_eq!(d.icon, "audio-headset-symbolic");
        assert_eq!(d.battery, Some(85));
    }
}
