# Bluecosm shell

Bluecosm's own desktop interface, in Rust on standard [iced](https://iced.rs). It replaces what you
see of COSMIC, and keeps COSMIC's window manager and background services underneath.

It is a prototype with two parts so far, and the system image doesn't include it yet.

## Quick settings

One menu in the top right corner. The top row has the menu symbol, settings, lock and power off.
Below are a grid of settings (Wi-Fi, Bluetooth, keyboard light, microphone, quiet and dark mode) and
lines for volume, screen brightness and power mode. A setting that is on has a soft blue tint. The
Wi-Fi setting shows the name of the network you are connected to.

Click a setting to switch it. Click its arrow, or right-click it, for its choices, which slide in
under its row. The last choice opens the settings page for it.

The menu symbol opens a short list: add or remove settings, and take a screenshot. While you add or
remove, the symbol is a tick, and clicking it finishes. Airplane mode and screenshot start outside
the grid. Parts your computer doesn't have are left out.

Run `bluecosm-quick-settings` to open it. Run it again, press Escape or click elsewhere to close it.
To open it with a key, add a custom shortcut for that command in COSMIC Settings.

## Settings

One window with every page in a quiet sidebar. So far it has these pages:

- Wi-Fi: join, disconnect, forget, and share a network with a QR code
- Bluetooth: pair, connect, rename and forget devices. Others can see the computer only while this
  page is open.
- Accessibility: pointer size, shake to find, mono audio, magnifier options and the on-screen keyboard

The sidebar folds to its icons with the menu symbol, and on its own in a small window. The other
pages open COSMIC Settings until they are designed. "Add network" and a network's "Settings" open
`nm-connection-editor`, which is in the image.

Run `bluecosm-settings` to open it, or add `wifi`, `bluetooth` or `accessibility` for a page. Quick
settings opens it too, if both programs are in the same folder or on the `PATH`.

## Code

Both programs share these files:

- `src/kit.rs`: the design kit. Every colour and size is here, and the controls of the menu.
- `src/page.rs`: the controls of settings pages
- `src/switch.rs`: the switch
- `src/dots.rs`: the dotted line, as a slider and for the power modes
- `src/symbol.rs`: the menu symbol, and how it changes into a tick
- `src/motion.rs`: movements, and lists that slide open
- `src/reveal.rs`: scrolls to what opens on a page
- `src/single.rs`: keeps one copy of a program open
- `src/config.rs`: COSMIC's settings files
- `src/sound.rs`: COSMIC's sound service
- `src/wifi.rs`: Wi-Fi through NetworkManager
- `src/bluetooth.rs`: Bluetooth through BlueZ, and its questions when a device pairs
- `src/system.rs`: UPower and COSMIC's settings service, over D-Bus

And each has its own:

- `src/quick_settings/`: the menu, and `layout.rs` for which settings are in the grid, saved in
  `~/.config/bluecosm`
- `src/settings/`: the settings window, with a file for each page

- `icons/`: from [Lucide](https://lucide.dev), under the licence in that folder

Build it on Fedora with `cargo build --release`. It needs `cargo`, `gcc`, `pkgconf-pkg-config`,
`libxkbcommon-devel` and `wayland-devel`.
