# Bluecosm shell

Bluecosm's own desktop interface, in Rust on standard [iced](https://iced.rs). It replaces what you
see of COSMIC, and keeps COSMIC's window manager and background services underneath.

It is a prototype with one part so far, and the system image doesn't include it yet.

## Quick settings

One menu in the top right corner. The top row has the menu symbol, settings, lock and power off.
Below are a grid of settings (Wi-Fi, Bluetooth, keyboard light, microphone, quiet and dark mode) and
lines for volume, screen brightness and power mode. A setting that is on has a soft blue tint. The
Wi-Fi setting shows the name of the network you are connected to.

Click a setting to switch it. Click its arrow, or right-click it, for its choices, which slide in
under its row. The last choice opens that page in COSMIC Settings.

The menu symbol opens a short list: add or remove settings, and take a screenshot. While you add or
remove, the symbol is a tick, and clicking it finishes. Airplane mode and screenshot start outside
the grid. Parts your computer doesn't have are left out.

Run `bluecosm-quick-settings` to open it. Run it again, press Escape or click elsewhere to close it.
To open it with a key, add a custom shortcut for that command in COSMIC Settings.

## Code

- `src/kit.rs`: the design kit. Every colour, size and control is here.
- `src/dots.rs`: the dotted line, as a slider and for the power modes
- `src/symbol.rs`: the menu symbol, and how it changes into a tick
- `src/motion.rs`: movements, and lists that slide open
- `src/layout.rs`: which settings are in the grid, saved in `~/.config/bluecosm`
- `src/main.rs`: the menu
- `src/sound.rs`: COSMIC's sound service
- `src/config.rs`: COSMIC's settings files
- `src/system.rs`: NetworkManager, BlueZ, UPower and COSMIC's settings service, over D-Bus
- `icons/`: from [Lucide](https://lucide.dev), under the licence in that folder

Build it on Fedora with `cargo build --release`. It needs `cargo`, `gcc`, `pkgconf-pkg-config`,
`libxkbcommon-devel` and `wayland-devel`.
