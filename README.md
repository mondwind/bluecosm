# Bluecosm

A lean, atomic, Rust-first Fedora desktop built on `bootc`. Bluecosm ships its own native Wayland desktop shell—written in Rust on standard [iced](https://iced.rs)—on top of COSMIC's compositor and session services, while keeping stock `COSMIC` untouched as a fallback session.

> **Status:** Active pre-release (`ghcr.io/mondwind/bluecosm:testing`). Expect breaking changes while the long-term architecture settles.

![Bluecosm desktop in dark mode with floating island panel, dock, and the Music Hub open](shell/screenshots/desktop-dark.webp)

## Screenshots

| Light Mode Desktop | Lock Screen |
| :---: | :---: |
| ![Bluecosm desktop in light mode](shell/screenshots/desktop-light.webp) | ![Bluecosm lock screen with clock, day timeline, password line, and media controls](shell/screenshots/lock-screen.webp) |

| Hub: Weather | Settings: Live Title-Bar Preview |
| :---: | :---: |
| ![Bluecosm Hub showing hourly weather forecast](shell/screenshots/hub-weather.webp) | ![Bluecosm Settings showing live title-bar button styles](shell/screenshots/settings-title-bars.webp) |

![Bluecosm Quick Settings in dark mode, expanded Wi-Fi view, edit mode, and light mode](shell/screenshots/quick-settings.png)
*Quick Settings: dark and light modes, inline Wi-Fi list, and customizable tile grid.*

<details>
<summary>More screenshots: Panel shapes, Hub, Launcher, Notifications, Updates &amp; Apps</summary>

![Bluecosm panel in islands, notches, and full-width bar modes](shell/screenshots/panel-shapes.webp)
*Panel shapes: floating islands, edge notches, and full-width bar (switches automatically when a window maximizes).*

| Hub: Calendar &amp; To-dos | Hub: Timer |
| :---: | :---: |
| ![Bluecosm Hub month calendar and agenda](shell/screenshots/hub-calendar.webp) | ![Bluecosm Hub timer with dotted slider](shell/screenshots/hub-timer.webp) |

| Launcher | Inline Notification |
| :---: | :---: |
| ![Bluecosm launcher finding files, apps, and web search](shell/screenshots/launcher.webp) | ![Bluecosm notification expanding from the clock area](shell/screenshots/notification.webp) |

| Settings: Atomic Updates &amp; Rollback | Bazaar (Unified GNOME/GTK Theme) |
| :---: | :---: |
| ![Bluecosm Settings Updates and storage page](shell/screenshots/settings-updates.webp) | ![Bazaar app store styled with Bluecosm's theme](shell/screenshots/bazaar.webp) |

| Blueshell Terminal with Yazi |
| :---: |
| ![Blueshell terminal running Yazi with inline image preview](shell/screenshots/blueshell.webp) |

</details>

## Design Language

Bluecosm's shell shares a single surface, accent, and set of controls across every component:

- **The clock is a place:** Hovering or clicking opens the 7-tab Hub, and volume/brightness bars or incoming notifications temporarily take its place instead of spawning floating pop-up boxes elsewhere.
- **Dots mean you can set it; dashes only report:** Dotted tracks are interactive controls (volume, timer, power mode, pointer size, password entry); dashed tracks are read-only meters (battery, disk).
- **Leaf and pill:** Quick-settings tiles change silhouette when active (leaf = on, pill = off) so state reads without relying on color alone.
- **A line for each window:** Workspaces and dock icons show short lines for open windows, with the active window highlighted in blue.
- **Live settings previews:** Settings pages act out changes directly at the top of the page—title bars, pointer behavior, displays, date formats—as you adjust them.
- **One wave:** The music playback wave in the Hub is the single decorative shape in the system.

## Goals & Architecture

- **Native session, clean boundaries:** `Bluecosm` is the default Wayland session (`Name=Bluecosm`). It scopes its wrappers and desktop overrides to the session's `PATH` (`/usr/libexec/bluecosm/session-bin`) and `XDG_DATA_DIRS` (`/usr/share/bluecosm/session`), leaving `/usr/bin/cosmic-*` unmodified (`rpm -V` clean) and stock `COSMIC` intact in the login screen.
- **Light at rest:** The shell is strictly event-driven—file watches, D-Bus signals, and Wayland events instead of polling loops. `clippy.toml` forbids periodic timers unless justified, animations run on display frames and stop at rest, `view()` performs no file I/O, and `checks/at-rest.sh` enforces wakeup, CPU, and draw budgets on every shell PR. See [shell/PERFORMANCE.md](shell/PERFORMANCE.md).
- **Cohesive look across apps:** A lightly patched `cosmic-comp` ([compositor/](compositor/README.md)) draws Bluecosm's custom window title bars, while `bluecosm-saver` keeps GNOME/GTK 3 & 4 apps, the `Bluecosm` icon theme, `Adwaita Sans`, and the Blueshell terminal aligned with the active palette.
- **Rust-first & security-hardened:**
  - 11-crate Rust 2024 workspace with strict lints (`unwrap_used`, `todo`, `dbg_macro`, and `undocumented_unsafe_blocks` denied).
  - Privileged operations are isolated in GUI-free Polkit helpers (`bluecosm-helper`, `bluecosm-auto-login`).
  - Lock-screen PAM authentication runs inside a short-lived, zeroized worker subprocess (`bluecosm-pam-worker`, `RLIMIT_CORE=0`); `bluecosm-lock` never links `libpam` directly and stays offline.
  - Rust userland tools ship out of the box: `uutils-coreutils` (retaining GNU `cp`, `mv`, and `rm` for FAT/race safety), `sudo-rs`, `eza`, `bat`, `ripgrep`, `fd`, and `zoxide`.
  - Signed OCI images verified with `cosign` under a default-reject container signature policy.
- **Self-recovering & atomic:** Built-in crash fallbacks hand over to COSMIC's compositor, panel, lock screen, or launcher if a component fails repeatedly. System, Flatpak, and Homebrew updates run automatically via `uupd`, with instant rollback via Settings or `ujust rollback`.
- **Localized from the start:** UI strings use Project Fluent (`en`, `de`, plus a `qps-ploc` pseudo-locale for QA) compiled directly into the binaries via `rust-embed`, paired with ICU4X locale formatting for dates, times, and numbers ([i18n/GLOSSARY.md](i18n/GLOSSARY.md)).

## What's Included

- **Base image:** `quay.io/fedora-remix-atomic-desktops-preview/cosmic:45`
- **Published image:** `ghcr.io/mondwind/bluecosm:testing` (built on every change to `main` and every Monday)
- **Bluecosm shell ([shell/README.md](shell/README.md)):**
  - **Panel & Hub** (`bluecosm-panel`): floating islands, notches, or full-width bar; workspace window lines, inline OSD & notification server, status tray, and a 7-tab Hub (music, weather, calendar/agenda, timer/stopwatch, to-do list, file/clipboard shelf, Bluetooth).
  - **Dock & Launcher** (`bluecosm-dock`): pinned and running apps, window previews, drag-and-drop file targeting, and an instant launcher for apps, windows, files, settings, toggles, math, and optional web search.
  - **Quick Settings** (`bluecosm-quick-settings`): compact tile grid for Wi-Fi, Bluetooth, microphone, keyboard backlight, Do Not Disturb, dark mode, volume, brightness, and power profiles.
  - **Lock Screen** (`bluecosm-lock`): compositor-enforced Wayland session lock with PAM worker isolation.
  - **Settings** (`bluecosm-settings`): responsive 20+ page settings app covering hardware, networking, appearance, title bars, displays, users/auto-login, atomic OS updates & rollback, storage cleanup, and optional apps/VMs.
  - **Background daemon** (`bluecosm-saver`): low-battery power saving, quiet hours & screen-share Do Not Disturb, GeoClue time zone updates, and GNOME/GTK theming.
- **Apps & developer tools:**
  - Flatpaks from [Flathub](https://flathub.org) and [FlatPark](https://flatpark.org), with **Bazaar** (app store) and **Blueshell** (container-aware terminal) preinstalled on first start.
  - Built-in **Homebrew** for CLI tools (`brew install <tool>`), plus optional **Zed** and **QEMU / libvirt / Virtual Machine Manager** toggles in Settings (switched off by default).
  - Optional [Starship](https://starship.rs) prompt (`ujust install-starship`) and `ujust` helpers (`update`, `rollback`, `toggle-updates`, `status`, `toggle-rust-shell`).

## Repository Layout

| Path | Contents |
| --- | --- |
| `crates/` | 11-crate Rust 2024 workspace (`bluecosm-core`, `bluecosm-ui`, `bluecosm-shell`, `bluecosm-helpers`, `bluecosm-panel`, `bluecosm-dock`, `bluecosm-lock`, `bluecosm-quick-settings`, `bluecosm-settings`, `bluecosm-display-numbers`, `bluecosm-saver`) |
| `shell/` | Native Wayland session entrypoint, session-scoped wrappers, systemd user units, shell `Containerfile`, [PERFORMANCE.md](shell/PERFORMANCE.md), and [shell/README.md](shell/README.md) |
| `compositor/` | Minimal `cosmic-comp` patch, custom title bars, OSD suppression, and crash-fallback wrapper ([compositor/README.md](compositor/README.md)) |
| `build_files/` & `system_files/` | `bootc` image build scripts, build-time verification tests (`build_files/tests.sh`), Flatpak remotes/preinstalls, and `ujust` recipes |
| `i18n/` | Localization glossary and conventions ([i18n/GLOSSARY.md](i18n/GLOSSARY.md)) |
| `checks/` & `tests/` | Automated at-rest wakeup/draw checks (`checks/at-rest.sh`) and VM integration tests (`tests/vm.sh`) |

## Installing

Run the **Build disk images** GitHub Actions workflow, download the `anaconda-iso` artifact, and write it to a USB stick. Installing erases the target disk.

To switch an existing `bootc` system to Bluecosm:

```sh
sudo bootc switch --enforce-container-sigpolicy ghcr.io/mondwind/bluecosm:testing
```

## Trying It in a VM & Developing

Full setup instructions—including the `bluecosm` development toolbox, local image builds, and VM testing (`just vm-new`, `just vm-show`, `just vm-test`)—are in [docs/dev-environment.md](docs/dev-environment.md).

## License

Bluecosm's Rust workspace crates are licensed under `GPL-3.0-only`. The OS image scaffolding is based on Universal Blue's [image-template](https://github.com/ublue-os/image-template) (`Apache-2.0`).
