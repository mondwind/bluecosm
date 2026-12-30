# Bluecosm shell

Bluecosm's own desktop interface, in Rust on standard [iced](https://iced.rs). It replaces what you
see of COSMIC, and keeps COSMIC's window manager and background services underneath.

It is a prototype. The system image includes it, switched off:

- `ujust install-bluecosm-desktop` turns all of it on for your account: the panel with its quick menu,
  the dock and the launcher, `bluecosm-saver` in the background, and the settings, which "Settings" in the
  app library and the dock then opens. COSMIC's own panel, dock and launcher go.
- `ujust uninstall-bluecosm-desktop` turns all of it off again and brings COSMIC's own back.

[PERFORMANCE.md](PERFORMANCE.md) has the rules that keep the shell light, and how they are checked.

If the panel or the dock keeps crashing, COSMIC's own comes back by itself until you log in again.

COSMIC's own also come back whenever you log out or restart, and go when you log in. So a system version without
these programs has a panel and a dock too. After a power cut they stay away: log in and out once, or run
`ujust uninstall-bluecosm-desktop`, before you go back to such a version.

## Quick settings

One menu in the top right corner, with a tile for each setting: Wi-Fi, Bluetooth, keyboard light,
microphone, Do Not Disturb and dark mode. Beside them are power off, lock, the menu symbol and the
settings, and below them the lines for volume, screen brightness and power mode. The Wi-Fi tile shows
the name of the network you are connected to. While Wi-Fi is on without a network, its symbol is faint with a
cross, there and in the panel. The panel shows a cable instead if you are connected with one. A VPN that is on has a row under the tiles, with a button
that disconnects it.

A tile has two halves. Click the icon to switch the setting. Click the name, or right-click the tile,
for what belongs to it, such as the networks, which slides in under its row. The last line there opens
the settings page for it. Under the pointer each half says what a click does: "Go offline", or
"3 networks". A tile in one piece only switches. One that is off is a pill, and one that is on a leaf. Click the volume in numbers to choose where sound plays.

Rest the pointer on a button without words to see its name. Icons in buttons and rows move a little under
the pointer, which `src/live.rs` does for all of them.

The menu symbol opens a short list: add or remove settings, and take a screenshot. While you add or
remove, the symbol is a tick, and clicking it finishes. Airplane mode and screenshot start outside
the tiles. Parts your computer doesn't have are left out.

Run `bluecosm-quick-settings` to open it. Run it again, press Escape or click elsewhere to close it.
To open it with a key, add a custom shortcut for that command on the Keyboard page of the settings.

## Panel

`bluecosm-panel` is a panel for COSMIC, made of islands at the edge of the screen. It runs for as long
as the session. Run it a second time to close it.

- On the left are the workspaces. The one in use shows a line for each of its windows, as wide as the
  window and at its height. Click a line to go to its window, or turn the wheel to change workspaces.
- In the middle is the hub, with date and time, the song that plays and a timer that runs.
- Its place also belongs to news for a moment: the volume, the brightness of screen and keyboard, a microphone
  or touchpad that goes off, another keyboard layout, power that is plugged in, a battery that is low, airplane
  mode and Do Not Disturb. The settings of the panel turn that off. Above a window in full screen, only this
  shows.
- Notifications show there too. Point at one to read all of it and to use its buttons, or click it to go to what
  it is about. "+1" says how many others came with it. They are all in the list of the bell.
- On the right are applets and the quick menu. A menu opens from its island, and other applets slide
  in next to its symbols. "Menus" in the settings of the panel is about how the two meet: as one box,
  with the name of the menu beside the symbols, or as two pieces with a gap between them. The hub follows it
  too.

Point at an applet to open its menu. It closes when the pointer leaves. Click the applet, or anywhere in the
menu, to keep it open until you press Escape or click elsewhere. "Open menus" in the settings of the panel
changes this to a click only, and "Hover delay" is how long the pointer has to rest first.

The hub opens in the same way. Point at the symbols beside the clock to change what it shows: music, the
weather, a timer and stopwatch, a to-do list, a shelf for files and what you copied, or your Bluetooth devices.
Behind the clock itself is a month with what there is to do on each day. The arrow keys change the tab, and Space
starts or pauses.

- The hub's own settings are on the Hub tab of the Panel & dock page, and behind the gear in the hub: how
  large it is, which tabs there are and where, what each of them can do, your calendars, and what shows while the
  hub is closed.
- To open the hub with a key, add a custom shortcut for `bluecosm-panel hub` on the Keyboard page of the
  settings. On a workspace without windows, COSMIC gives it the keyboard only after a click.
- Music is what any app plays that other programs can control (MPRIS). Covers show if they are files on the
  computer. Nothing is loaded from the internet.
- The weather comes from [Open-Meteo](https://open-meteo.com), which is free for uses that don't earn money
  (CC BY 4.0). The hub asks it, through `curl`, only while somebody looks at the weather, and at most every half
  hour. It learns the town and nothing else about you.
- Calendars come from the address that nearly every calendar can be subscribed to, or from an `.ics` file. Add
  them on the Hub tab of the settings. The hub only reads them, when somebody looks at the calendar and at most
  every half hour. It knows a year back and two years ahead. The addresses are as good as passwords, so only
  you can read the file with them, `~/.config/bluecosm/calendars.ron`.
- Drag files onto the clock to put them on the shelf. They stay where they are, and the shelf only remembers
  where that is, in `~/.local/state/bluecosm/shelf.ron`. With several displays, the hub opens on the one with the
  window in use. A click opens a file, and you can drag it to another window, which gets a copy.
- What you copied lately is on the shelf too. A click puts it back into the clipboard, or drag it to where it
  belongs. Pinned things stay when you clear the others, but like all of them only until you log out.
- The Bluetooth tab shows how full the batteries are of devices that say so. Click a device to connect or
  disconnect it.
- A timer that ends opens the hub for a moment, with a sound if `sound-theme-freedesktop` and `pw-play` are
  there. It doesn't go on after the panel was closed.
- The to-do list is in `~/.local/state/bluecosm/todo.ron`.

Right-click the panel to arrange it: drag applets to another place, or away from the panel to remove
them. It can also be notches or one line, which it becomes by itself while a window is maximized, and
it can hide. All of this is in `~/.config/bluecosm/panel.ron`.

The status area has the icons of programs that run in the background. A click does what the program
wants, and a right click opens its menu inside the island.

The bell lists the notifications since the panel started. A click on one shows what it is about. Cleared ones
can come back until the menu closes.

The panel receives notifications itself (`src/notify.rs`). COSMIC's own service steps back for that in the
image, as `system/cosmic-notifications.sh` says. Where it doesn't, the bell still lists all of them, COSMIC
shows them, and a click only brings their app to the front, since COSMIC tells apps only what its own panel says.

The clipboard has the last 30 things that you copied, also pictures and files. A click puts one back into
the clipboard. It is kept while the clipboard is in the panel or the shelf in the hub. The things stay in memory only, and passwords from password managers are left out.

The on-screen keyboard is COSMIC's own. Its applet shows and hides it.

COSMIC's own panel should not run at the same edge. "Show keys while Super is held" has no effect yet.

## Dock and launcher

`bluecosm-dock` is both, and runs for as long as the session. Bluecosm's panel starts it.

- The dock has your pinned apps, and those that run. The lines under an app are its windows, and the one in
  use is blue. The line also fills up while an app starts, or while it copies or downloads something, if it
  tells. New notifications show as a number.
- Click an app to start it or go to its window, and again to put the window away. With more windows, each click
  goes to the next. A middle click opens a new window, and a right click shows what else there is.
- Rest the pointer on an app to see its windows, and go along the dock to see those of the others.
- Hold files over the dock, and the apps that can't open them turn pale. Drop them on one that can.
- The Super key opens the launcher, or `bluecosm-dock launcher` does. It finds apps, open windows, files in your
  home folder, settings and switches such as Wi-Fi and dark mode, and works out sums. What you open often
  comes first. The last line searches the web with DuckDuckGo. Nothing goes out before you choose it.
- `bluecosm-dock give-back` brings COSMIC's dock and launcher back.

## Lock screen

`bluecosm-lock` runs for as long as the session and waits for the system to lock the screen: with the
shortcut, when nobody was there for a while, or before the computer sleeps. `bluecosm-lock now` locks too.

- It shows the time, how far the day is and what comes next, the song that plays, and how many notifications
  are new. It shows no words of theirs, and nothing about them in Do Not Disturb.
- Just type the password. It is checked by the same rules as in COSMIC's lock screen (`cosmic-greeter` in
  PAM), so fingers and security keys that work there work here. After five wrong ones in a row it waits for
  half a minute.
- If those rules ask for more, such as a code or a security key, the question shows in place of "Type your
  password".
- It never opens calendars itself. `bluecosm-saver --coming` does, and gives it only times.
- The compositor keeps the screen locked, not this program. If it crashes, nothing can be seen, and it is
  back and locked at once. If it keeps crashing, COSMIC's lock screen takes over.
- On the way out, the clock moves to its place in the panel.

COSMIC's session starts it, as `system/cosmic-greeter.sh` says, but only for those who turned on Bluecosm's
desktop. A change of that counts from the next time you log in. The login screen is still COSMIC's.

## Settings

One window with every page in a quiet sidebar. So far it has these pages:

- Wi-Fi: join, disconnect, forget, and share a network with a QR code
- Bluetooth: pair, connect, rename and forget devices. Others can see the computer only while this
  page is open.
- Network: cable and VPN connections. "Add VPN" takes an OpenVPN or WireGuard file, through `nmcli`.
  OpenVPN also needs `NetworkManager-openvpn`.
- Appearance: light and dark mode, themes, density, frosted glass and window gaps. "Customize" changes
  a theme's colours, corners, fonts and icons. A change shows at once and can be undone for a moment.
- Wallpaper: pictures, colours and slideshows, for all displays or one by one, and a second picture for
  dark mode. Small copies of the pictures are kept in `~/.cache/bluecosm/wallpapers`.
- Sound: volumes, devices and balance, the volume of each app, and the profiles of sound cards. The level
  of the microphone and the sound that tests a side need `pw-cat`, from `pipewire-utils`. Nothing listens
  to the microphone unless this page is open and in use.
- Power & battery: the charge and its last twelve hours, battery health, other devices with a battery, power
  modes, when the screen turns off and the computer sleeps, and the light of a Thelio's power button. The page
  needs UPower, and power-profiles-daemon or system76-power for the modes. `bluecosm-saver` saves power by itself
  once the battery is low, if that is turned on. It has to run as long as the session does. Without it, that only
  works while the page is open.
- Keyboard: input sources, keys with another job, shortcuts, and how held keys repeat. While you type a
  shortcut, it doesn't do anything. The list of layouts comes from `xkeyboard-config`.
- Mouse, touchpad & tablet: speed, buttons, scrolling and taps, each with a drawing of what it does, and
  the screen a drawing tablet uses. The shape of a tablet comes from `libwacom`'s files.
- Notifications: Do Not Disturb, for a while, during quiet hours or while the screen is shared, and how long
  and how many banners show. `bluecosm-saver` turns it on and off, and counts what arrives meanwhile. It uses
  `pw-dump` from `pipewire-utils` to know whether the screen is shared. COSMIC always shows banners next to the
  panel's bell, whatever its setting for that says, so there is no such setting here.
- Apps: which app opens what, by file type too, what starts when you log in, and for Flatpaks what they may use
  and removing them, through `flatpak`. X11 apps have their own page. Flatpak has one permission for sound and
  the microphone, so they share a switch. COSMIC 1.12 can't tell which X11 apps may type for you, so that
  part isn't here yet.
- Time & language: the clock, the time zone and the time in other places, and the languages and the region
  that apps use. The language names come from `iso-codes`. The time zone can follow the computer, which
  asks the system's location service, GeoClue. It needs `system/geoclue.conf`, and `system/time-zone.rules`
  to do that without a password. `bluecosm-saver` looks again every half hour. COSMIC 1.12 doesn't tell apps
  which language comes second, so this page writes the order to `~/.i18n`, which Fedora reads at login.
- Panel & dock: the shape of `bluecosm-panel`, its applets and where they are, and how it looks. Drag an applet to
  another place, or move it with the arrow keys. A click shows what else it can do. The Dock
  tab sets up where the dock is, how it looks and which apps are pinned, and shows it on all displays as it
  will look. The dock can take over how the panel looks, which `~/.config/bluecosm/dock.ron` keeps. With
  COSMIC's own dock, its applets are there too.
- Windows & workspaces: how workspaces lie next to each other on one or more displays, what Super does by itself,
  and how windows get the focus. The pictures above can be tried. The Title bars tab is about the buttons of
  windows, their side, and how title bars look. The window manager from [compositor/](../compositor/README.md)
  draws them. With COSMIC's own, only which buttons there are has an effect on other windows. Apps made for
  GNOME follow through their stylesheet, once they open again.
- Displays: where the displays are next to each other, and the resolution, refresh rate, scale and orientation
  of each, through `cosmic-randr`. Anything that could leave a screen dark goes back after ten seconds unless
  you keep it. `bluecosm-display-numbers` shows which display is which. COSMIC has one brightness for all
  displays, and no night light yet, so that isn't here.
- Users: names, pictures and passwords, who is an administrator, who logs in without a password, and adding
  and removing people. It needs AccountsService. Logging in automatically is a setting of the login screen,
  `/etc/greetd/cosmic-greeter.toml`, which `bluecosm-auto-login` writes. That program belongs in
  `/usr/libexec`, and `system/org.bluecosm.auto-login.policy` in `/usr/share/polkit-1/actions`.
- Updates & storage: updates, the previous version, and unused files that can go. Optional apps are on a page of
  their own, which opens from Apps, with the switch for virtual machines. What needs an administrator goes
  through `/usr/libexec/bluecosm/bluecosm-helper`, which comes with the app in [app/](../app/README.md).
- About: the name of the computer, its hardware and what runs on it. The names of graphics cards come from
  `hwdata` and `libdrm`. Changing the name needs systemd's `hostnamed`.
- Accessibility: pointer size, shake to find, mono audio, magnifier options and the on-screen keyboard

While something connects, a dashed line fills along its row. If it doesn't connect, the row offers to
try again, and its arrow says why.

Both programs take their colours from COSMIC's themes. A theme that keeps COSMIC's own colours gets
Bluecosm's instead.

Apps made for GNOME get the same look while "GNOME apps look like Bluecosm" is on, on the Appearance page.
`bluecosm-saver` writes a stylesheet from the theme in use to `~/.config/gtk-4.0/bluecosm` and
`~/.config/gtk-3.0/bluecosm`, and links `gtk.css` to it. A `gtk.css` of your own steps aside, and comes back
when you turn it off. Flatpaks may read both folders. The first time, the "Bluecosm" icons and Adwaita Sans take
the place of COSMIC's own icons and font, for COSMIC's apps too. Older apps need `adw-gtk3-theme`. The icons are in
`system_files/usr/share/icons/Bluecosm`, and `tools/icons/make.py` makes them.

The terminal Blueshell gets the colours as its themes "Bluecosm Light" and "Bluecosm Dark". It uses them unless it
has settings of its own.

A password for a VPN is asked for each time, unless it is saved with the VPN, and isn't kept.

A page grows with the window, and has two columns once there is room. The window can be as small as 400 by
300. The sidebar folds to its icons with the menu symbol, and on its own in a small window. There it opens
over the page.

"Add network", "Add profile" and the "Settings"
of a connection open `nm-connection-editor`, which is in the image.

Run `bluecosm-settings` to open it, or add `wifi`, `bluetooth`, `network`, `appearance`, `wallpaper`,
`sound`, `power`, `keyboard`, `mouse`, `touchpad`, `tablet`, `notifications`,
`apps`, `time`, `language`, `users`, `updates`, `previous-version`, `storage`, `optional-apps`, `about`,
`panel`, `dock`,
`workspaces`, `windows`, `displays` or `accessibility` for a page. Quick settings opens it
too, if both programs are in the same folder or on the `PATH`.

## Code

All programs share these files:

- `src/kit.rs`: the design kit. Every colour and size is here, and the controls of the menu.
- `src/page.rs`: the controls of settings pages
- `src/columns.rs`: puts the groups of a page in one column or two
- `src/gallery.rs`: the controls for choosing how something looks, such as pictures and colours
- `src/drawing.rs`: small pictures made of rounded shapes
- `src/switch.rs`: the switch
- `src/tile.rs`: a setting in the quick menu, in two halves
- `src/dots.rs`: the dotted line for what you can set, and the dashed one for what you can only read
- `src/symbol.rs`: the menu symbol, and how it changes into a tick
- `src/motion.rs`: movements, and lists that slide open
- `src/spread.rs`: the circle in which a window turns from light to dark
- `src/frost.rs`: asks the compositor to blur what is behind a window
- `src/reveal.rs`: scrolls to what opens on a page
- `src/short.rs`: words that end in "…" if there isn't enough room
- `src/single.rs`: keeps one copy of a program open
- `src/config.rs`: COSMIC's settings files
- `src/themes.rs`: COSMIC's themes, and `src/look.rs` for the colours that follow from one
- `src/gnome.rs`: the look of GNOME's apps, with the stylesheets in `src/gnome/`
- `src/updates.rs`, `src/leftovers.rs`, `src/extras.rs`: updates, unused files and optional apps
- `src/versions.rs`: the controls for those
- `src/day.rs`: when the sun rises and sets
- `src/files.rs`: the system's window for choosing a file
- `src/sound.rs`: COSMIC's sound service
- `src/power.rs`: batteries and power modes, and saving power by itself
- `src/charge.rs`: the controls of the Power & battery page
- `src/keyboard.rs`, `src/shortcuts.rs`: what keys type, and what they do
- `src/seat.rs`: the layout in use, and shortcuts that wait while you type them
- `src/keys.rs`: the controls of the Keyboard page
- `src/pointing.rs`: mice, touchpads and tablets, and COSMIC's settings for them
- `src/hands.rs`: the drawings of the mouse, touchpad and tablet page
- `src/paper.rs`, `src/pen.rs`: the place to try a pen, and how hard it presses
- `src/quiet.rs`: Do Not Disturb, and what turns it on and off
- `src/banners.rs`: COSMIC's settings for banners, and a real one to try them
- `src/clips.rs`: what was copied lately, for the panel
- `src/inbox.rs`: the notifications that arrived, for the panel
- `src/notify.rs`: the service that apps send notifications to
- `src/levels.rs`: how bright the screen and the keyboard are, as soon as that changes
- `src/notices.rs`: the controls of the Notifications page
- `src/mixer.rs`: the controls of the Sound page
- `src/lanes.rs`: the controls of the Panel & dock page, with applets that can be dragged
- `src/dock.rs`: COSMIC's dock, and its settings
- `src/stage.rs` and `src/miniature.rs`: pictures that act out what a setting does
- `src/displays.rs` and `src/arrangement.rs`: the displays, and the drawing of them that can be rearranged.
  `src/display_numbers/` is the program with the large numbers.
- `src/listen.rs`: how loud a microphone hears, and the sound that tests an output, through `pw-cat`
- `src/apps.rs`: the apps that are installed, their icons, and those that start when you log in
- `src/defaults.rs`: which app opens what, in `mimeapps.list`
- `src/flatpak.rs`: what Flatpaks may use, and removing them
- `src/x11.rs`: COSMIC's settings for X11 apps
- `src/shelf.rs`: the controls of the Apps page
- `src/clock.rs`: the clock and its time zone, and COSMIC's settings for how the panel shows them
- `src/region.rs`: languages, and how a region writes dates and numbers
- `src/place.rs`: the time zone where the computer is
- `src/almanac.rs`: the controls of the Time & language page
- `src/accounts.rs`: the people who use this computer, through AccountsService
- `src/auto_login.rs`: who logs in without a password
- `src/people.rs`: the controls of the Users page
- `src/machine.rs`: what this computer is, and its name
- `src/manager.rs`: NetworkManager, and how it tells whether a connection works
- `src/wifi.rs`: Wi-Fi
- `src/network.rs`: cable and VPN
- `src/attempt.rs`: how far connecting is, and why it failed
- `src/bluetooth.rs`: Bluetooth through BlueZ, and its questions when a device pairs
- `src/system.rs`: UPower and COSMIC's settings service, over D-Bus

And each has its own:

- `src/quick_menu.rs`: the quick menu, and `quick_menu/layout.rs` for which settings are in the grid,
  saved in `~/.config/bluecosm`. `src/quick_settings/` is the program that shows only that.
- `src/bar/`: the panel. `faces.rs` has what each applet shows, `menus.rs` their menus, `pointing.rs`
  when those open and close, and `arrange.rs` how it is arranged.
- `src/panel.rs`: what is in the panel and where
- `src/islands.rs`: the islands, how they grow for a menu, the shape of the two, and dragging applets
- `src/applets.rs`, `src/window_lines.rs` and `src/dotted.rs`: what applets are made of
- `src/pops.rs`: what takes the place of the clock for a moment, and `src/stretch.rs` for how wide that gets.
  `src/bar/pops.rs` has what shows when.
- `src/tray.rs`: the icons and menus of the status area
- `src/desk.rs`: workspaces and windows, as the compositor tells
- `src/lock_screen/` and `src/pam.rs`: the lock screen, and how it checks a password
- `src/settings/`: the settings window, with a file for each page

- `system/`: what the programs need from the system, such as their services. `Containerfile` puts it all
  where it goes. Each program in `Cargo.toml` comes along by itself.
- `icons/`: from [Lucide](https://lucide.dev), under the licence in that folder

Build it on Fedora with `cargo build --release`. It needs `cargo`, `gcc`, `pkgconf-pkg-config`,
`libxkbcommon-devel`, `wayland-devel` and `pam-devel`.
