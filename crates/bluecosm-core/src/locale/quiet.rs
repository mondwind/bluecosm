//! Do Not Disturb: until some time, during quiet hours, or while the screen is shared. COSMIC only knows
//! whether it is on, so `bluecosm-saver` turns it on and off.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::PathBuf,
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use chrono::{Local, NaiveTime, TimeDelta, TimeZone, Timelike};
use futures::{Stream, StreamExt};
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncBufReadExt, BufReader, Lines},
    process::{Child, ChildStdout, Command},
    sync::mpsc,
    time::sleep,
};
use zbus::{Connection, MatchRule, MessageStream, Variant, fdo::MonitoringProxy, message};

use crate::config::{DO_NOT_DISTURB, Setting, state_folder, user_folder};

const OWN: &str = "org.bluecosm.Notifications";
pub const HOURS: Setting<bool> = Setting::new(OWN, "quiet_hours", false);
/// In minutes of the day
pub const BETWEEN: Setting<(u32, u32)> = Setting::new(OWN, "quiet_between", (22 * 60, 7 * 60));
pub const WHILE_SHARED: Setting<bool> = Setting::new(OWN, "quiet_while_shared", true);
const KEPT: Setting<Kept> = Setting::for_this_computer(OWN, "quiet", Kept::NEW);
const DAY: u32 = 24 * 60;
/// How the screen is called while COSMIC shares it
const SHARED_SCREEN: &str = "cosmic-screencast";

/// What turns Do Not Disturb on by itself
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cause {
    Sharing,
    Hours,
}

const CAUSES: [Cause; 2] = [Cause::Sharing, Cause::Hours];

/// What is remembered about Do Not Disturb
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Kept {
    /// Whether it was on when somebody last looked
    was_on: bool,
    /// None if a person turned it on
    by: Option<Cause>,
    /// When it ends, in seconds since 1970, if a person said so
    until: Option<u64>,
    /// A person turned it off, so these don't turn it on again until the next time
    skipped: [bool; 2],
    is_shared: bool,
    /// How many notifications arrived since it is on
    held: u32,
}

impl Kept {
    const NEW: Self = Self {
        was_on: false,
        by: None,
        until: None,
        skipped: [false; 2],
        is_shared: false,
        held: 0,
    };

    /// What comes next, and whether Do Not Disturb is on then
    fn next(mut self, is_on: bool, now: u64, active: [bool; 2]) -> (Self, bool) {
        for (skipped, is_active) in self.skipped.iter_mut().zip(active) {
            *skipped &= is_active;
        }
        match (self.was_on, is_on) {
            (true, false) => {
                self.skipped = active;
                self.by = None;
                self.until = None;
            }
            (false, true) => {
                self.by = None;
                self.held = 0;
            }
            _ => {}
        }
        let mut causes = CAUSES.into_iter().zip(active).zip(self.skipped);
        let cause = causes.find(|((_, is_active), skipped)| *is_active && !skipped);
        let cause = cause.map(|((cause, _), _)| cause);
        let ends = self.by.is_some() || self.until.is_some_and(|until| until <= now);
        if is_on && ends {
            self.by = cause;
            self.until = None;
        } else if !is_on && cause.is_some() {
            self.by = cause;
            self.held = 0;
        }
        self.was_on = if is_on && !ends {
            true
        } else {
            cause.is_some()
        };
        (self, self.was_on)
    }
}

/// Where all that it depends on is kept
pub(crate) fn folders() -> Vec<PathBuf> {
    vec![DO_NOT_DISTURB.folder(), HOURS.folder(), KEPT.folder()]
}

/// How it is with Do Not Disturb
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Quiet {
    pub is_on: bool,
    /// None if a person turned it on
    pub by: Option<Cause>,
    /// In seconds since 1970. None if somebody has to turn it off.
    pub until: Option<u64>,
    pub held: u32,
}

impl Quiet {
    /// How long a person wants it to stay on
    pub fn length(self) -> Length {
        match self.until {
            None => Length::Open,
            until if until == next_time(BETWEEN.read().1) => Length::Morning,
            Some(_) => Length::Hour,
        }
    }
}

/// How long it stays on
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Length {
    Hour,
    Morning,
    Open,
}

fn seconds() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

fn minute() -> u32 {
    let now = Local::now();
    now.hour() * 60 + now.minute()
}

/// Whether this minute of the day is in between. The end may be on the next day.
fn is_between(minute: u32, (from, to): (u32, u32)) -> bool {
    (minute + DAY - from) % DAY < (to + DAY - from) % DAY
}

/// The next time that a clock shows this minute, in seconds since 1970
fn next_time(minute: u32) -> Option<u64> {
    let now = Local::now();
    let time = NaiveTime::from_hms_opt(minute / 60 % 24, minute % 60, 0)?;
    let today = now.date_naive().and_time(time);
    let day = if today <= now.naive_local() {
        today + TimeDelta::days(1)
    } else {
        today
    };
    let time = Local.from_local_datetime(&day).earliest()?;
    u64::try_from(time.timestamp()).ok()
}

/// Formats a Unix timestamp as a localized clock string respecting 12h/24h preference.
pub fn clock(seconds: u64, formats: &crate::locale::region::Formats) -> String {
    let time = i64::try_from(seconds).ok();
    let time = time.and_then(|s| jiff::Timestamp::from_second(s).ok());
    time.map_or_else(String::new, |time| {
        let zdt = time.to_zoned_datetime(jiff::tz::TimeZone::system());
        formats.time(zdt.into(), false)
    })
}

/// Brings Do Not Disturb to where it should be now, after this change. Only one program does it at a time.
fn settle(change: impl FnOnce(&mut Kept, &mut bool)) -> io::Result<Quiet> {
    let folder = state_folder().join("bluecosm");
    fs::create_dir_all(&folder)?;
    let lock = fs::File::create(folder.join("quiet.lock"))?;
    lock.lock()?;
    let (before, was_on) = (KEPT.read(), DO_NOT_DISTURB.read());
    let (mut kept, mut is_on) = (before, was_on);
    change(&mut kept, &mut is_on);
    let hours = HOURS.read() && is_between(minute(), BETWEEN.read());
    let shared = WHILE_SHARED.read() && kept.is_shared;
    let (kept, is_on) = kept.next(is_on, seconds(), [shared, hours]);
    if is_on != was_on {
        DO_NOT_DISTURB.write(is_on)?;
    }
    if kept != before {
        KEPT.write(kept)?;
    }
    let by = kept.by.filter(|_| is_on);
    let until = match by {
        Some(Cause::Hours) => next_time(BETWEEN.read().1),
        Some(Cause::Sharing) => None,
        None => kept.until,
    };
    Ok(Quiet {
        is_on,
        by,
        until,
        held: kept.held,
    })
}

/// How it is now. This also turns it on or off if it is time for that.
pub fn look() -> io::Result<Quiet> {
    settle(|_, _| {})
}

/// Runs [`settle`] on Tokio's blocking pool so `flock` never blocks the `current_thread` reactor.
async fn settle_async(
    change: impl FnOnce(&mut Kept, &mut bool) + Send + 'static,
) -> io::Result<Quiet> {
    tokio::task::spawn_blocking(move || settle(change))
        .await
        .map_err(io::Error::other)?
}

/// Runs [`look`] on Tokio's blocking pool.
async fn look_async() -> io::Result<Quiet> {
    settle_async(|_, _| {}).await
}

/// Turns it on for this long, or off.
pub fn turn(length: Option<Length>) -> io::Result<Quiet> {
    let until = match length {
        Some(Length::Hour) => Some(seconds() + 60 * 60),
        Some(Length::Morning) => next_time(BETWEEN.read().1),
        Some(Length::Open) | None => None,
    };
    settle(|kept, is_on| {
        // Then it is no longer up to quiet hours
        kept.by = None;
        kept.until = until;
        *is_on = length.is_some();
    })
}

/// Turns Do Not Disturb on and off for as long as the session runs. It sleeps in between.
pub async fn keep() -> io::Result<()> {
    let (send, mut changes) = mpsc::unbounded_channel();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if event.is_ok_and(|event| !event.kind.is_access()) {
            // Without anybody who listens there is nothing to do
            let _ = send.send(());
        }
    })
    .map_err(io::Error::other)?;
    for program in ["com.system76.CosmicNotifications", OWN] {
        let folder = user_folder().join("cosmic").join(program).join("v1");
        fs::create_dir_all(&folder)?;
        let watching = watcher.watch(&folder, RecursiveMode::NonRecursive);
        watching.map_err(io::Error::other)?;
    }
    // What was shared before this session isn't any more
    let mut quiet = settle_async(|kept, _| kept.is_shared = false).await?;
    let mut screens = None;
    let mut arrivals = None;
    loop {
        if !WHILE_SHARED.read() {
            screens = None;
            quiet = settle_async(|kept, _| kept.is_shared = false).await?;
        } else if screens.is_none() {
            screens = report("The screen can't be watched", Screens::watch());
        }
        if !quiet.is_on {
            arrivals = None;
        } else if arrivals.is_none() {
            arrivals = report("Notifications can't be counted", arrive().await);
        }
        // The clock may jump while the computer sleeps, so this never waits for long
        let is_timed = HOURS.read() || quiet.until.is_some();
        let minute = Duration::from_secs(60 - seconds() % 60);
        quiet = tokio::select! {
            _ = changes.recv() => {
                while changes.try_recv().is_ok() {}
                look_async().await?
            }
            shared = follow(&mut screens) => settle_async(move |kept, _| kept.is_shared = shared).await?,
            () = arrival(&mut arrivals) => settle_async(|kept, is_on| {
                if *is_on {
                    kept.held += 1;
                }
            }).await?,
            () = sleep(minute), if is_timed => look_async().await?,
        };
    }
}

fn report<T, E: std::fmt::Display>(what: &str, result: Result<T, E>) -> Option<T> {
    result.inspect_err(|why| eprintln!("{what}: {why}")).ok()
}

/// What an app says to send a notification. The number is of the one it takes the place of.
type Sent<'a> = (
    &'a str,
    u32,
    &'a str,
    &'a str,
    &'a str,
    Vec<&'a str>,
    HashMap<&'a str, Variant<'a>>,
    i32,
);

/// Notifications as they arrive. Only that they do matters, so nothing of them is kept.
async fn arrive() -> zbus::Result<impl Stream<Item = ()> + Unpin> {
    let bus = Connection::session().await?;
    let rule = MatchRule::builder()
        .msg_type(message::Type::MethodCall)
        .interface("org.freedesktop.Notifications")
        .member("Notify")
        .build()?;
    let monitor = MonitoringProxy::new(&bus).await?;
    monitor.become_monitor(&[rule], 0).await?;
    let arrivals = MessageStream::from(bus).filter_map(async |message| {
        let message = message.ok()?;
        if message.header().member()?.as_str() != "Notify" {
            return None;
        }
        // One that takes the place of another isn't new
        let body = message.body();
        let (_, replaced, ..): Sent<'_> = body.deserialize().ok()?;
        (replaced == 0).then_some(())
    });
    Ok(Box::pin(arrivals))
}

async fn arrival(arrivals: &mut Option<impl Stream<Item = ()> + Unpin>) {
    if let Some(stream) = arrivals
        && stream.next().await.is_some()
    {
        return;
    }
    std::future::pending().await
}

/// The screens that are shared, from `pw-dump`, which comes with `PipeWire`'s tools
struct Screens {
    lines: Lines<BufReader<ChildStdout>>,
    /// The words of an answer that isn't complete yet
    answer: String,
    shared: HashSet<u64>,
    _watcher: Child,
}

impl Screens {
    fn watch() -> io::Result<Self> {
        let mut watcher = Command::new("pw-dump")
            .args(["--monitor", "--no-colors"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let words = watcher.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        Ok(Self {
            lines: BufReader::new(words).lines(),
            answer: String::new(),
            shared: HashSet::new(),
            _watcher: watcher,
        })
    }

    /// Whether the screen is shared, once that changes. None if there is nothing more to hear.
    async fn change(&mut self) -> Option<bool> {
        let before = !self.shared.is_empty();
        loop {
            let line = self.lines.next_line().await.ok()??;
            self.answer.push_str(&line);
            // Everything inside is indented
            if line == "]" {
                note_screens(&std::mem::take(&mut self.answer), &mut self.shared);
                let now = !self.shared.is_empty();
                if now != before {
                    return Some(now);
                }
            }
        }
    }
}

async fn follow(screens: &mut Option<Screens>) -> bool {
    match screens {
        Some(watched) => match watched.change().await {
            Some(shared) => shared,
            None => {
                // Without `PipeWire` nothing can be shared
                sleep(Duration::from_secs(10)).await;
                *screens = None;
                false
            }
        },
        None => std::future::pending().await,
    }
}

#[derive(Deserialize)]
struct Thing {
    id: u64,
    /// None if it is gone
    info: Option<Info>,
}

#[derive(Deserialize)]
struct Info {
    #[serde(default)]
    props: Option<Props>,
}

#[derive(Deserialize)]
struct Props {
    #[serde(rename = "node.name")]
    name: Option<String>,
}

fn note_screens(answer: &str, shared: &mut HashSet<u64>) {
    // Some things have no such parts, and are none of this one's business
    let things: Vec<serde_json::Value> = serde_json::from_str(answer).unwrap_or_default();
    for thing in things {
        let Ok(thing) = serde_json::from_value::<Thing>(thing) else {
            continue;
        };
        let Some(info) = thing.info else {
            shared.remove(&thing.id);
            continue;
        };
        let name = info.props.and_then(|props| props.name);
        if name.as_deref() == Some(SHARED_SCREEN) {
            shared.insert(thing.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: [bool; 2] = [false; 2];
    const SHARED: [bool; 2] = [true, false];
    const NIGHT: [bool; 2] = [false, true];

    #[test]
    fn quiet_hours_come_and_go() {
        let (kept, is_on) = Kept::NEW.next(false, 0, NIGHT);
        assert!(is_on && kept.by == Some(Cause::Hours));
        let (kept, is_on) = kept.next(true, 0, NIGHT);
        assert!(is_on);
        assert!(!kept.next(true, 0, NONE).1);
        // Sharing ends later than the night
        let (kept, is_on) = kept.next(true, 0, SHARED);
        assert!(is_on && kept.by == Some(Cause::Sharing));
    }

    #[test]
    fn a_person_has_the_last_word() {
        let (kept, _) = Kept::NEW.next(false, 0, NIGHT);
        // Turned off during the night, so it stays off until the next one
        let (kept, is_on) = kept.next(false, 0, NIGHT);
        assert!(!is_on && !kept.next(false, 0, NIGHT).1);
        assert!(kept.next(false, 0, [true, true]).1);
        let (kept, _) = kept.next(false, 0, NONE);
        assert!(kept.next(false, 0, NIGHT).1);
        // Turned on, so it stays on after the night
        let (kept, _) = Kept::NEW.next(true, 0, NONE);
        let (kept, _) = kept.next(true, 0, NIGHT);
        assert!(kept.by.is_none() && kept.next(true, 0, NONE).1);
    }

    #[test]
    fn ends_when_somebody_said() {
        let (mut kept, _) = Kept::NEW.next(true, 0, NONE);
        kept.until = Some(100);
        assert!(kept.next(true, 99, NONE).1);
        let (after, is_on) = kept.next(true, 100, NONE);
        assert!(!is_on && after.until.is_none());
        // Then the night goes on with it
        let (after, is_on) = kept.next(true, 100, NIGHT);
        assert!(is_on && after.by == Some(Cause::Hours));
    }

    #[test]
    fn a_night_goes_past_midnight() {
        let night = (22 * 60, 7 * 60);
        assert!(is_between(23 * 60, night) && is_between(0, night));
        assert!(!is_between(7 * 60, night) && !is_between(12 * 60, night));
        assert!(is_between(13 * 60, (12 * 60, 14 * 60)));
        assert!(!is_between(15 * 60, (12 * 60, 14 * 60)));
    }

    #[test]
    fn notices_a_shared_screen() {
        let mut shared = HashSet::new();
        let start = r#"[{"id": 0, "type": "x", "info": {"props": null}}, {"id": 4, "metadata": []},
            {"id": 84, "info": {"props": {"node.name": "cosmic-screencast", "object.id": 84}}}]"#;
        note_screens(start, &mut shared);
        assert_eq!(shared, HashSet::from([84]));
        note_screens(r#"[{"id": 84, "info": {"state": "running"}}]"#, &mut shared);
        assert_eq!(shared.len(), 1);
        note_screens(r#"[{"id": 84, "info": null}]"#, &mut shared);
        assert!(shared.is_empty());
    }
}
