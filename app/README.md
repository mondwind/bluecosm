# Bluecosm app

Updates the system and goes back to the previous version. Built with
[libcosmic](https://github.com/pop-os/libcosmic).

![The Updates page](screenshots/updates.png)

| File | What it does |
| - | - |
| `src/main.rs` | The window: the Updates and Rollback pages |
| `src/system.rs` | Reads bootc's status and starts updates, rollbacks and restarts |
| `src/helper.rs` | `bluecosm-helper`, the only part that runs as root. It accepts five fixed words and refuses everything else |
| `data/` | Icon, menu entry, and the polkit rules that decide what asks for a password |

"Update now" starts Universal Blue's `uupd`, which updates the system and Flatpak apps.

GitHub builds the app when something in this folder changes. From `main` it goes to
`ghcr.io/mondwind/bluecosm-app`, laid out as it goes into the image.
