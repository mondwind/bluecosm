//! The computer's clock and time zone, through the system's `timedated`, and what time it is elsewhere.

use std::{collections::HashMap, io, os::fd::OwnedFd, path::PathBuf};

use futures::{Stream, StreamExt as _, stream};
use jiff::{Timestamp, ZonedDateTime, civil::DateTime, tz::TimeZone};
use rustix::{
    io::Errno,
    time::{
        Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, timerfd_create,
        timerfd_settime,
    },
};
use tokio::io::{Interest, unix::AsyncFd};
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant, Proxy, message::Type};

use crate::config::{self, Setting};
use crate::locale::day;

const APPLET: &str = "com.system76.CosmicAppletTime";
const OWN: &str = "org.bluecosm.Time";

pub const SECONDS: Setting<bool> = Setting::new(APPLET, "show_seconds", false);
pub const WEEKDAY: Setting<bool> = Setting::new(APPLET, "show_weekday", false);
pub const DATE: Setting<bool> = Setting::new(APPLET, "show_date_in_top_panel", true);
/// Whether the time zone follows where the computer is
pub const BY_PLACE: Setting<bool> = Setting::new(OWN, "zone_by_place", false);

/// Both follow the region until somebody sets them.
const HOURS: &str = "military_time";
/// The number of days after Monday
const FIRST_DAY: &str = "first_day_of_week";
const PLACES: &str = "places";

pub fn has_24_hours() -> Option<bool> {
    config::read(APPLET, HOURS)
}

pub fn set_24_hours(on: bool) -> io::Result<()> {
    config::write(APPLET, HOURS, &on)
}

pub fn first_day() -> Option<usize> {
    config::read(APPLET, FIRST_DAY).map(|day: usize| day % 7)
}

pub fn set_first_day(day: usize) -> io::Result<()> {
    config::write(APPLET, FIRST_DAY, &day)
}

/// The time zones of the cities that somebody wants to see
pub fn places() -> Vec<String> {
    config::read(OWN, PLACES).unwrap_or_default()
}

pub fn set_places(places: &[String]) -> io::Result<()> {
    config::write(OWN, PLACES, &places)
}

/// Where all of these are kept
pub(crate) fn folders() -> Vec<PathBuf> {
    vec![SECONDS.folder(), BY_PLACE.folder()]
}

/// What the clock in the panel shows besides the time
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Extras {
    pub weekday: bool,
    pub date: bool,
    pub seconds: bool,
}

impl Extras {
    pub fn read() -> Self {
        Self {
            weekday: WEEKDAY.read(),
            date: DATE.read(),
            seconds: SECONDS.read(),
        }
    }
}

/// Looks up the time zone again the next time, for when it has changed.
pub fn forget_zone() {
    jiff::tz::reset_system_time_zone_cache();
}

/// Something at the start of every minute, or of every second. It also comes when the clock is set
/// and when the computer wakes up, so what shows the time is never late.
pub fn ticks(every_second: &bool) -> impl Stream<Item = ()> + use<> {
    let step = if *every_second { 1 } else { 60 };
    let start = async move {
        let clock = TimerfdClockId::Realtime;
        let flags = TimerfdFlags::NONBLOCK | TimerfdFlags::CLOEXEC;
        let timer = timerfd_create(clock, flags)?;
        // SAFETY: The timer stays open for as long as it is owned, and here nobody else has it.
        let timer = unsafe { AsyncFd::register_with_interest(timer, Interest::READABLE) }?;
        io::Result::Ok(timer)
    };
    let ticks = move |timer: AsyncFd<OwnedFd>| {
        stream::unfold(timer, move |timer| async move {
            if let Err(why) = tick(&timer, step).await {
                eprintln!("The clock stopped: {why}");
                return None;
            }
            Some(((), timer))
        })
    };
    stream::once(start).flat_map(move |timer| {
        timer.map(ticks).map_or_else(
            |why| {
                eprintln!("The clock can't be followed: {why}");
                stream::empty().boxed()
            },
            |ticks| ticks.boxed(),
        )
    })
}

/// Waits for the next time that the clock shows a multiple of this many seconds, or is set.
async fn tick(timer: &AsyncFd<OwnedFd>, step: i64) -> io::Result<()> {
    let now = Timestamp::now().as_second();
    let nothing = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let next = Itimerspec {
        it_interval: nothing,
        it_value: Timespec {
            tv_sec: next(now, step),
            ..nothing
        },
    };
    let flags = TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET;
    match timerfd_settime(timer.get_ref(), flags, &next) {
        // It was set while nobody waited
        Ok(_) | Err(Errno::CANCELED) => {}
        Err(why) => return Err(why.into()),
    }
    loop {
        let mut ready = timer.readable().await?;
        let read = ready.try_io(|timer| Ok(rustix::io::read(timer, &mut [0_u8; 8])?));
        match read {
            Ok(Ok(_)) => return Ok(()),
            // The clock was set
            Ok(Err(why)) if Errno::from_io_error(&why) == Some(Errno::CANCELED) => return Ok(()),
            Ok(Err(why)) => return Err(why),
            Err(_) => {}
        }
    }
}

/// The next multiple of this many seconds
fn next(now: i64, step: i64) -> i64 {
    (now.div_euclid(step) + 1) * step
}

/// How the clock is set
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clock {
    pub zone: String,
    /// Whether the time comes from the internet
    pub is_automatic: bool,
    pub can_be_automatic: bool,
}

async fn service(system: &Connection) -> zbus::Result<Proxy<'static>> {
    let name = "org.freedesktop.timedate1";
    Proxy::new(system, name, "/org/freedesktop/timedate1", name).await
}

async fn read(service: &Proxy<'_>) -> zbus::Result<Clock> {
    Ok(Clock {
        zone: service.get_property("Timezone").await?,
        is_automatic: service.get_property("NTP").await?,
        can_be_automatic: service.get_property("CanNTP").await?,
    })
}

pub(crate) async fn zone(system: &Connection) -> zbus::Result<String> {
    service(system).await?.get_property("Timezone").await
}

/// Emits whenever `org.freedesktop.timedate1` reports a `Timezone` change over D-Bus.
/// Uses a match rule instead of `Proxy::new` so it does not activate `systemd-timedated` at login.
pub(crate) fn zone_changes() -> impl Stream<Item = ()> + use<> {
    let start = async {
        let system = crate::bus::system().await?;
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("org.freedesktop.DBus.Properties")
            .member("PropertiesChanged")
            .path("/org/freedesktop/timedate1")
            .arg(0, "org.freedesktop.timedate1")
            .build()?;
        let messages = MessageStream::for_match_rule(rule, &system, None).await?;
        let changes = messages.filter_map(async |message| {
            let message = message.ok()?;
            let (_, changed, invalidated): (String, HashMap<String, OwnedVariant>, Vec<String>) =
                message.body().deserialize().ok()?;
            (changed.contains_key("Timezone") || invalidated.iter().any(|key| key == "Timezone"))
                .then_some(())
        });
        zbus::Result::Ok(changes.boxed())
    };
    stream::once(start).flat_map(|changes| changes.unwrap_or_else(|_| stream::empty().boxed()))
}

/// How the clock is set, now and after every change
pub fn watch() -> impl Stream<Item = Clock> {
    let start = async {
        let system = Connection::system().await?;
        let service = service(&system).await?;
        let zones = service.receive_property_changed::<String>("Timezone").await;
        let automatic = service.receive_property_changed::<bool>("NTP").await;
        let changes = stream::select(zones.map(|_| ()), automatic.map(|_| ()));
        let clocks = stream::once(async {}).chain(changes).filter_map(move |()| {
            let service = service.clone();
            async move { read(&service).await.ok() }
        });
        zbus::Result::Ok(clocks.boxed())
    };
    stream::once(start).flat_map(|clocks| {
        clocks.unwrap_or_else(|why| {
            eprintln!("The clock's settings can't be read: {why}");
            stream::empty().boxed()
        })
    })
}

/// All time zones that this computer knows
pub async fn zones() -> Vec<String> {
    let zones = async {
        let system = Connection::system().await?;

        service(&system).await?.call("ListTimezones", &()).await
    };
    zones.await.unwrap_or_else(|why: zbus::Error| {
        eprintln!("The time zones can't be listed: {why}");
        Vec::new()
    })
}

/// Moves to another time zone. The system may ask for a password, but only if `asks`.
pub async fn set_zone(zone: &str, asks: bool) -> zbus::Result<()> {
    let system = Connection::system().await?;
    let service = service(&system).await?;
    service.call("SetTimezone", &(zone, asks)).await
}

/// Takes the time from the internet or not.
pub async fn set_automatic(on: bool) -> zbus::Result<()> {
    let system = Connection::system().await?;
    service(&system).await?.call("SetNTP", &(on, true)).await
}

/// Moves the clock by this many seconds. Only works if it isn't automatic.
pub async fn move_by(seconds: i64) -> zbus::Result<()> {
    let system = Connection::system().await?;
    let service = service(&system).await?;
    let change = (seconds * 1_000_000, true, true);
    service.call("SetTime", &change).await
}

/// The time there, or None if this computer doesn't know that time zone
pub fn time_in(zone: &str, now: Timestamp) -> Option<ZonedDateTime> {
    Some(now.to_zoned_datetime(TimeZone::get(zone).ok()?))
}

/// "New York" for "America/New_York"
pub fn city(zone: &str) -> String {
    zone.rsplit('/').next().unwrap_or(zone).replace('_', " ")
}

/// Whether a time zone is named after a place, and not after a number of hours
pub fn has_place(zone: &str) -> bool {
    zone.contains('/') && !zone.starts_with("Etc/")
}

/// "+5:30 h", or None if it is as late there as here
pub fn difference(there: &ZonedDateTime, here: &ZonedDateTime) -> Option<String> {
    let seconds = there.offset().seconds() - here.offset().seconds();
    let sign = if seconds < 0 { '−' } else { '+' };
    let minutes = seconds.abs() / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) => None,
        (hours, 0) => Some(format!("{sign}{hours} h")),
        (hours, minutes) => Some(format!("{sign}{hours}:{minutes:02} h")),
    }
}

/// When it is light there today, in parts of the day
pub fn light(zone: &str, there: &ZonedDateTime) -> (f32, f32) {
    // Where the table has no place for it, or the sun doesn't set
    const USUAL: (f32, f32) = (7.0 / 24.0, 18.0 / 24.0);
    let part = |seconds: i64| {
        let time = Timestamp::from_second(seconds).ok()?;
        Some(part_of_day(
            &time.to_zoned_datetime(there.time_zone().clone()),
        ))
    };
    day::sun(zone, there.date())
        .and_then(|(rise, set)| Some((part(rise)?, part(set)?)))
        .filter(|(rise, set)| rise < set)
        .unwrap_or(USUAL)
}

pub fn part_of_day(time: &ZonedDateTime) -> f32 {
    let minutes = f32::from(time.hour()) * 60.0 + f32::from(time.minute());
    minutes / (24.0 * 60.0)
}

/// How many seconds the clock has to move to show this
pub fn seconds_until(wanted: DateTime, now: &ZonedDateTime) -> Option<i64> {
    let wanted = wanted.to_zoned_datetime(now.time_zone().clone()).ok()?;
    Some(wanted.timestamp().as_second() - now.timestamp().as_second())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(zone: &str) -> ZonedDateTime {
        // Noon in the winter, in universal time
        let noon = "2026-01-15T12:00:00Z".parse().unwrap();
        time_in(zone, noon).unwrap()
    }

    #[test]
    fn says_how_far_apart_clocks_are() {
        let berlin = at("Europe/Berlin");
        let difference = |zone| difference(&at(zone), &berlin);
        assert_eq!(difference("America/New_York").as_deref(), Some("−6 h"));
        assert_eq!(difference("Asia/Kolkata").as_deref(), Some("+4:30 h"));
        assert_eq!(difference("Europe/Paris"), None);
        assert!(time_in("Mars/Olympus", Timestamp::now()).is_none());
    }

    #[test]
    fn knows_when_it_is_light_elsewhere() {
        let (rise, set) = light("Asia/Tokyo", &at("Asia/Tokyo"));
        // About 6:50 and 16:50
        assert!((rise * 24.0 - 6.8).abs() < 0.3 && (set * 24.0 - 16.9).abs() < 0.3);
        assert_eq!(light("Etc/UTC", &at("Etc/UTC")), (7.0 / 24.0, 0.75));
    }

    #[test]
    fn wakes_at_the_start_of_the_next_minute() {
        assert_eq!(next(119, 60), 120);
        assert_eq!(next(120, 60), 180);
        assert_eq!(next(120, 1), 121);
    }

    #[tokio::test]
    async fn ticks_when_a_second_begins() {
        let mut ticks = Box::pin(ticks(&true));
        for _ in 0..2 {
            ticks.next().await.unwrap();
            assert!(Timestamp::now().subsec_millisecond() < 500);
        }
    }

    #[test]
    fn names_the_city() {
        assert_eq!(city("America/Argentina/Buenos_Aires"), "Buenos Aires");
        assert!(has_place("Asia/Tokyo") && !has_place("UTC") && !has_place("Etc/GMT+3"));
    }

    #[test]
    fn counts_to_another_time() {
        let now = at("Europe/Berlin");
        let wanted = now.datetime().with().hour(15).minute(30).build().unwrap();
        assert_eq!(seconds_until(wanted, &now), Some(2 * 3600 + 30 * 60));
    }
}
