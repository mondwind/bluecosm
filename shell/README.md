# Bluecosm shell

Bluecosm's own desktop interface, in Rust on standard [iced](https://iced.rs). It replaces what you
see of COSMIC, and keeps COSMIC's window manager and background services underneath.

It is a prototype with one part so far, and the system image doesn't include it yet.

## Quick settings

One menu in the top right corner. It has sliders for volume and screen brightness, and a tile each
for Wi-Fi, Bluetooth, power mode, keyboard light, microphone, do not disturb, dark mode and airplane
mode. Click a tile to switch it. Click its arrow, or right-click the tile, to choose a network, a
device or a mode. The microphone's menu also shows how loud it is. It listens only while that menu
is open. Below are the battery, screenshot, settings, lock and power. Parts your computer doesn't
have are left out.

Run `bluecosm-quick-settings` to open it. Run it again, press Escape or click elsewhere to close it.
To open it with a key, add a custom shortcut for that command in COSMIC Settings.

## Code

- `src/kit.rs`: the design kit. Every colour, size and control is here.
- `src/dots.rs`: the dotted line, as a slider and as a level meter
- `src/level.rs`: how loud the microphone is, while its menu is open
- `src/main.rs`: the menu
- `src/sound.rs`: COSMIC's sound service
- `src/config.rs`: COSMIC's settings files
- `src/system.rs`: NetworkManager, BlueZ, UPower and COSMIC's settings service, over D-Bus
- `icons/`: from [Lucide](https://lucide.dev), under the licence in that folder

Build it on Fedora with `cargo build --release`. It needs `cargo`, `gcc`, `pkgconf-pkg-config`,
`libxkbcommon-devel` and `wayland-devel`.
