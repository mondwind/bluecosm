//! What the system can have besides itself: optional apps from Flathub and Homebrew, and virtual
//! machines. None of the apps is part of the system image.

use std::path::Path;

use bluecosm_helpers::action::HelperAction;
use libflatpak::{Installation, RefKind, gio::Cancellable, prelude::*};

use crate::system::updates::{Error, helper, run, systemctl};

const BREW_BIN: &str = "/home/linuxbrew/.linuxbrew/bin";
const BREW: &str = "/home/linuxbrew/.linuxbrew/bin/brew";
/// Homebrew keeps a folder here for each app it installed
const CASKS: &str = "/home/linuxbrew/.linuxbrew/Caskroom";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// The app's id
    Flathub(&'static str),
    /// The cask's name and optional linked binary under `BREW_BIN`
    Homebrew {
        cask: &'static str,
        binary: Option<&'static str>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct App {
    pub name: &'static str,
    pub description: &'static str,
    source: Source,
    /// Where the image itself would have this app. It isn't offered a second time then.
    system_copy: Option<&'static str>,
}

const APPS: [App; 5] = [
    App {
        name: "Steam",
        description: "Games from Valve’s store",
        source: Source::Flathub("com.valvesoftware.Steam"),
        system_copy: None,
    },
    App {
        name: "Firefox",
        description: "Mozilla’s web browser",
        source: Source::Flathub("org.mozilla.firefox"),
        system_copy: Some("/usr/bin/firefox"),
    },
    App {
        name: "Brave",
        description: "Web browser that blocks ads and trackers",
        source: Source::Flathub("com.brave.Browser"),
        system_copy: None,
    },
    App {
        name: "Vivaldi",
        description: "Web browser with many ways to arrange tabs",
        source: Source::Flathub("com.vivaldi.Vivaldi"),
        system_copy: None,
    },
    App {
        name: "Zed",
        description: "Fast code editor",
        source: Source::Homebrew {
            cask: "zed",
            binary: Some("zed"),
        },
        system_copy: None,
    },
];

/// Flatpak keeps apps for the whole system apart from those for one user
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    System,
    User,
}

impl Scope {
    pub const ALL: [Scope; 2] = [Scope::System, Scope::User];

    pub fn open(self) -> Result<Installation, libflatpak::glib::Error> {
        match self {
            Scope::System => Installation::new_system(Cancellable::NONE),
            Scope::User => Installation::new_user(Cancellable::NONE),
        }
    }

    pub fn option(self) -> &'static str {
        match self {
            Scope::System => "--system",
            Scope::User => "--user",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A Flatpak may be installed in the system scope, the user scope, or both.
    Flatpak {
        system: bool,
        user: bool,
    },
    Homebrew,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub app: App,
    pub installed: Option<Place>,
}

/// Checks that a Homebrew cask has a real non-hidden version directory with contents, and that any
/// expected binary exists (following symlinks, so dangling links fail).
fn homebrew_installed(casks: &Path, bin: &Path, cask: &str, binary: Option<&str>) -> bool {
    let cask_dir = casks.join(cask);
    let Ok(read_dir) = std::fs::read_dir(cask_dir) else {
        return false;
    };
    let has_version = read_dir.flatten().any(|entry| {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            return false;
        }
        let path = entry.path();
        path.is_dir() && std::fs::read_dir(path).is_ok_and(|mut inner| inner.next().is_some())
    });
    if !has_version {
        return false;
    }
    match binary {
        Some(name) => bin.join(name).is_file(),
        None => true,
    }
}

pub async fn list() -> Result<Vec<Entry>, Error> {
    blocking("Could not read the installed apps", || {
        let mut installed = Vec::new();
        let mut succeeded = 0usize;
        let mut first_error = None;
        for scope in Scope::ALL {
            let result = scope.open().and_then(|installation| {
                installation.list_installed_refs_by_kind(RefKind::App, Cancellable::NONE)
            });
            match result {
                Ok(apps) => {
                    succeeded += 1;
                    installed.extend(
                        apps.iter()
                            .filter_map(|app| Some((app.name()?.to_string(), scope))),
                    );
                }
                Err(err) => {
                    eprintln!("Could not read {scope:?} Flatpak apps: {}", err.message());
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                }
            }
        }
        if succeeded == 0
            && let Some(err) = first_error
        {
            return Err(err);
        }
        Ok(entries(
            &installed,
            |path| Path::new(path).exists(),
            |cask, binary| homebrew_installed(Path::new(CASKS), Path::new(BREW_BIN), cask, binary),
        ))
    })
    .await
}

fn entries(
    installed: &[(String, Scope)],
    exists: impl Fn(&str) -> bool,
    is_homebrew_installed: impl Fn(&str, Option<&str>) -> bool,
) -> Vec<Entry> {
    APPS.into_iter()
        .map(|app| Entry {
            app,
            installed: match app.source {
                Source::Flathub(app_id) => {
                    let system = installed
                        .iter()
                        .any(|(id, scope)| id == app_id && *scope == Scope::System);
                    let user = installed
                        .iter()
                        .any(|(id, scope)| id == app_id && *scope == Scope::User);
                    (system || user).then_some(Place::Flatpak { system, user })
                }
                Source::Homebrew { cask, binary } => {
                    is_homebrew_installed(cask, binary).then_some(Place::Homebrew)
                }
            },
        })
        .filter(|Entry { app, installed }| {
            // Homebrew unpacks itself at the first start, and may not be there yet
            let available = match app.source {
                Source::Flathub(_) => true,
                Source::Homebrew { .. } => exists(BREW),
            };
            installed.is_some() || (available && !app.system_copy.is_some_and(&exists))
        })
        .collect()
}

pub async fn install(app: App) -> Result<(), Error> {
    match app.source {
        Source::Flathub(id) => run("flatpak", &["install", "--system", "-y", "flathub", id]).await,
        Source::Homebrew { cask, .. } => run(BREW, &["install", "--cask", cask]).await,
    }
    .map(drop)
}

/// Keeps the app's own files and settings. Removes dual-scope Flatpaks from every scope present.
pub async fn remove(app: App, place: Place) -> Result<(), Error> {
    match (app.source, place) {
        (Source::Homebrew { cask, .. }, _) => {
            run(BREW, &["uninstall", "--cask", cask]).await.map(drop)
        }
        (Source::Flathub(id), Place::Flatpak { system, user }) => {
            let mut errors = Vec::new();
            for (present, scope) in [(system, Scope::System), (user, Scope::User)] {
                if !present {
                    continue;
                }
                if let Err(Error::Failed(msg)) =
                    run("flatpak", &["uninstall", scope.option(), "-y", id]).await
                {
                    errors.push(msg);
                }
            }
            if errors.is_empty() {
                Ok(())
            } else {
                Err(Error::Failed(errors.join("; ")))
            }
        }
        (Source::Flathub(_), Place::Homebrew) => Ok(()),
    }
}

/// Runs calls to Flatpak's library, which wait for the disk, away from the window
pub async fn blocking<T: Send + 'static>(
    failure: &'static str,
    work: impl FnOnce() -> Result<T, libflatpak::glib::Error> + Send + 'static,
) -> Result<T, Error> {
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(Error::Failed(format!("{failure}: {}", error.message()))),
        Err(error) => Err(Error::Failed(format!("{failure}: {error}"))),
    }
}

/// Whether virtual machines are switched on, or `None` if the image doesn't have them
pub async fn virtual_machines() -> Option<bool> {
    let output = systemctl(&["is-enabled", "virtqemud.service"]).await.ok()?;
    match output.stdout.trim_ascii() {
        b"enabled" => Some(true),
        b"" | b"not-found" => None,
        _ => Some(false),
    }
}

/// Returns the setting as it is afterwards, or the old one if somebody closed the prompt
pub async fn set_virtual_machines(on: bool) -> (Option<bool>, Option<Error>) {
    // They would keep running, with nothing left to control them
    let error = if !on && has_running_machines().await {
        Some(Error::Failed(
            "Shut down your virtual machines first, then switch this off.".to_owned(),
        ))
    } else {
        let action = if on {
            HelperAction::VirtualMachinesOn
        } else {
            HelperAction::VirtualMachinesOff
        };
        helper(action).await.err()
    };
    (virtual_machines().await, error)
}

async fn has_running_machines() -> bool {
    // Reading only, so without a password
    let list = &["--readonly", "--connect=qemu:///system", "list", "--name"];
    run("virsh", list)
        .await
        .is_ok_and(|names| !names.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_installed_apps_including_dual_scope() {
        let installed = [
            ("com.brave.Browser".to_owned(), Scope::User),
            ("com.vivaldi.Vivaldi".to_owned(), Scope::System),
            ("com.vivaldi.Vivaldi".to_owned(), Scope::User),
        ];
        let entries = entries(&installed, |path| path == BREW, |_, _| false);
        assert_eq!(entries.len(), APPS.len());
        for entry in entries {
            let expected = match entry.app.name {
                "Brave" => Some(Place::Flatpak {
                    system: false,
                    user: true,
                }),
                "Vivaldi" => Some(Place::Flatpak {
                    system: true,
                    user: true,
                }),
                _ => None,
            };
            assert_eq!(entry.installed, expected);
        }
    }

    #[test]
    fn leaves_out_apps_the_image_has() {
        let has_firefox = |path: &str| path == "/usr/bin/firefox";
        let names = |entries: Vec<Entry>| entries.iter().map(|e| e.app.name).collect::<Vec<_>>();
        assert!(!names(entries(&[], has_firefox, |_, _| false)).contains(&"Firefox"));
        // Still listed when the Flatpak is there too, so that it can be removed
        let both = [("org.mozilla.firefox".to_owned(), Scope::System)];
        assert!(names(entries(&both, has_firefox, |_, _| false)).contains(&"Firefox"));
    }

    #[test]
    fn needs_homebrew_for_its_apps() {
        let zed = |exists: fn(&str) -> bool, installed: bool| {
            let mut entries =
                entries(&[], exists, |cask, _| installed && cask == "zed").into_iter();
            entries.find(|entry| entry.app.name == "Zed")
        };
        assert_eq!(zed(|_| false, false), None);
        assert_eq!(zed(|path| path == BREW, false).unwrap().installed, None);
        assert_eq!(
            zed(|path| path == BREW, true).unwrap().installed,
            Some(Place::Homebrew)
        );
    }

    #[test]
    fn checks_real_homebrew_version_dir_and_binary() {
        let root =
            std::env::temp_dir().join(format!("bluecosm-extras-brew-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let casks = root.join("Caskroom");
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();

        // Missing cask dir
        assert!(!homebrew_installed(&casks, &bin, "zed", Some("zed")));

        // Empty cask dir
        let zed_cask = casks.join("zed");
        std::fs::create_dir_all(&zed_cask).unwrap();
        assert!(!homebrew_installed(&casks, &bin, "zed", Some("zed")));

        // Hidden .metadata dir only
        std::fs::create_dir_all(zed_cask.join(".metadata")).unwrap();
        std::fs::write(zed_cask.join(".metadata/info.json"), "{}").unwrap();
        assert!(!homebrew_installed(&casks, &bin, "zed", Some("zed")));

        // Empty version dir
        let ver = zed_cask.join("1.0.0");
        std::fs::create_dir_all(&ver).unwrap();
        assert!(!homebrew_installed(&casks, &bin, "zed", Some("zed")));

        // Non-empty version dir, missing binary
        let app_bin = ver.join("zed");
        std::fs::write(&app_bin, "bin").unwrap();
        assert!(!homebrew_installed(&casks, &bin, "zed", Some("zed")));
        assert!(homebrew_installed(&casks, &bin, "zed", None));

        // Broken symlink binary
        let link = bin.join("zed");
        std::os::unix::fs::symlink(ver.join("missing"), &link).unwrap();
        assert!(!homebrew_installed(&casks, &bin, "zed", Some("zed")));

        // Valid symlink binary
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(&app_bin, &link).unwrap();
        assert!(homebrew_installed(&casks, &bin, "zed", Some("zed")));

        std::fs::remove_dir_all(&root).unwrap();
    }
}
