//! The versions of the system: which one runs, which one starts next, and getting a newer one. What
//! needs the administrator goes through `bluecosm-helper`.

use std::{process::Output, time::Duration};

use bluecosm_helpers::action::{HELPER_PATH, HelperAction};
use futures::StreamExt as _;
use serde::Deserialize;
use tokio::process::Command;
use zbus::{Connection, OwnedObjectPath, Proxy, fdo::PropertiesProxy};

use crate::locale::region::Formats;

/// Starting this one needs no password; uupd's own polkit rule allows it.
const UPDATE_SERVICE: &str = "uupd-manual.service";
const AUTOMATIC_SERVICE: &str = "uupd.service";
const SYSTEMD: &str = "org.freedesktop.systemd1";
const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
const SYSTEMD_MANAGER: &str = "org.freedesktop.systemd1.Manager";
const SYSTEMD_UNIT: &str = "org.freedesktop.systemd1.Unit";
const SYSTEMD_SERVICE: &str = "org.freedesktop.systemd1.Service";
const STATUS_RETRIES: usize = 4;
const STATUS_FIRST_BACKOFF: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub name: String,
    pub built: String,
    pub built_at: Option<jiff::Timestamp>,
    pub image: String,
    pub digest: String,
}

impl Version {
    /// Formats the build timestamp using the user's ICU4X locale preferences.
    pub fn built_label(&self, formats: &Formats) -> String {
        match self.built_at {
            Some(ts) => formats.day_time(ts.to_zoned_datetime(jiff::tz::TimeZone::system()).into()),
            None => self.built.clone(),
        }
    }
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
pub struct RollbackOutcome {
    pub status: Status,
    pub automatic: bool,
    /// Set when the rollback itself is queued, but pausing automatic updates failed.
    pub pause_error: Option<Error>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The password prompt was closed
    Cancelled,
    StatusBusy,
    StatusParse(String),
    UpdateFailed(&'static str),
    UnitWatchLost(&'static str),
    Systemd(String),
    StartFailed {
        program: String,
        detail: String,
    },
    EmptyFailure,
    VirtualMachinesRunning,
    InstalledApps(String),
    UnusedFlatpaks(String),
    Failed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Cancelled"),
            Self::StatusBusy => {
                f.write_str("System updates are currently busy. Try again in a moment.")
            }
            Self::StatusParse(detail) => write!(f, "Could not read the system status: {detail}"),
            Self::UpdateFailed(unit) => {
                write!(
                    f,
                    "The update didn’t finish. Details: journalctl -eu {unit}"
                )
            }
            Self::UnitWatchLost(unit) => write!(f, "Lost connection while watching {unit}."),
            Self::Systemd(detail) => f.write_str(detail),
            Self::StartFailed { program, detail } => {
                write!(f, "Could not start {program}: {detail}")
            }
            Self::EmptyFailure => f.write_str("The command failed without a message."),
            Self::VirtualMachinesRunning => {
                f.write_str("Shut down your virtual machines first, then switch this off.")
            }
            Self::InstalledApps(detail) => write!(f, "Could not read the installed apps: {detail}"),
            Self::UnusedFlatpaks(detail) => {
                write!(f, "Could not look for unused Flatpak parts: {detail}")
            }
            Self::Failed(detail) => f.write_str(detail),
        }
    }
}

impl std::error::Error for Error {}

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
        let built_at = image
            .timestamp
            .as_deref()
            .and_then(|ts| ts.parse::<jiff::Timestamp>().ok());
        let built = match built_at {
            Some(ts) => Formats::of_env()
                .day_time(ts.to_zoned_datetime(jiff::tz::TimeZone::system()).into()),
            None => image.timestamp.unwrap_or_default(),
        };
        Version {
            name: image.version.unwrap_or_else(|| short.collect()),
            built,
            built_at,
            image: image.image.image,
            digest,
        }
    }
}

pub fn parse_status(json: &str) -> Result<Status, Error> {
    let host: Host =
        serde_json::from_str(json).map_err(|error| Error::StatusParse(error.to_string()))?;
    let version = |entry: Option<BootEntry>| entry.and_then(|entry| entry.image).map(Version::from);

    let mut booted = host.status.booted;
    let available = booted
        .as_mut()
        .and_then(|entry| entry.cached_update.take())
        .map(Version::from);
    let booted = version(booted);
    let staged = version(host.status.staged);
    let previous = version(host.status.rollback);
    // bootc keeps the last update it saw, even once that one is running, staged, or rolled back
    let known = |update: &Version| {
        [&booted, &staged, &previous]
            .into_iter()
            .flatten()
            .any(|version| version.digest == update.digest)
    };
    Ok(Status {
        available: available.filter(|update| !known(update)),
        previous,
        rollback_queued: host.status.rollback_queued,
        booted,
        staged,
    })
}

pub async fn helper(action: HelperAction) -> Result<String, Error> {
    let output = Command::new("pkexec")
        .args([HELPER_PATH, action.as_str()])
        .output()
        .await
        .map_err(|error| Error::StartFailed {
            program: "pkexec".to_owned(),
            detail: error.to_string(),
        })?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    // pkexec: 126 is a closed password prompt
    if output.status.code() == Some(126) {
        return Err(Error::Cancelled);
    }
    Err(last_error(&output.stderr))
}

fn last_error(output: &[u8]) -> Error {
    String::from_utf8_lossy(output)
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map_or(Error::EmptyFailure, |line| Error::Failed(line.to_owned()))
}

#[cfg(test)]
fn last_line(output: &[u8]) -> String {
    match last_error(output) {
        Error::Failed(line) => line,
        other => other.to_string(),
    }
}

fn is_lock_contention(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "acquire lock",
        "waiting for lock",
        "sysroot lock",
        "lock held",
        "resource temporarily unavailable",
        "another bootc",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

pub async fn status() -> Result<Status, Error> {
    let mut backoff = STATUS_FIRST_BACKOFF;
    for attempt in 0..=STATUS_RETRIES {
        match helper(HelperAction::Status).await {
            Ok(json) => return parse_status(&json),
            Err(Error::Failed(msg)) if is_lock_contention(&msg) => {
                if attempt == STATUS_RETRIES {
                    return Err(Error::StatusBusy);
                }
                tokio::time::sleep(backoff).await;
                backoff *= 2;
            }
            Err(err) => return Err(err),
        }
    }
    unreachable!("status retry loop always returns")
}

/// Looks for an update online without downloading it
pub async fn check() -> Result<Status, Error> {
    helper(HelperAction::Check).await?;
    status().await
}

/// Queues the previous version for the next start, or undoes that
pub async fn rollback() -> Result<Status, Error> {
    helper(HelperAction::Rollback).await?;
    status().await
}

fn settle_rollback_and_pause(
    helper_result: Result<(), Error>,
    current_status: Result<Status, Error>,
    automatic: bool,
) -> Result<RollbackOutcome, Error> {
    match helper_result {
        Ok(()) => Ok(RollbackOutcome {
            status: current_status?,
            automatic,
            pause_error: None,
        }),
        Err(Error::Cancelled) => Err(Error::Cancelled),
        Err(err) => match current_status {
            Ok(status) if status.rollback_queued => Ok(RollbackOutcome {
                status,
                automatic,
                pause_error: Some(err),
            }),
            _ => Err(err),
        },
    }
}

/// Queues the previous version for the next start and pauses automatic updates (`uupd.timer`).
/// If the rollback succeeded but pausing updates failed, returns `Ok` with `pause_error` set so
/// callers do not report the entire rollback as failed.
pub async fn rollback_and_pause() -> Result<RollbackOutcome, Error> {
    let helper_result = helper(HelperAction::RollbackAndPause).await.map(drop);
    if matches!(helper_result, Err(Error::Cancelled)) {
        return Err(Error::Cancelled);
    }
    let current_status = status().await;
    let automatic = automatic_updates().await;
    settle_rollback_and_pause(helper_result, current_status, automatic)
}

/// Follows an update that is already running without starting a new one or touching `uupd.service`.
pub async fn follow_update() -> Result<Status, Error> {
    if is_running(AUTOMATIC_SERVICE).await {
        wait_for_unit(AUTOMATIC_SERVICE).await?;
    } else if is_running(UPDATE_SERVICE).await {
        wait_for_unit(UPDATE_SERVICE).await?;
    }
    status().await
}

/// Downloads updates for the system and Flatpaks. Observes an already-running `uupd` service over
/// systemd D-Bus instead of invoking `systemctl start uupd.service` (avoids Polkit mismatch and races).
pub async fn update() -> Result<Status, Error> {
    if is_running(AUTOMATIC_SERVICE).await {
        wait_for_unit(AUTOMATIC_SERVICE).await?;
    } else if is_running(UPDATE_SERVICE).await {
        wait_for_unit(UPDATE_SERVICE).await?;
    } else {
        let output = systemctl(&["start", UPDATE_SERVICE]).await?;
        if !output.status.success() {
            return Err(Error::UpdateFailed(UPDATE_SERVICE));
        }
    }
    status().await
}

pub async fn is_updating() -> bool {
    is_running(UPDATE_SERVICE).await || is_running(AUTOMATIC_SERVICE).await
}

async fn unit_active_state(bus: &Connection, unit: &str) -> zbus::Result<String> {
    let manager = Proxy::new(bus, SYSTEMD, SYSTEMD_PATH, SYSTEMD_MANAGER).await?;
    let path: OwnedObjectPath = manager.call("LoadUnit", &(unit,)).await?;
    let unit_proxy = Proxy::new(bus, SYSTEMD, path, SYSTEMD_UNIT).await?;
    unit_proxy.get_property("ActiveState").await
}

async fn is_running(service: &str) -> bool {
    let state = match Connection::system().await {
        Ok(bus) => unit_active_state(&bus, service).await.ok(),
        Err(_) => None,
    };
    if let Some(state) = state {
        return matches!(state.as_str(), "activating" | "reloading");
    }
    // Fallback if systemd D-Bus is unavailable
    systemctl(&["show", "--property=ActiveState", "--value", service])
        .await
        .is_ok_and(|output| matches!(output.stdout.trim_ascii(), b"activating" | b"reloading"))
}

async fn wait_for_unit(unit: &'static str) -> Result<(), Error> {
    let bus = Connection::system()
        .await
        .map_err(|err| Error::Systemd(format!("Could not connect to systemd: {err}")))?;
    let manager = Proxy::new(&bus, SYSTEMD, SYSTEMD_PATH, SYSTEMD_MANAGER)
        .await
        .map_err(|err| Error::Systemd(format!("Could not reach systemd manager: {err}")))?;
    // Subscribe so systemd emits unit PropertiesChanged signals.
    let _: () = manager
        .call("Subscribe", &())
        .await
        .map_err(|err| Error::Systemd(format!("Could not subscribe to systemd updates: {err}")))?;
    let path: OwnedObjectPath = manager
        .call("LoadUnit", &(unit,))
        .await
        .map_err(|err| Error::Systemd(format!("Could not inspect {unit}: {err}")))?;
    let props = PropertiesProxy::new(&bus, SYSTEMD, path.clone())
        .await
        .map_err(|err| Error::Systemd(format!("Could not watch {unit}: {err}")))?;
    // Subscribe before reading initial ActiveState to avoid missing the transition.
    let mut changes = props
        .receive_properties_changed()
        .await
        .map_err(|err| Error::Systemd(format!("Could not watch {unit} state: {err}")))?;
    let unit_proxy = Proxy::new(&bus, SYSTEMD, path.clone(), SYSTEMD_UNIT)
        .await
        .map_err(|err| Error::Systemd(format!("Could not read {unit}: {err}")))?;

    loop {
        let state: String = unit_proxy
            .get_property("ActiveState")
            .await
            .map_err(|err| Error::Systemd(format!("Could not read {unit} state: {err}")))?;
        if !matches!(state.as_str(), "activating" | "reloading") {
            let failed = if state == "failed" {
                true
            } else {
                let svc_proxy = Proxy::new(&bus, SYSTEMD, path.clone(), SYSTEMD_SERVICE).await;
                match svc_proxy {
                    Ok(svc) => svc
                        .get_property::<String>("Result")
                        .await
                        .is_ok_and(|res| res != "success"),
                    Err(_) => false,
                }
            };
            if failed {
                return Err(Error::UpdateFailed(unit));
            }
            return Ok(());
        }
        if changes.next().await.is_none() {
            return Err(Error::UnitWatchLost(unit));
        }
    }
}

pub async fn automatic_updates() -> bool {
    systemctl(&["is-enabled", "--quiet", "uupd.timer"])
        .await
        .is_ok_and(|output| output.status.success())
}

/// Returns the setting as it is afterwards, which is the old one if the prompt was closed
pub async fn set_automatic_updates(on: bool) -> (bool, Option<Error>) {
    let action = if on {
        HelperAction::UpdatesOn
    } else {
        HelperAction::UpdatesOff
    };
    let result = helper(action).await;
    (automatic_updates().await, result.err())
}

pub async fn restart() -> Result<(), Error> {
    let output = systemctl(&["reboot"]).await?;
    if output.status.success() {
        Ok(())
    } else {
        Err(last_error(&output.stderr))
    }
}

/// Runs a command as the user and returns what it printed
pub async fn run(program: &str, args: &[&str]) -> Result<String, Error> {
    let output = Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .await
        .map_err(|error| Error::StartFailed {
            program: program.to_owned(),
            detail: error.to_string(),
        })?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(last_error(&output.stderr))
    }
}

pub(crate) async fn systemctl(args: &[&str]) -> Result<Output, Error> {
    Command::new("systemctl")
        .args(args)
        .output()
        .await
        .map_err(|error| Error::StartFailed {
            program: "systemctl".to_owned(),
            detail: error.to_string(),
        })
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
    fn ignores_an_update_that_is_the_previous_version() {
        let booted = entry(&image("2", "bb"), &image("1", "aa"));
        let rollback = entry(&image("1", "aa"), "null");
        let status = parse_status(&host("null", &booted, &rollback)).unwrap();
        assert_eq!(status.available, None);
        assert_eq!(status.previous.unwrap().name, "1");
    }

    #[test]
    fn detects_bootc_lock_contention() {
        assert!(is_lock_contention(
            "error: Failed to acquire lock on /sysroot"
        ));
        assert!(is_lock_contention(
            "Waiting for lock: another bootc process"
        ));
        assert!(is_lock_contention("Resource temporarily unavailable"));
        assert!(!is_lock_contention("network unreachable"));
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
        assert_eq!(last_error(b"\n  \n"), Error::EmptyFailure);
    }

    #[test]
    fn reports_partial_rollback_and_pause_outcome() {
        let queued = Status {
            rollback_queued: true,
            ..Status::default()
        };
        let not_queued = Status::default();

        // Both succeeded
        let both = settle_rollback_and_pause(Ok(()), Ok(queued.clone()), false).unwrap();
        assert!(both.status.rollback_queued);
        assert!(!both.automatic);
        assert_eq!(both.pause_error, None);

        // Rollback succeeded, pausing uupd.timer failed
        let partial = settle_rollback_and_pause(
            Err(Error::Failed("disable failed".to_owned())),
            Ok(queued.clone()),
            true,
        )
        .unwrap();
        assert!(partial.status.rollback_queued);
        assert!(partial.automatic);
        assert_eq!(
            partial.pause_error,
            Some(Error::Failed("disable failed".to_owned()))
        );

        // Rollback itself failed
        let failed = settle_rollback_and_pause(
            Err(Error::Failed("rollback failed".to_owned())),
            Ok(not_queued),
            true,
        );
        assert_eq!(failed, Err(Error::Failed("rollback failed".to_owned())));

        // Cancelled prompt
        assert_eq!(
            settle_rollback_and_pause(Err(Error::Cancelled), Ok(queued), true),
            Err(Error::Cancelled)
        );
    }
}
