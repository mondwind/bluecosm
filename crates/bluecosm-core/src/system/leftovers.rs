//! Finds what nothing uses any more, and removes exactly that.

use libflatpak::{gio::Cancellable, prelude::*};
use serde::Deserialize;

use crate::system::extras::{Scope, blocking};
use crate::system::updates::{Error, run};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runtime {
    pub name: String,
    pub version: String,
    pub size: u64,
    /// The full name that the flatpak command takes
    reference: String,
    scope: Scope,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leftovers {
    /// Parts of Flatpak that no installed app needs
    pub runtimes: Vec<Runtime>,
    pub images: Images,
}

/// Container images without a name that no container uses, which building images leaves behind
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Images {
    pub count: usize,
    /// Images can share parts, so removing them may free less
    pub size: u64,
}

impl Leftovers {
    pub fn is_empty(&self) -> bool {
        self.runtimes.is_empty() && self.images.count == 0
    }

    pub fn size(&self) -> u64 {
        self.runtimes
            .iter()
            .map(|runtime| runtime.size)
            .sum::<u64>()
            + self.images.size
    }
}

/// The room on the disk with the user's files
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub free: u64,
    pub all: u64,
}

impl Room {
    pub fn read() -> Option<Self> {
        let home = std::env::var_os("HOME")?;
        let disk = rustix::fs::statvfs(std::path::Path::new(&home)).ok()?;
        Some(Self {
            free: disk.f_bavail * disk.f_frsize,
            all: disk.f_blocks * disk.f_frsize,
        })
        .filter(|room| room.all > 0)
    }

    pub fn used(self) -> f32 {
        1.0 - self.free as f32 / self.all as f32
    }
}

pub async fn find() -> Result<Leftovers, Error> {
    let runtimes = blocking("Could not look for unused Flatpak parts", || {
        let mut runtimes = Vec::new();
        for scope in Scope::ALL {
            let unused = scope.open()?.list_unused_refs(None, Cancellable::NONE)?;
            runtimes.extend(unused.iter().filter_map(|runtime| {
                Some(Runtime {
                    name: runtime
                        .appdata_name()
                        .or_else(|| runtime.name())?
                        .to_string(),
                    version: runtime.branch()?.to_string(),
                    size: runtime.installed_size(),
                    reference: runtime.format_ref()?.to_string(),
                    scope,
                })
            }));
        }
        runtimes.sort_by_key(|runtime| std::cmp::Reverse(runtime.size));
        Ok(runtimes)
    })
    .await?;
    // Without podman there are no images either
    let images = run(
        "podman",
        &["images", "--filter=dangling=true", "--format=json"],
    )
    .await
    .map(|json| parse_images(&json))
    .unwrap_or_default();
    Ok(Leftovers { runtimes, images })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PodmanImage {
    size: u64,
    #[serde(default)]
    containers: i64,
}

fn parse_images(json: &str) -> Images {
    let images: Vec<PodmanImage> = serde_json::from_str(json).unwrap_or_default();
    let unused = images.iter().filter(|image| image.containers <= 0);
    Images {
        count: unused.clone().count(),
        size: unused.map(|image| image.size).sum(),
    }
}

/// Removes what `find` returned, and nothing that became unused since
pub async fn remove(leftovers: Leftovers) -> Result<(), Error> {
    for scope in Scope::ALL {
        let references: Vec<&str> = leftovers
            .runtimes
            .iter()
            .filter(|runtime| runtime.scope == scope)
            .map(|runtime| runtime.reference.as_str())
            .collect();
        if !references.is_empty() {
            let mut args = vec!["uninstall", scope.option(), "-y"];
            args.extend(references);
            run("flatpak", &args).await?;
        }
    }
    if leftovers.images.count > 0 {
        run("podman", &["image", "prune", "--force"]).await?;
    }
    Ok(())
}

/// 1234567890 as "1.2 GB"
pub fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["bytes", "kB", "MB"] {
        if value < 999.5 {
            return format!("{value:.0} {unit}");
        }
        value /= 1000.0;
    }
    format!("{value:.1} GB")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_unused_images() {
        let json = r#"[
            {"Id":"a","Size":1000,"Containers":0,"Dangling":true},
            {"Id":"b","Size":500,"Containers":1,"Dangling":true},
            {"Id":"c","Size":200,"Dangling":true}]"#;
        let expected = Images {
            count: 2,
            size: 1200,
        };
        assert_eq!(parse_images(json), expected);
        assert_eq!(parse_images("[]"), Images::default());
        assert_eq!(parse_images("null"), Images::default());
    }

    #[test]
    fn writes_sizes_for_people() {
        assert_eq!(size(0), "0 bytes");
        assert_eq!(size(4_200), "4 kB");
        assert_eq!(size(999_600), "1 MB");
        assert_eq!(size(999_999_999), "1.0 GB");
        assert_eq!(size(1_234_567_890), "1.2 GB");
    }
}
