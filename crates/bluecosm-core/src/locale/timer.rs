//! The timer and the stopwatch of the hub. They go by the clock, so they are also right after the
//! computer slept.

use std::time::Duration;

use jiff::Timestamp;

/// The longest timer, in minutes
pub const MOST: u32 = 60;

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Ready,
    Runs { end: Timestamp },
    Paused { left: Duration },
    Done,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Timer {
    /// How long it is, in minutes
    pub minutes: u32,
    state: State,
}

impl Default for Timer {
    fn default() -> Self {
        Self {
            minutes: 25,
            state: State::Ready,
        }
    }
}

fn after(time: Timestamp, wait: Duration) -> Timestamp {
    time.checked_add(wait).unwrap_or(Timestamp::MAX)
}

fn between(from: Timestamp, to: Timestamp) -> Duration {
    Duration::try_from(from.duration_until(to)).unwrap_or_default()
}

impl Timer {
    fn whole(&self) -> Duration {
        Duration::from_secs(u64::from(self.minutes) * 60)
    }

    pub fn left(&self, now: Timestamp) -> Duration {
        match self.state {
            State::Ready => self.whole(),
            State::Runs { end } => between(now, end),
            State::Paused { left } => left,
            State::Done => Duration::ZERO,
        }
    }

    pub fn runs(&self) -> bool {
        matches!(self.state, State::Runs { .. })
    }

    pub fn is_done(&self) -> bool {
        self.state == State::Done
    }

    /// Whether it was started and isn't over
    pub fn is_on(&self) -> bool {
        matches!(self.state, State::Runs { .. } | State::Paused { .. })
    }

    /// When it is over, or would be if it was started now. None once it is.
    pub fn end(&self, now: Timestamp) -> Option<Timestamp> {
        match self.state {
            State::Runs { end } => Some(end),
            State::Paused { .. } | State::Ready => Some(after(now, self.left(now))),
            State::Done => None,
        }
    }

    /// Starts it, pauses it or goes on.
    pub fn press(&mut self, now: Timestamp) {
        self.state = match self.state {
            State::Runs { end } => State::Paused {
                left: between(now, end),
            },
            State::Paused { left } => State::Runs {
                end: after(now, left),
            },
            State::Ready | State::Done => State::Runs {
                end: after(now, self.whole()),
            },
        };
    }

    /// Makes it this long, also while it runs.
    pub fn set(&mut self, minutes: u32, now: Timestamp) {
        self.minutes = minutes.clamp(1, MOST);
        let whole = self.whole();
        self.state = match self.state {
            State::Runs { .. } => State::Runs {
                end: after(now, whole),
            },
            State::Paused { .. } => State::Paused { left: whole },
            State::Ready | State::Done => State::Ready,
        };
    }

    pub fn cancel(&mut self) {
        self.state = State::Ready;
    }

    /// Whether it has just become over. It says so once.
    pub fn finish(&mut self, now: Timestamp) -> bool {
        let is_over = matches!(self.state, State::Runs { end } if end <= now);
        if is_over {
            self.state = State::Done;
        }
        is_over
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stopwatch {
    since: Option<Timestamp>,
    before: Duration,
    /// How long it had run at each lap
    pub laps: Vec<Duration>,
}

impl Stopwatch {
    pub fn runs(&self) -> bool {
        self.since.is_some()
    }

    pub fn passed(&self, now: Timestamp) -> Duration {
        let since = self.since.map(|since| between(since, now));
        self.before + since.unwrap_or_default()
    }

    /// Starts it, pauses it or goes on.
    pub fn press(&mut self, now: Timestamp) {
        self.before = self.passed(now);
        self.since = if self.runs() { None } else { Some(now) };
    }

    /// Counts a lap while it runs, and clears it while it doesn't.
    pub fn lap_or_clear(&mut self, now: Timestamp) {
        if self.runs() {
            self.laps.push(self.passed(now));
        } else {
            *self = Self::default();
        }
    }
}

/// "4:05", or "1:04:05". What is left counts a second that has begun.
pub fn clock(time: Duration, is_left: bool) -> String {
    let mut seconds = time.as_secs();
    if is_left && time.subsec_nanos() > 0 {
        seconds += 1;
    }
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    if minutes < 60 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{}:{:02}:{seconds:02}", minutes / 60, minutes % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Timestamp = Timestamp::UNIX_EPOCH;

    fn at(seconds: u64) -> Timestamp {
        after(START, Duration::from_secs(seconds))
    }

    #[test]
    fn a_timer_can_be_paused_and_is_over_once() {
        let mut timer = Timer::default();
        timer.set(5, START);
        timer.press(START);
        timer.press(at(60));
        assert_eq!(timer.left(at(1000)), Duration::from_secs(240));
        timer.press(at(1000));
        assert!(!timer.finish(at(1239)));
        assert!(timer.finish(at(1240)) && timer.is_done());
        assert!(!timer.finish(at(1241)), "it was said already");
        timer.press(at(2000));
        assert_eq!(timer.left(at(2000)), Duration::from_secs(300), "again");
    }

    #[test]
    fn a_stopwatch_counts_laps() {
        let mut watch = Stopwatch::default();
        watch.press(START);
        watch.lap_or_clear(at(10));
        watch.press(at(15));
        assert_eq!(watch.passed(at(100)), Duration::from_secs(15));
        assert_eq!(watch.laps, [Duration::from_secs(10)]);
        watch.lap_or_clear(at(100));
        assert_eq!(watch, Stopwatch::default());
    }

    #[test]
    fn times_are_short() {
        assert_eq!(clock(Duration::from_secs(65), false), "1:05");
        assert_eq!(clock(Duration::from_millis(64_200), true), "1:05");
        assert_eq!(clock(Duration::from_millis(64_200), false), "1:04");
        assert_eq!(clock(Duration::from_secs(3_725), true), "1:02:05");
    }
}
