//! Calendars that others keep: the address that a calendar can be followed at, which nearly all of them
//! have, or an .ics file. They are only read. An address is as good as a password, so it stays in a file
//! that only its owner can read, and `curl` gets it where other programs can't see it.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{self, Write as _},
    os::unix::fs::OpenOptionsExt as _,
    path::PathBuf,
    process::Stdio,
    time::{Duration, SystemTime},
};

use jiff::{
    SignedDuration, Span, ToSpan as _, ZonedDateTime,
    civil::{Date, DateTime, Weekday},
    tz::TimeZone,
};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    process::Command,
    time::timeout,
};

use crate::config;

/// How far back and ahead things are known, in months
const BACK: i32 = 12;
const AHEAD: i32 = 24;
/// How large a calendar can be, in bytes
const MOST: u64 = 20 * 1024 * 1024;
/// How often something is counted on before it is given up
const PATIENCE: usize = 50_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Calendar {
    pub name: String,
    pub address: String,
}

/// Something that happens, in the time of this computer
#[derive(Debug, Clone, PartialEq)]
pub struct Happening {
    pub name: String,
    pub start: DateTime,
    pub end: DateTime,
    pub is_all_day: bool,
}

impl Happening {
    /// The last day that it is on
    pub fn last_day(&self) -> Date {
        let has_length = self.end > self.start;
        let before = self.end.checked_sub(1.nanosecond()).ok();
        before
            .filter(|_| has_length)
            .map_or(self.start.date(), DateTime::date)
    }

    pub fn is_on(&self, day: Date) -> bool {
        (self.start.date()..=self.last_day()).contains(&day)
    }
}

fn file() -> PathBuf {
    config::user_folder().join("bluecosm/calendars.ron")
}

/// When the list last changed, to know whether to read it again
pub fn changed() -> Option<SystemTime> {
    fs::metadata(file()).ok()?.modified().ok()
}

pub fn read() -> Vec<Calendar> {
    let words = match fs::read_to_string(file()) {
        Ok(words) => words,
        Err(why) => {
            if why.kind() != io::ErrorKind::NotFound {
                eprintln!("The calendars can't be read: {why}");
            }
            return Vec::new();
        }
    };
    ron::from_str(&words).unwrap_or_else(|why| {
        eprintln!("The calendars can't be read: {why}");
        Vec::new()
    })
}

pub fn write(calendars: &[Calendar]) -> io::Result<()> {
    let pretty = ron::ser::PrettyConfig::default();
    let words = ron::ser::to_string_pretty(calendars, pretty).map_err(io::Error::other)?;
    let file = file();
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("ron.new");
    // One that was left behind could be open to others
    if let Err(why) = fs::remove_file(&new)
        && why.kind() != io::ErrorKind::NotFound
    {
        return Err(why);
    }
    let mut options = OpenOptions::new();
    let options = options.write(true).create_new(true).mode(0o600);
    let mut open = options.open(&new)?;
    open.write_all(words.as_bytes())?;
    open.sync_all()?;
    fs::rename(new, file)
}

/// The file that an address stands for, if it isn't one on the web
pub fn local(address: &str) -> Option<PathBuf> {
    if let Some(rest) = address.strip_prefix("~/") {
        return std::env::home_dir().map(|home| home.join(rest));
    }
    let path = address.strip_prefix("file://").unwrap_or(address);
    path.starts_with('/').then(|| PathBuf::from(path))
}

/// What to ask on the web. Nothing is asked where others could listen in.
fn on_the_web(address: &str) -> Option<String> {
    let is_plain = |it: &str| {
        !it.chars()
            .any(|sign| sign.is_control() || " \"\\".contains(sign))
    };
    let (scheme, rest) = address.split_once("://")?;
    let is_known = ["https", "webcal", "webcals"].contains(&scheme.to_lowercase().as_str());
    (is_known && is_plain(rest)).then(|| format!("https://{rest}"))
}

async fn words_of(address: &str) -> Result<String, String> {
    if let Some(path) = local(address) {
        let read = tokio::task::spawn_blocking(move || {
            if fs::metadata(&path)?.len() > MOST {
                return Err(io::Error::other("it is too large"));
            }
            fs::read(path)
        });
        let words = read.await.map_err(|why| why.to_string())?;
        let words = words.map_err(|why| why.to_string())?;
        return Ok(String::from_utf8_lossy(&words).into_owned());
    }
    let address = on_the_web(address).ok_or("it is neither a web address nor a file")?;
    let mut curl = Command::new("curl")
        .args(["--silent", "--show-error", "--fail", "--location"])
        .args([
            "--compressed",
            "--globoff",
            "--proto",
            "=https",
            "--max-time",
            "30",
        ])
        .args(["--max-filesize", &MOST.to_string(), "--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|why| format!("curl can't be started: {why}"))?;
    if let Some(mut input) = curl.stdin.take() {
        let asked = format!("url = \"{address}\"\n");
        let asked = input.write_all(asked.as_bytes());
        asked.await.map_err(|why| why.to_string())?;
    }
    let answer = curl.wait_with_output().await;
    let answer = answer.map_err(|why| why.to_string())?;
    if !answer.status.success() {
        return Err(String::from_utf8_lossy(&answer.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&answer.stdout).into_owned())
}

/// The name that a calendar has for itself, if it has one, and what happens in it
pub async fn look(address: String) -> Result<(Option<String>, Vec<Happening>), String> {
    let words = words_of(&address).await?;
    let look = tokio::task::spawn_blocking(move || {
        let today = ZonedDateTime::now().date();
        let from = today.checked_sub(BACK.months()).unwrap_or(today);
        let to = today.checked_add(AHEAD.months()).unwrap_or(today);
        let book = Book::of(&words, &TimeZone::system()).ok_or("it is no calendar")?;
        Ok((book.name.clone(), book.between(from, to)))
    });
    look.await.map_err(|why| why.to_string())?
}

/// How `bluecosm-saver` is asked for what comes next
pub const COMING: &str = "--coming";
/// How far ahead that is, in days, and how much of it
const SOON: i32 = 14;
const FEW: usize = 200;
/// How long the calendars may take in all
const WAIT: Duration = Duration::from_secs(40);

/// When something in the calendars starts, in the next days
pub async fn what_comes() -> Vec<DateTime> {
    let looks = read().into_iter().map(|calendar| look(calendar.address));
    let found = futures::future::join_all(looks).await;
    let all = found.into_iter().filter_map(|found| match found {
        Ok((_, happenings)) => Some(happenings),
        Err(why) => {
            // Not which one, since its address is as good as a password
            eprintln!("A calendar can't be read: {why}");
            None
        }
    });
    let now = ZonedDateTime::now().datetime();
    let end = now.checked_add(SOON.days()).unwrap_or(now);
    let coming = all.flatten().filter(|it| !it.is_all_day);
    let mut starts: Vec<_> = coming.map(|it| it.start).collect();
    starts.retain(|start| (now..end).contains(start));
    starts.sort_unstable();
    starts.truncate(FEW);
    starts
}

/// The same, from another program. The lock screen has the password in its memory, so it never touches
/// what comes from the web. It only gets times.
pub async fn ask_what_comes() -> io::Result<Vec<DateTime>> {
    if read().is_empty() {
        return Ok(Vec::new());
    }
    /// More than all of the times take, in bytes
    const MOST: u64 = 16 * 1024;
    // It is where this program is, also while someone tries them
    let program = std::env::current_exe()?.with_file_name("bluecosm-saver");
    let mut asked = Command::new(program)
        .arg(COMING)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut words = String::new();
    if let Some(output) = asked.stdout.take() {
        timeout(WAIT, output.take(MOST).read_to_string(&mut words)).await??;
    }
    Ok(starts_in(&words))
}

fn starts_in(words: &str) -> Vec<DateTime> {
    let starts = words.lines().filter_map(|line| line.parse().ok());
    starts.take(FEW).collect()
}

/// What to call a calendar that has no name for itself
pub fn name_of(address: &str) -> String {
    if let Some(path) = local(address) {
        let name = path.file_stem().unwrap_or_default();
        return name.to_string_lossy().into_owned();
    }
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    rest.split('/').next().unwrap_or(rest).to_owned()
}

/// A line of the file, such as "DTSTART;TZID=Europe/Berlin:20261224T100000"
struct Line<'a> {
    name: String,
    /// What stands between the name and the value
    more: Vec<(String, &'a str)>,
    value: &'a str,
}

impl<'a> Line<'a> {
    fn of(line: &'a str) -> Option<Self> {
        let mut is_quoted = false;
        let end = line.find(|sign| {
            is_quoted ^= sign == '"';
            sign == ':' && !is_quoted
        })?;
        let mut parts = line[..end].split(';');
        let name = parts.next()?.to_uppercase();
        let more = parts.filter_map(|part| part.split_once('='));
        let more = more.map(|(name, value)| (name.to_uppercase(), value.trim_matches('"')));
        Some(Self {
            name,
            more: more.collect(),
            value: &line[end + 1..],
        })
    }

    fn more(&self, name: &str) -> Option<&'a str> {
        let found = self.more.iter().find(|(known, _)| known == name);
        found.map(|(_, value)| *value)
    }
}

/// Puts lines together that were broken because they were long.
fn unfold(words: &str) -> String {
    let words = words.replace("\r\n", "\n");
    words.replace("\n ", "").replace("\n\t", "")
}

fn plain(words: &str) -> String {
    let mut plain = String::with_capacity(words.len());
    let mut signs = words.chars();
    while let Some(sign) = signs.next() {
        match sign {
            '\\' => match signs.next() {
                Some('n' | 'N') => plain.push(' '),
                Some(sign) => plain.push(sign),
                None => {}
            },
            sign if sign.is_control() => plain.push(' '),
            sign => plain.push(sign),
        }
    }
    plain.trim().to_owned()
}

/// A time as it is written down
#[derive(Debug, Clone, PartialEq)]
struct Moment {
    at: DateTime,
    zone: TimeZone,
    is_day: bool,
}

impl Moment {
    fn zoned(&self) -> Option<ZonedDateTime> {
        self.at.to_zoned_datetime(self.zone.clone()).ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

/// How often something happens again
#[derive(Debug, Clone)]
struct Rule {
    every: Every,
    interval: i64,
    count: Option<usize>,
    until: Option<(DateTime, bool)>,
    /// Such as the second Tuesday, or every one if there is no number
    weekdays: Vec<(i8, Weekday)>,
    month_days: Vec<i8>,
    months: Vec<i8>,
    /// Which of the days that fit count, from the first or the last one on
    positions: Vec<i32>,
    week_start: Weekday,
}

fn weekday(words: &str) -> Option<Weekday> {
    Some(match words {
        "MO" => Weekday::Monday,
        "TU" => Weekday::Tuesday,
        "WE" => Weekday::Wednesday,
        "TH" => Weekday::Thursday,
        "FR" => Weekday::Friday,
        "SA" => Weekday::Saturday,
        "SU" => Weekday::Sunday,
        _ => return None,
    })
}

fn day_and_time(words: &str) -> Option<(DateTime, bool)> {
    let words = words.trim().trim_end_matches('Z');
    if words.len() == 8 {
        let day = Date::strptime("%Y%m%d", words).ok()?;
        return Some((day.at(0, 0, 0, 0), true));
    }
    let time = DateTime::strptime("%Y%m%dT%H%M%S", words).ok()?;
    Some((time, false))
}

impl Rule {
    /// None if it is one of the rare rules that aren't known here.
    fn of(words: &str) -> Option<Self> {
        let mut rule = Self {
            every: Every::Day,
            interval: 1,
            count: None,
            until: None,
            weekdays: Vec::new(),
            month_days: Vec::new(),
            months: Vec::new(),
            positions: Vec::new(),
            week_start: Weekday::Monday,
        };
        let mut has_every = false;
        let words = words.to_uppercase();
        for part in words.split(';').filter(|part| !part.is_empty()) {
            let (name, value) = part.split_once('=')?;
            let mut values = value.split(',');
            match name {
                "FREQ" => {
                    has_every = true;
                    rule.every = match value {
                        "DAILY" => Every::Day,
                        "WEEKLY" => Every::Week,
                        "MONTHLY" => Every::Month,
                        "YEARLY" => Every::Year,
                        _ => return None,
                    };
                }
                "INTERVAL" => rule.interval = value.parse().ok().filter(|it| *it > 0)?,
                "COUNT" => rule.count = Some(value.parse().ok()?),
                "UNTIL" => {
                    let (at, is_day) = day_and_time(value)?;
                    rule.until = Some((at, value.ends_with('Z') && !is_day));
                    if is_day {
                        rule.until = Some((at.date().at(23, 59, 59, 0), false));
                    }
                }
                "BYDAY" => {
                    for value in values {
                        let (number, day) = value.split_at_checked(value.len().checked_sub(2)?)?;
                        let number = match number {
                            "" => 0,
                            number => number.trim_start_matches('+').parse().ok()?,
                        };
                        rule.weekdays.push((number, weekday(day)?));
                    }
                }
                "BYMONTHDAY" => {
                    rule.month_days = values.map(|it| it.parse().ok()).collect::<Option<_>>()?;
                }
                "BYMONTH" => {
                    rule.months = values.map(|it| it.parse().ok()).collect::<Option<_>>()?;
                }
                "BYSETPOS" => {
                    rule.positions = values.map(|it| it.parse().ok()).collect::<Option<_>>()?;
                }
                "WKST" => rule.week_start = weekday(values.next()?)?,
                "BYHOUR" | "BYMINUTE" | "BYSECOND" | "BYYEARDAY" | "BYWEEKNO" => return None,
                _ => {}
            }
        }
        has_every.then_some(rule)
    }

    /// The days of the round with this number, in order. The first round has the first day in it.
    fn round(&self, first: Date, number: i64) -> Option<Vec<Date>> {
        let step = number.checked_mul(self.interval)?;
        let mut days = match self.every {
            Every::Day => {
                let day = first.checked_add(Span::new().try_days(step).ok()?).ok()?;
                let fits = (self.weekdays.is_empty()
                    || self.weekdays.iter().any(|(_, it)| *it == day.weekday()))
                    && (self.month_days.is_empty() || self.is_month_day(day));
                if fits { vec![day] } else { Vec::new() }
            }
            Every::Week => {
                let since = first.weekday().since(self.week_start);
                let start = first.checked_sub(i64::from(since).days()).ok()?;
                let start = start.checked_add(Span::new().try_weeks(step).ok()?).ok()?;
                let days = (0..7).filter_map(|day| start.checked_add(i64::from(day).days()).ok());
                let fits = |day: &Date| match self.weekdays.as_slice() {
                    [] => day.weekday() == first.weekday(),
                    all => all.iter().any(|(_, it)| *it == day.weekday()),
                };
                days.filter(fits).collect()
            }
            Every::Month => {
                let step = Span::new().try_months(step).ok()?;
                self.days_of(first.first_of_month().checked_add(step).ok()?, first)
            }
            Every::Year => {
                let year = i16::try_from(i64::from(first.year()).checked_add(step)?).ok()?;
                let start = Date::new(year, 1, 1).ok()?;
                if self.months.is_empty() && !self.weekdays.is_empty() && self.month_days.is_empty()
                {
                    self.weekdays_in(start, start.days_in_year())
                } else {
                    let own = [first.month()];
                    let months = if !self.months.is_empty() {
                        self.months.as_slice()
                    } else if self.month_days.is_empty() {
                        own.as_slice()
                    } else {
                        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]
                    };
                    let months = months.iter().filter_map(|it| Date::new(year, *it, 1).ok());
                    months
                        .flat_map(|month| self.days_of(month, first))
                        .collect()
                }
            }
        };
        days.retain(|day| self.months.is_empty() || self.months.contains(&day.month()));
        days.sort_unstable();
        days.dedup();
        if !self.positions.is_empty() {
            let count = days.len() as i32;
            let mut places: Vec<_> = self.positions.iter().filter(|it| **it != 0).collect();
            places.sort_unstable_by_key(|it| if **it > 0 { **it - 1 } else { count + **it });
            let place = |it: &i32| if *it > 0 { it - 1 } else { count + it };
            let chosen = places.into_iter().map(place);
            let chosen = chosen.filter_map(|it| days.get(usize::try_from(it).ok()?).copied());
            days = chosen.collect();
            days.dedup();
        }
        Some(days)
    }

    fn is_month_day(&self, day: Date) -> bool {
        let from_end = day.day() - day.days_in_month() - 1;
        let mut wanted = self.month_days.iter();
        wanted.any(|it| *it == day.day() || *it == from_end)
    }

    /// The days that fit in the month that starts here
    fn days_of(&self, month: Date, first: Date) -> Vec<Date> {
        let length = i16::from(month.days_in_month());
        if !self.month_days.is_empty() {
            let days =
                (1..=month.days_in_month()).filter_map(|day| month.with().day(day).build().ok());
            let fits = |day: &Date| {
                self.is_month_day(*day)
                    && (self.weekdays.is_empty()
                        || self.weekdays.iter().any(|(_, it)| *it == day.weekday()))
            };
            days.filter(fits).collect()
        } else if !self.weekdays.is_empty() {
            self.weekdays_in(month, length)
        } else {
            // A month without such a day is left out
            let day = month.with().day(first.day()).build();
            day.into_iter().collect()
        }
    }

    /// Such as the last Friday, or all of them, within so many days
    fn weekdays_in(&self, start: Date, length: i16) -> Vec<Date> {
        let mut all = Vec::new();
        for (number, weekday) in &self.weekdays {
            let to_first = i16::from(weekday.since(start.weekday()));
            let places: Vec<_> = (to_first..length).step_by(7).collect();
            let chosen: &[i16] = match *number {
                0 => &places,
                number => {
                    let count = places.len() as isize;
                    let number = isize::from(number);
                    let at = if number > 0 {
                        number - 1
                    } else {
                        count + number
                    };
                    let at = usize::try_from(at).ok().and_then(|at| places.get(at..=at));
                    at.unwrap_or_default()
                }
            };
            let day = |away: &i16| start.checked_add(i64::from(*away).days()).ok();
            all.extend(chosen.iter().filter_map(day));
        }
        all
    }

    /// Whether the time is after the last one
    fn is_over(&self, at: &Moment) -> bool {
        match self.until {
            Some((until, true)) => {
                let until = until.to_zoned_datetime(TimeZone::UTC).ok();
                at.zoned()
                    .zip(until)
                    .is_some_and(|(at, until)| at.timestamp() > until.timestamp())
            }
            Some((until, false)) => at.at > until,
            None => false,
        }
    }
}

#[derive(Debug, Default)]
struct Event {
    id: String,
    name: String,
    start: Option<Moment>,
    end: Option<Moment>,
    length: Option<SignedDuration>,
    rule: Option<Rule>,
    /// Left out of what happens again
    except: Vec<Moment>,
    also: Vec<Moment>,
    /// Which one of those that happen again this is, if it is a changed one
    instead_of: Option<Moment>,
    is_cancelled: bool,
}

/// All that is in a calendar
struct Book {
    name: Option<String>,
    events: Vec<Event>,
    here: TimeZone,
}

impl Book {
    fn of(words: &str, here: &TimeZone) -> Option<Self> {
        let words = unfold(words);
        let words = words.trim_start_matches('\u{feff}').trim_start();
        if !words
            .get(..15)
            .is_some_and(|it| it.eq_ignore_ascii_case("BEGIN:VCALENDAR"))
        {
            return None;
        }
        let zones = zones(words);
        let mut book = Self {
            name: None,
            events: Vec::new(),
            here: here.clone(),
        };
        let mut event: Option<Event> = None;
        // An event can have others in it, such as its alarms
        let mut inside = 0;
        for line in words.lines().filter_map(Line::of) {
            let value = line.value;
            match (line.name.as_str(), &mut event) {
                ("BEGIN", None) if value.eq_ignore_ascii_case("VEVENT") => {
                    event = Some(Event::default());
                }
                ("BEGIN", Some(_)) => inside += 1,
                ("END", Some(_)) if inside > 0 => inside -= 1,
                ("END", Some(_)) => book.events.extend(event.take()),
                (_, Some(_)) if inside > 0 => {}
                ("X-WR-CALNAME", None) => {
                    book.name = Some(plain(value)).filter(|name| !name.is_empty());
                }
                (_, None) => {}
                ("UID", Some(event)) => value.clone_into(&mut event.id),
                ("SUMMARY", Some(event)) => event.name = plain(value),
                ("STATUS", Some(event)) => {
                    event.is_cancelled = value.eq_ignore_ascii_case("CANCELLED");
                }
                ("DTSTART", Some(event)) => event.start = moment(&line, value, &zones, here),
                ("DTEND", Some(event)) => event.end = moment(&line, value, &zones, here),
                ("DURATION", Some(event)) => {
                    let span = value.parse::<Span>().ok();
                    event.length = span.and_then(|span| {
                        span.to_duration(jiff::SpanRelativeTo::days_are_24_hours())
                            .ok()
                    });
                }
                ("RRULE", Some(event)) => event.rule = Rule::of(value),
                ("EXDATE", Some(event)) => {
                    let all = value.split(',');
                    let all = all.filter_map(|value| moment(&line, value, &zones, here));
                    event.except.extend(all);
                }
                ("RDATE", Some(event)) => {
                    let all = value.split(',');
                    let all = all.filter_map(|value| moment(&line, value, &zones, here));
                    event.also.extend(all);
                }
                ("RECURRENCE-ID", Some(event)) => {
                    event.instead_of = moment(&line, value, &zones, here);
                }
                _ => {}
            }
        }
        Some(book)
    }

    /// What happens from the one day until the other, the earliest first
    fn between(&self, from: Date, to: Date) -> Vec<Happening> {
        // Those that were changed are in the list themselves
        let mut changed: HashMap<&str, Vec<&Moment>> = HashMap::new();
        for event in &self.events {
            if let Some(moment) = &event.instead_of {
                changed.entry(&event.id).or_default().push(moment);
            }
        }
        let mut all = Vec::new();
        for event in self.events.iter().filter(|event| !event.is_cancelled) {
            let Some(start) = &event.start else {
                continue;
            };
            let length = event.length(start);
            let mut add = |start: &Moment| {
                let happening = self.happening(event, start, length);
                all.extend(happening.filter(|it| it.last_day() >= from && it.start.date() < to));
            };
            if event.instead_of.is_some() {
                add(start);
                continue;
            }
            let empty = Vec::new();
            let changed = changed.get(event.id.as_str()).unwrap_or(&empty);
            let is_out = |at: &Moment| {
                let mut out = event.except.iter().chain(changed.iter().copied());
                out.any(|out| is_same(out, at))
            };
            for start in event.starts(start, to) {
                if !is_out(&start) {
                    add(&start);
                }
            }
        }
        all.sort_by(|one, other| {
            let order = |it: &Happening| (it.start, !it.is_all_day, it.end);
            order(one).cmp(&order(other))
        });
        all
    }

    fn happening(
        &self,
        event: &Event,
        start: &Moment,
        length: SignedDuration,
    ) -> Option<Happening> {
        let name = if event.name.is_empty() {
            "Without a name".to_owned()
        } else {
            event.name.clone()
        };
        let (start, end) = if start.is_day {
            (start.at, start.at.checked_add(length).ok()?)
        } else {
            let start = start.zoned()?;
            let end = start.checked_add(length).ok()?;
            let here = |time: ZonedDateTime| time.with_time_zone(self.here.clone()).datetime();
            (here(start), here(end))
        };
        Some(Happening {
            name,
            start,
            end,
            is_all_day: event.start.as_ref().is_some_and(|it| it.is_day),
        })
    }
}

/// Whether both are the same time, or one is the day of the other
fn is_same(one: &Moment, other: &Moment) -> bool {
    if one.is_day || other.is_day {
        return one.at.date() == other.at.date();
    }
    let time = |it: &Moment| it.zoned().map(|it| it.timestamp());
    time(one) == time(other)
}

impl Event {
    fn length(&self, start: &Moment) -> SignedDuration {
        let to_end = self.end.as_ref().and_then(|end| {
            if start.is_day {
                Some(end.at.duration_since(start.at))
            } else {
                Some(end.zoned()?.duration_since(&start.zoned()?))
            }
        });
        let usual = if start.is_day {
            SignedDuration::from_hours(24)
        } else {
            SignedDuration::ZERO
        };
        let length = to_end.or(self.length).unwrap_or(usual);
        length.max(if start.is_day {
            usual
        } else {
            SignedDuration::ZERO
        })
    }

    /// When it starts each time, until this day
    fn starts(&self, start: &Moment, to: Date) -> Vec<Moment> {
        let at = |at: DateTime| Moment {
            at,
            ..start.clone()
        };
        let mut starts = vec![start.clone()];
        starts.extend(self.also.iter().cloned());
        let Some(rule) = &self.rule else {
            return starts;
        };
        let first = start.at.date();
        // The first one counts, whether it fits or not
        let mut count = 1;
        for number in 0..PATIENCE {
            let Some(days) = rule.round(first, number as i64) else {
                break;
            };
            for day in days.into_iter().filter(|day| *day > first) {
                let next = at(day.to_datetime(start.at.time()));
                if day >= to || rule.is_over(&next) || rule.count.is_some_and(|most| count >= most)
                {
                    return starts;
                }
                count += 1;
                starts.push(next);
            }
        }
        starts
    }
}

/// The time that a line tells. Without a zone, it is the time wherever one is.
fn moment(
    line: &Line<'_>,
    value: &str,
    zones: &HashMap<String, TimeZone>,
    here: &TimeZone,
) -> Option<Moment> {
    // One of several can be a time with its end
    let value = value.split('/').next()?;
    let (at, is_day) = day_and_time(value)?;
    let zone = if value.ends_with('Z') {
        TimeZone::UTC
    } else {
        let zone = line.more("TZID").map(|name| {
            let own = || zones.get(name).cloned();
            known_zone(name)
                .or_else(own)
                .unwrap_or_else(|| here.clone())
        });
        zone.unwrap_or_else(|| here.clone())
    };
    Some(Moment { at, zone, is_day })
}

/// A zone by its usual name, which can have something in front of it
fn known_zone(name: &str) -> Option<TimeZone> {
    let mut name = name.trim_start_matches('/');
    loop {
        if let Ok(zone) = TimeZone::get(name) {
            return Some(zone);
        }
        name = name.split_once('/')?.1;
    }
}

/// The zones that the calendar describes itself. Outlook has names of its own for them.
fn zones(words: &str) -> HashMap<String, TimeZone> {
    #[derive(Default)]
    struct Part {
        offset: Option<i32>,
        start: Option<DateTime>,
        rule: Option<Rule>,
    }
    let mut zones = HashMap::new();
    let mut name = None;
    // The time without and with daylight saving, as it is lately
    let mut parts: [Option<Part>; 2] = [None, None];
    let mut part: Option<(usize, Part)> = None;
    for line in words.lines().filter_map(Line::of) {
        let value = line.value.trim();
        match (line.name.as_str(), &mut part) {
            ("BEGIN", _) => match value.to_uppercase().as_str() {
                "VTIMEZONE" => {
                    name = None;
                    parts = [None, None];
                }
                "STANDARD" => part = Some((0, Part::default())),
                "DAYLIGHT" => part = Some((1, Part::default())),
                _ => {}
            },
            ("TZID", None) => name = Some(value.to_owned()),
            ("TZOFFSETTO", Some((_, part))) => part.offset = seconds(value),
            ("DTSTART", Some((_, part))) => part.start = day_and_time(value).map(|(at, _)| at),
            ("RRULE", Some((_, part))) => part.rule = Rule::of(value),
            ("END", _) => match value.to_uppercase().as_str() {
                "STANDARD" | "DAYLIGHT" => {
                    if let Some((at, part)) = part.take() {
                        let known = parts[at].as_ref();
                        if known.is_none_or(|known| known.start <= part.start) {
                            parts[at] = Some(part);
                        }
                    }
                }
                "VTIMEZONE" => {
                    let turn = |part: &Part| {
                        let (rule, start) = (part.rule.as_ref()?, part.start?);
                        let (number, weekday) = *rule.weekdays.first()?;
                        let week = if number < 0 { 5 } else { number };
                        let month = rule.months.first()?;
                        let day = weekday.to_sunday_zero_offset();
                        let time = start.time().strftime("%H:%M:%S");
                        Some(format!("M{month}.{week}.{day}/{time}"))
                    };
                    let [standard, daylight] = &parts;
                    let offset = |part: &Option<Part>| part.as_ref()?.offset;
                    let mut words = offset(standard).map(|it| format!("<STD>{}", posix(it)));
                    if let Some(((words, offset), (standard, daylight))) = words
                        .as_mut()
                        .zip(offset(daylight))
                        .zip(standard.as_ref().zip(daylight.as_ref()))
                        && let Some((starts, ends)) = turn(daylight).zip(turn(standard))
                    {
                        *words += &format!("<DST>{},{starts},{ends}", posix(offset));
                    }
                    let zone = words.and_then(|words| TimeZone::posix(&words).ok());
                    zones.extend(name.take().zip(zone));
                }
                _ => {}
            },
            _ => {}
        }
    }
    zones
}

/// "+0130" in seconds
fn seconds(offset: &str) -> Option<i32> {
    let (sign, rest) = match offset.split_at_checked(1)? {
        ("-", rest) => (-1, rest),
        ("+", rest) => (1, rest),
        _ => return None,
    };
    let part = |at: usize| rest.get(at..at + 2)?.parse::<i32>().ok();
    Some(sign * (part(0)? * 3600 + part(2)? * 60))
}

/// An offset the other way round, as such descriptions of a zone have it
fn posix(offset: i32) -> String {
    let sign = if offset > 0 { "-" } else { "" };
    let offset = offset.abs();
    format!("{sign}{:02}:{:02}", offset / 3600, offset / 60 % 60)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn only_times_come_from_another_program() {
        let start = date(2026, 12, 30).at(9, 30, 0, 0);
        let words = format!("{start}\nBEGIN:VCALENDAR\n\n{start}\n");
        assert_eq!(starts_in(&words), [start, start]);
        assert_eq!(starts_in(&words.repeat(500)).len(), FEW);
    }

    fn book(events: &str) -> Book {
        let words =
            format!("BEGIN:VCALENDAR\r\nX-WR-CALNAME:Home\\, sweet\r\n{events}END:VCALENDAR");
        let here = TimeZone::get("Europe/Berlin").expect("it is known");
        Book::of(&words, &here).expect("it is a calendar")
    }

    fn event(lines: &str) -> String {
        format!("BEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Tea\r\n{lines}\r\nEND:VEVENT\r\n")
    }

    /// The days that something happens on, in a year from now on
    fn days(lines: &str) -> Vec<String> {
        let all = book(&event(lines)).between(date(2026, 1, 1), date(2027, 1, 1));
        let day = |it: &Happening| it.start.date().strftime("%m-%d").to_string();
        all.iter().map(day).collect()
    }

    #[test]
    fn a_calendar_has_names_and_times() {
        let words = "BEGIN:VEVENT\r\nUID:2\r\nSUMMARY:Call with\r\n  Ines\\; or not\r\n\
            DTSTART:20261224T090000Z\r\nDTEND:20261224T093000Z\r\n\
            BEGIN:VALARM\r\nSUMMARY:Ring\r\nEND:VALARM\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nUID:3\r\nDTSTART;VALUE=DATE:20261224\r\nDTEND;VALUE=DATE:20261227\r\n\
            END:VEVENT\r\n\
            BEGIN:VEVENT\r\nUID:4\r\nSUMMARY:Gone\r\nSTATUS:CANCELLED\r\nDTSTART:20261224T090000Z\r\n\
            END:VEVENT\r\n";
        let book = book(words);
        assert_eq!(book.name.as_deref(), Some("Home, sweet"));
        let all = book.between(date(2026, 12, 1), date(2027, 1, 1));
        let [holiday, call] = all.as_slice() else {
            panic!("there are two: {all:?}");
        };
        assert_eq!(call.name, "Call with Ines; or not");
        assert_eq!(call.start, date(2026, 12, 24).at(10, 0, 0, 0));
        assert_eq!(call.end, date(2026, 12, 24).at(10, 30, 0, 0));
        assert!(holiday.is_all_day && holiday.is_on(date(2026, 12, 26)));
        assert!(!holiday.is_on(date(2026, 12, 27)), "it ends before that");
        assert!(Book::of("<html>", &TimeZone::UTC).is_none());
    }

    #[test]
    fn things_happen_again() {
        let week = "DTSTART;TZID=Europe/Berlin:20260105T100000\r\nRRULE:FREQ=WEEKLY;";
        let list = days(&format!("{week}INTERVAL=2;BYDAY=MO,WE;COUNT=5"));
        assert_eq!(list, ["01-05", "01-07", "01-19", "01-21", "02-02"]);
        let list = days(&format!("{week}UNTIL=20260119T090000Z"));
        assert_eq!(list, ["01-05", "01-12", "01-19"]);

        let month = "DTSTART;VALUE=DATE:20260130\r\nRRULE:FREQ=MONTHLY;COUNT=3";
        assert_eq!(days(month), ["01-30", "03-30", "04-30"]);
        let last = format!("{month};BYDAY=-1FR");
        assert_eq!(days(&last), ["01-30", "02-27", "03-27"]);
        let workday = format!("{month};BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1");
        assert_eq!(days(&workday), ["01-30", "02-27", "03-31"]);

        let year = "DTSTART;VALUE=DATE:19900229\r\nRRULE:FREQ=YEARLY";
        assert!(days(year).is_empty(), "there is no such day");
        let year = "DTSTART;VALUE=DATE:19900228\r\nRRULE:FREQ=YEARLY";
        assert_eq!(days(year), ["02-28"]);
        let year = "DTSTART;VALUE=DATE:20201126\r\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=4TH";
        assert_eq!(days(year), ["11-26"]);
    }

    #[test]
    fn some_of_them_are_changed_or_left_out() {
        let tea = event(
            "DTSTART;TZID=Europe/Berlin:20260105T100000\r\nDTEND;TZID=Europe/Berlin:20260105T110000\r\n\
             RRULE:FREQ=DAILY;COUNT=4\r\nEXDATE;TZID=Europe/Berlin:20260106T100000",
        );
        let moved = event("RECURRENCE-ID:20260107T090000Z\r\nDTSTART:20260120T090000Z");
        let all = book(&(tea + &moved)).between(date(2026, 1, 1), date(2026, 2, 1));
        let days: Vec<_> = all.iter().map(|it| it.start.day()).collect();
        assert_eq!(days, [5, 8, 20]);
        assert_eq!(all[0].end, date(2026, 1, 5).at(11, 0, 0, 0));
    }

    #[test]
    fn it_stays_at_the_same_time_all_year() {
        let zone = "BEGIN:VTIMEZONE\r\nTZID:Eastern Standard Time\r\n\
            BEGIN:STANDARD\r\nDTSTART:16010101T020000\r\nTZOFFSETTO:-0500\r\n\
            RRULE:FREQ=YEARLY;BYDAY=1SU;BYMONTH=11\r\nEND:STANDARD\r\n\
            BEGIN:DAYLIGHT\r\nDTSTART:16010101T020000\r\nTZOFFSETTO:-0400\r\n\
            RRULE:FREQ=YEARLY;BYDAY=2SU;BYMONTH=3\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\n";
        let tea =
            "DTSTART;TZID=Eastern Standard Time:20260115T090000\r\nRRULE:FREQ=MONTHLY;COUNT=7";
        let all = book(&(zone.to_owned() + &event(tea)));
        let all = all.between(date(2026, 1, 1), date(2027, 1, 1));
        let hours: Vec<_> = all.iter().map(|it| it.start.hour()).collect();
        // America turns the clocks two weeks before Europe
        assert_eq!(hours, [15, 15, 14, 15, 15, 15, 15]);
        let prefixed = known_zone("/freeassociation.sourceforge.net/Europe/Berlin");
        assert_eq!(prefixed, TimeZone::get("Europe/Berlin").ok());
    }

    #[test]
    fn only_safe_addresses_are_asked() {
        let web = |address| on_the_web(address);
        assert_eq!(
            web("webcal://a.example/x").as_deref(),
            Some("https://a.example/x")
        );
        assert_eq!(web("http://a.example/x"), None);
        assert_eq!(web("https://a.example/\"\noutput = \"/x"), None);
        assert_eq!(local("/a/b.ics"), Some(PathBuf::from("/a/b.ics")));
        assert_eq!(name_of("https://a.example/x?key=1"), "a.example");
    }
}
