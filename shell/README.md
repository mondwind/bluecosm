# Bluecosm shell

Bluecosm's own desktop interface, in Rust on standard [iced](https://iced.rs). It replaces what you
see of COSMIC, and keeps COSMIC's window manager and background services underneath.

It is a prototype with one part so far, and the system image doesn't include it yet.

## Quick settings

One menu in the top right corner. At the top are the battery, settings, lock and power off. Below
are lines for volume, screen brightness and power mode, and a grid of settings: Wi-Fi, Bluetooth,
keyboard light, microphone, quiet (do not disturb) and dark mode. The line under a setting is solid
when it is on and dotted when it is off.

Click a setting to switch it. Click its arrow, or right-click it, for its choices, which open under
the grid. The microphone's choices also show how loud it is, and it listens only while they are
open. Edit takes settings out of the grid and puts them back. Airplane mode and screenshot start
outside it. Parts your computer doesn't have are left out.

Run `bluecosm-quick-settings` to open it. Run it again, press Escape or click elsewhere to close it.
To open it with a key, add a custom shortcut for that command in COSMIC Settings.

## Code

- `src/kit.rs`: the design kit. Every colour, size and control is here.
- `src/dots.rs`: the dotted line, as a slider, a level meter and a mark for on and off
- `src/layout.rs`: which settings are in the grid, saved in `~/.config/bluecosm`
- `src/level.rs`: how loud the microphone is, while its menu is open
- `src/main.rs`: the menu
- `src/sound.rs`: COSMIC's sound service
- `src/config.rs`: COSMIC's settings files
- `src/system.rs`: NetworkManager, BlueZ, UPower and COSMIC's settings service, over D-Bus
- `icons/`: from [Lucide](https://lucide.dev), under the licence in that folder

Build it on Fedora with `cargo build --release`. It needs `cargo`, `gcc`, `pkgconf-pkg-config`,
`libxkbcommon-devel` and `wayland-devel`.
