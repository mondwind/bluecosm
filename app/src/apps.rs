// SPDX-License-Identifier: GPL-3.0-only
//! The optional apps, all from Flathub. None of them is part of the system image.

use crate::system::{Error, run};
use libflatpak::gio::Cancellable;
use libflatpak::prelude::*;
use libflatpak::{Installation, RefKind};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct App {
    pub name: &'static str,
    pub description: &'static str,
    id: &'static str,
    /// Where the image itself would have this app. It isn't offered a second time then.
    system_copy: Option<&'static str>,
}

const APPS: [App; 4] = [
    App {
        name: "Steam",
        description: "Games from Valve's store",
        id: "com.valvesoftware.Steam",
        system_copy: None,
    },
    App {
        name: "Firefox",
        description: "Mozilla's web browser",
        id: "org.mozilla.firefox",
        system_copy: Some("/usr/bin/firefox"),
    },
    App {
        name: "Brave",
        description: "Web browser that blocks ads and trackers",
        id: "com.brave.Browser",
        system_copy: None,
    },
    App {
        name: "Vivaldi",
        description: "Web browser with many ways to arrange tabs",
        id: "com.vivaldi.Vivaldi",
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
pub struct Entry {
    pub app: App,
    pub installed: Option<Scope>,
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
            installed: installed
                .iter()
                .find(|(id, _)| id == app.id)
                .map(|(_, scope)| *scope),
        })
        .filter(|entry| entry.installed.is_some() || !entry.app.system_copy.is_some_and(&exists))
        .collect()
}

pub async fn install(app: App) -> Result<(), Error> {
    run("flatpak", &["install", "--system", "-y", "flathub", app.id]).await?;
    Ok(())
}

/// Keeps the app's own files and settings
pub async fn remove(app: App, scope: Scope) -> Result<(), Error> {
    run("flatpak", &["uninstall", scope.option(), "-y", app.id]).await?;
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_installed_apps() {
        let installed = [("com.brave.Browser".to_owned(), Scope::User)];
        let entries = entries(&installed, |_| false);
        assert_eq!(entries.len(), APPS.len());
        for entry in entries {
            let expected = (entry.app.name == "Brave").then_some(Scope::User);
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
}
