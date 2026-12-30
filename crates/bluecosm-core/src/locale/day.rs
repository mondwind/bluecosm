//! When the sun rises and sets where this computer is, going by its time zone. COSMIC switches
//! between light and dark by the same rule.

use std::{fs, path::Path};

use chrono::{DateTime, Days, Local, Timelike as _, Utc};
use sunrise::{Coordinates, SolarDay, SolarEvent};

/// Today, with times in minutes since midnight
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Day {
    pub sunrise: f32,
    pub sunset: f32,
    pub now: f32,
    /// Until the sun rises or sets next, whichever comes first
    pub left: f32,
}

impl Day {
    /// None if the time zone doesn't say where on Earth it is
    pub fn today() -> Option<Self> {
        Self::at(place()?, Local::now())
    }

    fn at(place: Coordinates, now: DateTime<Local>) -> Option<Self> {
        let event = |days, event| -> Option<DateTime<Local>> {
            let date = now.date_naive().checked_add_days(Days::new(days))?;
            let time: DateTime<Utc> = SolarDay::new(place, date).event_time(event);
            Some(time.with_timezone(&Local))
        };
        let sunrise = event(0, SolarEvent::Sunrise)?;
        let sunset = event(0, SolarEvent::Sunset)?;
        let next = if now < sunrise {
            sunrise
        } else if now < sunset {
            sunset
        } else {
            event(1, SolarEvent::Sunrise)?
        };
        let minutes = |time: DateTime<Local>| time.num_seconds_from_midnight() as f32 / 60.0;
        Some(Self {
            sunrise: minutes(sunrise),
            sunset: minutes(sunset),
            now: minutes(now),
            left: (next - now).num_seconds() as f32 / 60.0,
        })
        // Near the poles the sun may not set for weeks
        .filter(|day| day.sunrise < day.sunset)
    }

    /// Whether it is dark outside at this minute of the day
    pub fn is_dark(self, minute: f32) -> bool {
        minute < self.sunrise || minute >= self.sunset
    }
}

/// "08:16"
pub fn clock(minutes: f32) -> String {
    let minutes = minutes.max(0.0) as u32;
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

/// "1 h 51 min"
pub fn duration(minutes: f32) -> String {
    let minutes = minutes.max(1.0) as u32;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

const ZONES: &str = "/usr/share/zoneinfo";

/// When the sun rises and sets on that day where a time zone is, in seconds since 1970
pub fn sun(zone: &str, date: jiff::civil::Date) -> Option<(i64, i64)> {
    let place = ["zone.tab", "zone1970.tab"].iter().find_map(|table| {
        let table = fs::read_to_string(Path::new(ZONES).join(table)).ok()?;
        find(&table, zone)
    })?;
    let (year, month, day) = (date.year(), date.month(), date.day());
    let date = chrono::NaiveDate::from_ymd_opt(year.into(), month as u32, day as u32)?;
    let day = SolarDay::new(place, date);
    let time = |event| day.event_time(event).timestamp();
    Some((time(SolarEvent::Sunrise), time(SolarEvent::Sunset)))
}

fn place() -> Option<Coordinates> {
    let file = fs::canonicalize("/etc/localtime").ok()?;
    let linked = fs::read_link("/etc/localtime").unwrap_or_default();
    // The link may name a zone that is itself another name for a zone in the table
    ["zone.tab", "zone1970.tab"].iter().find_map(|table| {
        let table = fs::read_to_string(Path::new(ZONES).join(table)).ok()?;
        [&linked, &file].into_iter().find_map(|path| {
            let path = path.to_str()?;
            let (_, zone) = path.split_once("zoneinfo/")?;
            find(&table, zone)
        })
    })
}

/// Looks up a time zone in the system's table of them, such as "DE  +5230+01322  Europe/Berlin".
fn find(table: &str, zone: &str) -> Option<Coordinates> {
    let rows = table.lines().filter(|line| !line.starts_with('#'));
    let place = rows
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .find(|columns| columns.get(2) == Some(&zone))?[1];
    let split = place[1..].find(['+', '-'])? + 1;
    let (latitude, longitude) = place.split_at(split);
    Coordinates::new(degrees(latitude, 2)?, degrees(longitude, 3)?)
}

/// Reads "+5230" or "+523000": degrees, minutes, and perhaps seconds.
fn degrees(words: &str, digits: usize) -> Option<f64> {
    let sign = if words.starts_with('-') { -1.0 } else { 1.0 };
    let words = &words[1..];
    let part = |from: usize, to: usize| words.get(from..to)?.parse::<f64>().ok();
    let minutes = part(digits, digits + 2)?;
    let seconds = part(digits + 2, digits + 4).unwrap_or(0.0);
    Some(sign * (part(0, digits)? + minutes / 60.0 + seconds / 3600.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_where_a_time_zone_is() {
        let table = "# comment\nDE\t+5230+01322\tEurope/Berlin\tmost of Germany\n\
                     US\t+394421-1045903\tAmerica/Denver\n";
        let berlin = find(table, "Europe/Berlin").unwrap();
        assert!((berlin.lat() - 52.5).abs() < 0.01 && (berlin.lon() - 13.367).abs() < 0.01);
        let denver = find(table, "America/Denver").unwrap();
        assert!((denver.lat() - 39.739).abs() < 0.01 && (denver.lon() + 104.984).abs() < 0.01);
        assert!(find(table, "Mars/Olympus").is_none());
    }

    #[test]
    fn says_times_in_words() {
        assert_eq!(clock(496.5), "08:16");
        assert_eq!(duration(111.0), "1 h 51 min");
        assert_eq!(duration(0.2), "1 min");
        assert_eq!(duration(120.0), "2 h");
    }

    #[test]
    fn a_day_has_light_in_the_middle() {
        let day = Day {
            sunrise: 480.0,
            sunset: 960.0,
            now: 700.0,
            left: 260.0,
        };
        assert!(day.is_dark(100.0) && !day.is_dark(700.0) && day.is_dark(960.0));
    }
}
