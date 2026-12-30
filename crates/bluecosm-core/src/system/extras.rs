//! What the system can have besides itself: optional apps from Flathub and Homebrew, and virtual
//! machines. None of the apps is part of the system image.

use std::path::Path;

use bluecosm_helpers::action::HelperAction;
use libflatpak::{Installation, RefKind, gio::Cancellable, prelude::*};

use crate::system::updates::{Error, helper, run, systemctl};

const BREW: &str = "/home/linuxbrew/.linuxbrew/bin/brew";
/// Homebrew keeps a folder here for each app it installed
const CASKS: &str = "/home/linuxbrew/.linuxbrew/Caskroom";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// The app's id
    Flathub(&'static str),
    /// The cask's name
    Homebrew(&'static str),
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
        source: Source::Homebrew("zed"),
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
    Flatpak(Scope),
    Homebrew,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub app: App,
    pub installed: Option<Place>,
}

pub async fn list() -> Result<Vec<Entry>, Error> {
    blocking("Could not read the installed apps", || {
        let mut installed = Vec::new();
        for scope in Scope::ALL {
            let apps = scope
                .open()?
                .list_installed_refs_by_kind(RefKind::App, Cancellable::NONE)?;
            installed.extend(
                apps.iter()
                    .filter_map(|app| Some((app.name()?.to_string(), scope))),
            );
        }
        Ok(entries(&installed, |path| Path::new(path).exists()))
    })
    .await
}

fn entries(installed: &[(String, Scope)], exists: impl Fn(&str) -> bool) -> Vec<Entry> {
    APPS.into_iter()
        .map(|app| Entry {
            app,
            installed: match app.source {
                Source::Flathub(app_id) => installed
                    .iter()
                    .find(|(id, _)| id == app_id)
                    .map(|(_, scope)| Place::Flatpak(*scope)),
                Source::Homebrew(cask) => {
                    exists(&format!("{CASKS}/{cask}")).then_some(Place::Homebrew)
                }
            },
        })
        .filter(|Entry { app, installed }| {
            // Homebrew unpacks itself at the first start, and may not be there yet
            let available = match app.source {
                Source::Flathub(_) => true,
                Source::Homebrew(_) => exists(BREW),
            };
            installed.is_some() || (available && !app.system_copy.is_some_and(&exists))
        })
        .collect()
}

pub async fn install(app: App) -> Result<(), Error> {
    match app.source {
        Source::Flathub(id) => run("flatpak", &["install", "--system", "-y", "flathub", id]).await,
        Source::Homebrew(cask) => run(BREW, &["install", "--cask", cask]).await,
    }
    .map(drop)
}

/// Keeps the app's own files and settings
pub async fn remove(app: App, place: Place) -> Result<(), Error> {
    match (app.source, place) {
        (Source::Homebrew(cask), _) => run(BREW, &["uninstall", "--cask", cask]).await,
        (Source::Flathub(id), Place::Flatpak(scope)) => {
            run("flatpak", &["uninstall", scope.option(), "-y", id]).await
        }
        (Source::Flathub(_), Place::Homebrew) => return Ok(()),
    }
    .map(drop)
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
    fn finds_installed_apps() {
        let installed = [("com.brave.Browser".to_owned(), Scope::User)];
        let entries = entries(&installed, |path| path == BREW);
        assert_eq!(entries.len(), APPS.len());
        for entry in entries {
            let expected = (entry.app.name == "Brave").then_some(Place::Flatpak(Scope::User));
            assert_eq!(entry.installed, expected);
        }
    }

    #[test]
    fn leaves_out_apps_the_image_has() {
        let has_firefox = |path: &str| path == "/usr/bin/firefox";
        let names = |entries: Vec<Entry>| entries.iter().map(|e| e.app.name).collect::<Vec<_>>();
        assert!(!names(entries(&[], has_firefox)).contains(&"Firefox"));
        // Still listed when the Flatpak is there too, so that it can be removed
        let both = [("org.mozilla.firefox".to_owned(), Scope::System)];
        assert!(names(entries(&both, has_firefox)).contains(&"Firefox"));
    }

    #[test]
    fn needs_homebrew_for_its_apps() {
        let zed = |exists: fn(&str) -> bool| {
            let mut entries = entries(&[], exists).into_iter();
            entries.find(|entry| entry.app.name == "Zed")
        };
        assert_eq!(zed(|_| false), None);
        assert_eq!(zed(|path| path == BREW).unwrap().installed, None);
        let installed = zed(|path| path == BREW || path.ends_with("/Caskroom/zed"));
        assert_eq!(installed.unwrap().installed, Some(Place::Homebrew));
    }
}
