# Bluecosm shell

Bluecosm's own desktop interface, in Rust on standard [iced](https://iced.rs). It replaces what you
see of COSMIC, and keeps COSMIC's window manager and background services underneath.

It is a prototype with one part so far, and the system image doesn't include it yet.

## Quick settings

One menu in the top right corner: volume and output, screen brightness, Wi-Fi, Bluetooth, do not
disturb, dark mode, battery, settings, lock and power. Parts your computer doesn't have are left out.

Run `bluecosm-quick-settings` to open it. Run it again, press Escape or click elsewhere to close it.
To open it with a key, add a custom shortcut for that command in COSMIC Settings.

## Code

- `src/kit.rs`: the design kit. Every colour, size and control is here.
- `src/main.rs`: the menu
- `src/sound.rs`: COSMIC's sound service
- `src/config.rs`: COSMIC's settings files
- `src/system.rs`: NetworkManager, BlueZ, UPower and COSMIC's settings service, over D-Bus
- `icons/`: from [Lucide](https://lucide.dev), under the licence in that folder

Build it on Fedora with `cargo build --release`. It needs `cargo`, `gcc`, `pkgconf-pkg-config`,
`libxkbcommon-devel` and `wayland-devel`.
