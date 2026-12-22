// SPDX-License-Identifier: GPL-3.0-only
//! What the app knows about the system, and the commands it runs.

use serde::Deserialize;
use tokio::process::Command;

const HELPER: &str = "/usr/libexec/bluecosm/bluecosm-helper";
/// Starting this one needs no password; uupd's own polkit rule allows it.
const UPDATE_SERVICE: &str = "uupd-manual.service";
const AUTOMATIC_SERVICE: &str = "uupd.service";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub name: String,
    pub built: String,
    pub image: String,
    pub digest: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub booted: Option<Version>,
    pub staged: Option<Version>,
    pub previous: Option<Version>,
    /// Found online, but not downloaded yet
    pub available: Option<Version>,
    pub rollback_queued: bool,
}

impl Status {
    /// An image from this PC's own podman, as in the test VM. bootc finds no updates for it.
    pub fn is_local(&self) -> bool {
        self.booted
            .as_ref()
            .is_some_and(|version| version.image.starts_with("localhost/"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The password prompt was closed
    Cancelled,
    Failed(String),
}

// The parts of `bootc status --format=json` that the app uses

#[derive(Deserialize)]
struct Host {
    status: HostStatus,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostStatus {
    staged: Option<BootEntry>,
    booted: Option<BootEntry>,
    rollback: Option<BootEntry>,
    #[serde(default)]
    rollback_queued: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BootEntry {
    image: Option<Image>,
    cached_update: Option<Image>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Image {
    image: Reference,
    version: Option<String>,
    timestamp: Option<String>,
    image_digest: String,
}

#[derive(Deserialize)]
struct Reference {
    image: String,
}

impl From<Image> for Version {
    fn from(image: Image) -> Self {
        let digest = image.image_digest;
        let short = digest.trim_start_matches("sha256:").chars().take(12);
        Version {
            name: image.version.unwrap_or_else(|| short.collect()),
            built: image
                .timestamp
                .as_deref()
                .map(local_time)
                .unwrap_or_default(),
            image: image.image.image,
            digest,
        }
    }
}

/// "2026-12-22T17:04:30Z" as "22 December 2026, 18:04" in the PC's time zone
fn local_time(timestamp: &str) -> String {
    match timestamp.parse::<jiff::Timestamp>() {
        Ok(time) => time
            .to_zoned(jiff::tz::TimeZone::system())
            .strftime("%-d %B %Y, %H:%M")
            .to_string(),
        Err(_) => timestamp.to_owned(),
    }
}

pub fn parse_status(json: &str) -> Result<Status, Error> {
    let host: Host = serde_json::from_str(json)
        .map_err(|error| Error::Failed(format!("Could not read the system status: {error}")))?;
    let version = |entry: Option<BootEntry>| entry.and_then(|entry| entry.image).map(Version::from);

    let mut booted = host.status.booted;
    let available = booted
        .as_mut()
        .and_then(|entry| entry.cached_update.take())
        .map(Version::from);
    let booted = version(booted);
    let staged = version(host.status.staged);
    // bootc keeps the last update it saw, even once that one is running or downloaded
    let known = |update: &Version| {
        [&booted, &staged]
            .into_iter()
            .flatten()
            .any(|version| version.digest == update.digest)
    };
    Ok(Status {
        available: available.filter(|update| !known(update)),
        previous: version(host.status.rollback),
        rollback_queued: host.status.rollback_queued,
        booted,
        staged,
    })
}

async fn helper(action: &str) -> Result<String, Error> {
    let output = Command::new("pkexec")
        .args([HELPER, action])
        .output()
        .await
        .map_err(|error| Error::Failed(format!("Could not start pkexec: {error}")))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    // pkexec: 126 is a closed password prompt
    if output.status.code() == Some(126) {
        return Err(Error::Cancelled);
    }
    Err(Error::Failed(last_line(&output.stderr)))
}

fn last_line(output: &[u8]) -> String {
    String::from_utf8_lossy(output)
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("The command failed without a message.")
        .to_owned()
}

pub async fn status() -> Result<Status, Error> {
    parse_status(&helper("status").await?)
}

/// Looks for an update online without downloading it
pub async fn check() -> Result<Status, Error> {
    helper("check").await?;
    status().await
}

/// Queues the previous version for the next start, or undoes that
pub async fn rollback() -> Result<Status, Error> {
    helper("rollback").await?;
    status().await
}

/// Downloads updates for the system and Flatpaks. Starting a service that is already
/// running waits for it, so this also picks up an update that was started earlier.
pub async fn update() -> Result<Status, Error> {
    let service = if is_running(AUTOMATIC_SERVICE).await {
        AUTOMATIC_SERVICE
    } else {
        UPDATE_SERVICE
    };
    let output = systemctl(&["start", service]).await?;
    if !output.status.success() {
        return Err(Error::Failed(format!(
            "The update didn't finish. Details: journalctl -eu {service}"
        )));
    }
    status().await
}

pub async fn is_updating() -> bool {
    is_running(UPDATE_SERVICE).await || is_running(AUTOMATIC_SERVICE).await
}

async fn is_running(service: &str) -> bool {
    // These services are "activating" for as long as they run
    systemctl(&["show", "--property=ActiveState", "--value", service])
        .await
        .is_ok_and(|output| output.stdout.trim_ascii() == b"activating")
}

pub async fn automatic_updates() -> bool {
    systemctl(&["is-enabled", "--quiet", "uupd.timer"])
        .await
        .is_ok_and(|output| output.status.success())
}

/// Returns the setting as it is afterwards, which is the old one if the prompt was closed
pub async fn set_automatic_updates(on: bool) -> (bool, Option<Error>) {
    let result = helper(if on { "updates-on" } else { "updates-off" }).await;
    (automatic_updates().await, result.err())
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

/// Returns the setting as it is afterwards, as with the automatic updates
pub async fn set_virtual_machines(on: bool) -> (Option<bool>, Option<Error>) {
    // They would keep running, with nothing left to control them
    let error = if !on && has_running_machines().await {
        Some(Error::Failed(
            "Shut down your virtual machines first, then switch this off.".to_owned(),
        ))
    } else {
        let action = if on {
            "virtual-machines-on"
        } else {
            "virtual-machines-off"
        };
        helper(action).await.err()
    };
    (virtual_machines().await, error)
}

async fn has_running_machines() -> bool {
    // systemd keeps each running machine in a scope of its own
    systemctl(&["list-units", "--no-legend", "--plain", "machine-qemu*"])
        .await
        .is_ok_and(|output| !output.stdout.trim_ascii().is_empty())
}

pub async fn restart() -> Result<(), Error> {
    let output = systemctl(&["reboot"]).await?;
    if output.status.success() {
        Ok(())
    } else {
        Err(Error::Failed(last_line(&output.stderr)))
    }
}

/// Runs a command as the user and returns what it printed
pub async fn run(program: &str, args: &[&str]) -> Result<String, Error> {
    let output = Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .await
        .map_err(|error| Error::Failed(format!("Could not start {program}: {error}")))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(Error::Failed(last_line(&output.stderr)))
    }
}

async fn systemctl(args: &[&str]) -> Result<std::process::Output, Error> {
    Command::new("systemctl")
        .args(args)
        .output()
        .await
        .map_err(|error| Error::Failed(format!("Could not start systemctl: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(version: &str, digest: &str) -> String {
        format!(
            r#"{{"image":{{"image":"ghcr.io/mondwind/bluecosm:testing","transport":"registry"}},
                "version":"{version}","timestamp":"2026-12-22T17:04:30Z",
                "imageDigest":"sha256:{digest}","architecture":"amd64"}}"#
        )
    }

    fn entry(image: &str, cached: &str) -> String {
        format!(
            r#"{{"image":{image},"cachedUpdate":{cached},"incompatible":false,"pinned":false}}"#
        )
    }

    fn host(staged: &str, booted: &str, rollback: &str) -> String {
        format!(
            r#"{{"apiVersion":"org.containers.bootc/v1","kind":"BootcHost","spec":{{}},
                "status":{{"staged":{staged},"booted":{booted},"rollback":{rollback},
                "rollbackQueued":false,"type":"bootcHost"}}}}"#
        )
    }

    #[test]
    fn finds_an_update() {
        let booted = entry(&image("1", "aa"), &image("2", "bb"));
        let status = parse_status(&host("null", &booted, "null")).unwrap();
        assert_eq!(status.available.unwrap().name, "2");
        assert_eq!(status.booted.unwrap().name, "1");
        assert_eq!(status.previous, None);
    }

    #[test]
    fn ignores_an_update_that_is_running_or_downloaded() {
        let running = entry(&image("2", "bb"), &image("2", "bb"));
        let status = parse_status(&host("null", &running, "null")).unwrap();
        assert_eq!(status.available, None);

        let booted = entry(&image("1", "aa"), &image("2", "bb"));
        let staged = entry(&image("2", "bb"), "null");
        let status = parse_status(&host(&staged, &booted, "null")).unwrap();
        assert_eq!(status.available, None);
        assert_eq!(status.staged.unwrap().name, "2");
    }

    #[test]
    fn copes_with_missing_details() {
        let json = r#"{"status":{"staged":null,"rollback":null,"booted":{"image":{
            "image":{"image":"localhost/bluecosm:testing","transport":"registry"},
            "version":null,"timestamp":null,"imageDigest":"sha256:0123456789abcdef"}}}}"#;
        let status = parse_status(json).unwrap();
        assert!(status.is_local());
        assert_eq!(status.booted.unwrap().name, "0123456789ab");
        assert!(parse_status("not json").is_err());
    }

    #[test]
    fn shows_the_last_line_of_an_error() {
        assert_eq!(last_line(b"warning: a\nerror: b\n\n"), "error: b");
    }
}
