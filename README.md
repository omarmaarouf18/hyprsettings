# HyprSettings

A GNOME-style settings app for **Hyprland 0.55+** (Lua config), built with Rust, GTK4 and libadwaita.

Most Hyprland GUI configurators still write `hyprland.conf`. Since Hyprland 0.55, a
`hyprland.lua` makes Hyprland ignore that file, so their changes never load.
HyprSettings speaks Lua.

## What it does

| Page | Controls |
|---|---|
| Displays | Drag screens into place (they snap edge to edge), resolution, refresh rate, scale, rotation |
| Workspaces | Give each screen its own workspace numbers, left to right |
| Appearance | Gaps, corner rounding, border width, window transparency, blur |
| Keyboard | Layouts (`us,ara`, …) and the switch shortcut |
| Desktop Shell | Opens Noctalia's settings, reloads Hyprland |

Every change is applied live with `hyprctl eval`. **Save** keeps it.

## How it stores settings

- `~/.config/hyprsettings/settings.json`: the app's own state.
- `~/.config/hypr/hyprsettings.lua`: generated Lua, rewritten on every Save.
- `~/.config/hypr/hyprland.lua`: gets one managed block at the end that loads the file above.
  Your hand-written config is otherwise left alone. If the generated file fails to load,
  Hyprland shows a notification instead of breaking your config.

## Install (Fedora)

```sh
sudo dnf install rust cargo gtk4-devel libadwaita-devel
./install.sh
```

## Develop

```sh
cargo run
cargo test
```
