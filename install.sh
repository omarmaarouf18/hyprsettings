#!/bin/sh
# Builds and installs HyprSettings for the current user (~/.local).
set -e
cargo build --release
install -Dm755 tools/hypr-doctor "$HOME/.local/bin/hypr-doctor"
install -Dm755 tools/hs-asus "$HOME/.local/bin/hs-asus"
install -Dm755 tools/hs-sound-events "$HOME/.local/bin/hs-sound-events"
install -Dm755 target/release/hyprsettings "$HOME/.local/bin/hyprsettings"
install -Dm644 data/io.github.omarmaarouf18.HyprSettings.desktop \
  "$HOME/.local/share/applications/io.github.omarmaarouf18.HyprSettings.desktop"
"$HOME/.local/bin/hyprsettings" --refresh 2>/dev/null || true
echo "Installed. Open \"Hyprland Settings\" from the launcher, or run: hyprsettings"
