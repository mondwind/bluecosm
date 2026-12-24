# Bluecosm shell

Bluecosm's own desktop interface, in Rust on standard [iced](https://iced.rs). It replaces what you
see of COSMIC, and keeps COSMIC's window manager and background services underneath.

It is a prototype, and the system image doesn't include it yet.

## Settings

One window with every page in a quiet sidebar. So far it has one page of its own:

- Accessibility: pointer size, shake to find, mono audio, magnifier options and the on-screen keyboard

The other pages open COSMIC Settings until they are here.

The window takes its colours from COSMIC's theme. A theme that keeps COSMIC's own colours gets
Bluecosm's instead.

A page grows with the window, and has two columns once there is room. The window can be as small as 400 by
300. The sidebar folds to its icons with the menu symbol, and on its own in a small window. There it opens
over the page.

Run `bluecosm-settings` to open it.

## Code

- `src/settings/`: the settings window, with a file for each page

What other parts of the interface will share:

- `src/kit.rs`: the design kit. Every colour and size is here.
- `src/page.rs`: the controls of settings pages
- `src/columns.rs`: puts the groups of a page in one column or two
- `src/switch.rs`: the switch
- `src/dots.rs`: the dotted line, which marks what can be chosen
- `src/symbol.rs`: the menu symbol
- `src/motion.rs`: movements
- `src/frost.rs`: asks the compositor to blur what is behind a window
- `src/reveal.rs`: scrolls a page
- `src/short.rs`: words that end in "…" if there isn't enough room
- `src/single.rs`: keeps one copy of a program open
- `src/config.rs`: COSMIC's settings files
- `src/themes.rs`: COSMIC's theme, and `src/look.rs` for the colours that follow from it
- `icons/`: from [Lucide](https://lucide.dev), under the licence in that folder

Build it on Fedora with `cargo build --release`. It needs `cargo`, `gcc`, `pkgconf-pkg-config`,
`libxkbcommon-devel` and `wayland-devel`.
