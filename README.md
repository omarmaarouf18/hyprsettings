# HyprSettings

A GNOME-style settings app for **Hyprland 0.55+** (Lua config), built with Rust, GTK4 and libadwaita.

Most Hyprland GUI configurators still write `hyprland.conf`. Since Hyprland 0.55, a
`hyprland.lua` makes Hyprland ignore that file, so their changes never load.
HyprSettings speaks Lua.

## What it does

**Connections**

| Page | Controls |
|---|---|
| Network | Wi-Fi on/off, nearby networks with signal, connect (with password), forget; Ethernet; VPN on/off; link to advanced settings |
| Bluetooth | Power, paired devices with battery, connect/disconnect/remove, search and pair new devices |

**Devices**

| Page | Controls |
|---|---|
| Displays | Drag screens into place (they snap edge to edge), resolution, refresh rate, scale, rotation |
| Sound | Output and input device, volume and mute, per-app volume, volume sounds, over-amplification |
| Power | Battery level, charge limit (asusctl or sysfs), power mode (powerprofilesctl), GPU mode (supergfxctl), low-battery warning |
| Mouse & Touchpad | Primary button, focus follows mouse, speed, acceleration, natural scrolling, tap to click, two-finger right click |
| Keyboard | Layouts (`us,ara`, …) and the switch shortcut |
| Keyboard Shortcuts | Every shortcut with what it does (read from `hyprland.lua`), switch any off, change its keys, add shortcuts that open an app or run a command |
| Printers | Status and queue, default printer, test page, cancel jobs, remove, add (via system-config-printer) |

**Desktop** (Noctalia shell)

| Page | Controls |
|---|---|
| Appearance | Dark/light, colors from the wallpaper or a ready-made theme, color style, wallpaper gallery and picker, rotation, roundness, animations, night light |
| Top Bar | Show/hide, position, height, capsules, opacity, blur, rounding, margin, auto-hide |
| Dock | Show/hide, position, auto-hide, icon size, shrink to fit, magnify, running apps, opacity |
| App Launcher | Grid or list, categories, hide apps pinned to the dock, sorting, buttons |
| Windows | Gaps, corner rounding, border width, window transparency, blur |
| Workspaces | Give each screen its own workspace numbers, left to right |
| Notifications | Do not disturb, position, grouping, sounds, history, on-screen indicators |
| Lock & Idle | Lock, screen off and suspend timers, dim first, lock screen options, Lock Now |

**System**

| Page | Controls |
|---|---|
| Apps | Default browser, email, files, text editor, images, video, music, PDF; startup apps |
| Date, Time & Language | Automatic time, time zone, 12/24-hour clock, system language, shell language |
| About & Updates | Device name, hardware, versions, check for updates, safe update in a terminal (`hypr-upgrade`), advanced tools |

Hyprland changes apply live with `hyprctl eval`; **Save** keeps them. Desktop-shell changes are
written to Noctalia's own `~/.local/state/noctalia/settings.toml` (the same file its settings
window uses) and apply immediately. Network, Bluetooth, sound, power and printer actions take
effect immediately through `nmcli`, `bluetoothctl`, `pactl`, `powerprofilesctl`, `supergfxctl`
and CUPS.

Open a page directly with `hyprsettings --page sound` (`hyprsettings --list-pages` lists them),
for example from a bar widget or a keyboard shortcut.

## How it stores settings

- `~/.config/hyprsettings/settings.json`: the app's own state.
- `~/.config/hypr/hyprsettings.lua`: generated Lua (displays, workspaces, windows, keyboard,
  mouse, shortcuts, startup apps), rewritten on every Save.
- `~/.local/state/noctalia/settings.toml`: desktop-shell settings, shared with Noctalia.
- `~/.config/mimeapps.list`: default apps.
- `~/.config/hypr/hyprland.lua`: gets one managed block at the end that loads the file above.
  Your hand-written config is otherwise left alone. If the generated file fails to load,
  Hyprland shows a notification instead of breaking your config.

## Install (Fedora)

```sh
sudo dnf install rust cargo gtk4-devel libadwaita-devel
# optional: "Add printer…", per-app sound control, power modes
sudo dnf install system-config-printer pulseaudio-utils tuned-ppd
./install.sh
```

## Develop

```sh
cargo run
cargo test
```
