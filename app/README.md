# Bluecosm app

Updates the system, goes back to the previous version, installs a few optional apps and
removes what nothing uses any more. Built with
[libcosmic](https://github.com/pop-os/libcosmic).

![The Updates page](screenshots/updates.png)

| File | What it does |
| - | - |
| `src/main.rs` | The window and its four pages |
| `src/system.rs` | Reads bootc's status and starts updates, rollbacks and restarts |
| `src/apps.rs` | The optional apps from Flathub. To offer another one, add it to `APPS` |
| `src/cleanup.rs` | Finds unused Flatpak runtimes and unnamed podman images, and removes them |
| `src/helper.rs` | `bluecosm-helper`, the only part that runs as root. It accepts five fixed words and refuses everything else |
| `data/` | Icon, menu entry, and the polkit rules that decide what asks for a password |

"Update now" starts Universal Blue's `uupd`, which updates the system and Flatpak apps.

GitHub builds the app when something in this folder changes. From `main` it goes to
`ghcr.io/mondwind/bluecosm-app`, laid out as it goes into the image.
