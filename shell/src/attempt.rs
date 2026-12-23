//! Attempts to connect to something: how far each one is, the dashed line that shows it, and why
//! it failed.

use std::time::{Duration, Instant};

use futures::{Stream, StreamExt, channel::mpsc, future::ready, stream};

use crate::motion::mix;

/// What is going on while something connects
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Connecting,
    Address,
}

impl Step {
    fn words(self) -> &'static str {
        match self {
            Self::Connecting => "Connecting…",
            Self::Address => "Getting an address…",
        }
    }
}

/// Why something didn't connect
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    /// For people, in a sentence
    pub why: String,
    /// Whether another password could help
    pub password: bool,
}

impl Failure {
    pub fn new(why: impl Into<String>) -> Self {
        Self {
            why: why.into(),
            password: false,
        }
    }
}

/// News about an attempt that runs
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    Step(Step),
    Ended(Result<(), Failure>),
}

/// Tells how far an attempt is.
#[derive(Debug, Clone)]
pub struct Steps(mpsc::UnboundedSender<News>);

impl Steps {
    pub fn tell(&self, step: Step) {
        // Nobody may be listening any more
        let _ = self.0.unbounded_send(News::Step(step));
    }
}

/// Runs an attempt, and tells how it goes. The end comes last.
pub fn follow<F>(attempt: impl FnOnce(Steps) -> F) -> impl Stream<Item = News>
where
    F: Future<Output = Result<(), Failure>>,
{
    let (sender, news) = mpsc::unbounded();
    let work = attempt(Steps(sender.clone()));
    let work = stream::once(async move {
        let _ = sender.unbounded_send(News::Ended(work.await));
    });
    stream::select(news, work.filter_map(|()| ready(None)))
}

/// How the dashed line looks at one moment
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    /// How much of it is filled, from 0 to 1
    pub filled: f32,
    /// How much it shows, from 0 to 1
    pub shown: f32,
    pub failed: bool,
}

/// How far each step fills the line, and the time in which it does most of that. It never gets
/// there, because nobody knows how long a step takes. Only success fills the line.
const fn reach(step: Step, more_steps: bool) -> (f32, f32) {
    match step {
        Step::Connecting if more_steps => (0.6, 2.5),
        Step::Connecting => (0.92, 6.0),
        Step::Address => (0.95, 2.0),
    }
}

const FILL: f32 = 0.3;
const FADE: f32 = 0.45;
/// How long the line stays before it fades
const STAY: f32 = 0.45;
const SHAKE: f32 = 0.45;

#[derive(Debug, Clone, PartialEq)]
enum Now {
    /// How full the line was when this step began
    Going(Step, f32),
    Connected(f32),
    /// With the reason, unless the page deals with it
    Failed(f32, Option<String>),
}

struct Attempt<K> {
    key: K,
    number: u64,
    /// Whether it tells more than that it is connecting
    more_steps: bool,
    now: Now,
    since: Instant,
    /// For success: whether the news of it has arrived in the list of what is connected
    settled: bool,
}

impl<K> Attempt<K> {
    fn age(&self, now: Instant) -> f32 {
        now.saturating_duration_since(self.since).as_secs_f32()
    }

    fn filled(&self, now: Instant) -> f32 {
        match &self.now {
            Now::Going(step, from) => {
                let (end, pace) = reach(*step, self.more_steps);
                mix(*from, end.max(*from), 1.0 - (-self.age(now) / pace).exp())
            }
            Now::Connected(from) => mix(*from, 1.0, (self.age(now) / FILL).min(1.0)),
            Now::Failed(from, _) => *from,
        }
    }

    fn is_moving(&self, now: Instant) -> bool {
        matches!(self.now, Now::Going(..)) || self.age(now) < STAY + FADE
    }
}

/// The attempts on a page, by what they connect to. A failure stays until the next attempt.
pub struct Attempts<K> {
    list: Vec<Attempt<K>>,
    count: u64,
    more_steps: bool,
}

impl<K: PartialEq + Clone> Attempts<K> {
    /// `more_steps` says whether attempts tell more than that they are connecting.
    pub fn new(more_steps: bool) -> Self {
        Self {
            list: Vec::new(),
            count: 0,
            more_steps,
        }
    }

    fn get(&self, key: &K) -> Option<&Attempt<K>> {
        self.list.iter().find(|attempt| attempt.key == *key)
    }

    /// Starts one, and gives it a number, so that the end of an old one isn't taken for its own.
    pub fn start(&mut self, key: K, now: Instant) -> u64 {
        self.count += 1;
        self.drop(&key);
        self.list.push(Attempt {
            key,
            number: self.count,
            more_steps: self.more_steps,
            now: Now::Going(Step::Connecting, 0.0),
            since: now,
            settled: false,
        });
        self.count
    }

    /// Takes in news. If that was the end, it says of what, and how it went.
    pub fn hear(&mut self, number: u64, news: News, now: Instant) -> Option<(K, Option<Failure>)> {
        let mut attempts = self.list.iter_mut();
        let attempt = attempts.find(|attempt| attempt.number == number)?;
        let filled = attempt.filled(now);
        let (state, end) = match news {
            News::Step(step) => {
                if matches!(attempt.now, Now::Going(old, _) if old == step) {
                    return None;
                }
                (Now::Going(step, filled), None)
            }
            News::Ended(Ok(())) => (Now::Connected(filled), Some(None)),
            News::Ended(Err(failure)) => (
                Now::Failed(filled, Some(failure.why.clone())),
                Some(Some(failure)),
            ),
        };
        attempt.now = state;
        attempt.since = now;
        end.map(|failure| (attempt.key.clone(), failure))
    }

    /// Forgets about one, whatever comes of it.
    pub fn drop(&mut self, key: &K) {
        self.keep(|known| known != key);
    }

    fn keep(&mut self, keep: impl Fn(&K) -> bool) {
        self.list.retain(|attempt| keep(&attempt.key));
    }

    /// Forgets those that still run, for when another one takes their place.
    pub fn replace(&mut self, takes_place: impl Fn(&K) -> bool) {
        self.list
            .retain(|attempt| !matches!(attempt.now, Now::Going(..)) || !takes_place(&attempt.key));
    }

    /// Leaves a failure to the page, which asks for another password. Only the line shows it.
    pub fn hand_over(&mut self, key: &K) {
        let attempts = self.list.iter_mut();
        for attempt in attempts.filter(|attempt| attempt.key == *key) {
            if let Now::Failed(_, why) = &mut attempt.now {
                *why = None;
            }
        }
    }

    /// Forgets the failures, for when the page is left.
    pub fn drop_failures(&mut self) {
        self.list
            .retain(|attempt| !matches!(attempt.now, Now::Failed(..)));
    }

    /// For when it is known how things are now, and what is connected
    pub fn settle(&mut self, is_connected: impl Fn(&K) -> bool, now: Instant) {
        self.list.retain_mut(|attempt| match attempt.now {
            Now::Going(..) => true,
            Now::Connected(_) => {
                attempt.settled = true;
                attempt.is_moving(now)
            }
            Now::Failed(_, None) => attempt.is_moving(now),
            Now::Failed(..) => !is_connected(&attempt.key),
        });
    }

    /// What it is busy with, if it is
    pub fn words(&self, key: &K) -> Option<&'static str> {
        let attempt = self.get(key)?;
        match attempt.now {
            Now::Going(step, _) => Some(step.words()),
            Now::Connected(_) if !attempt.settled => Some(Step::Connecting.words()),
            _ => None,
        }
    }

    /// Why the last attempt failed, if it did
    pub fn failure(&self, key: &K) -> Option<&str> {
        match &self.get(key)?.now {
            Now::Failed(_, why) => why.as_deref(),
            _ => None,
        }
    }

    pub fn line(&self, key: &K, now: Instant) -> Option<Line> {
        let attempt = self.get(key)?;
        let failed = matches!(attempt.now, Now::Failed(..));
        let shown = match attempt.now {
            Now::Going(..) => 1.0,
            _ => 1.0 - ((attempt.age(now) - STAY) / FADE).clamp(0.0, 1.0),
        };
        (shown > 0.0).then(|| Line {
            filled: attempt.filled(now),
            shown,
            failed,
        })
    }

    /// How far to the side a word is, while it shakes after a failure
    pub fn shake(&self, key: &K, now: Instant) -> f32 {
        let Some(attempt) = self.get(key) else {
            return 0.0;
        };
        let time = attempt.age(now) / SHAKE;
        if !matches!(attempt.now, Now::Failed(_, Some(_))) || time >= 1.0 {
            return 0.0;
        }
        const PLACES: [(f32, f32); 6] = [
            (0.0, 0.0),
            (0.15, -5.0),
            (0.35, 5.0),
            (0.55, -3.0),
            (0.75, 2.0),
            (1.0, 0.0),
        ];
        let mut pairs = PLACES.windows(2);
        let pair = pairs.find(|pair| time < pair[1].0);
        pair.map_or(0.0, |pair| {
            let ((start, from), (end, to)) = (pair[0], pair[1]);
            mix(from, to, (time - start) / (end - start))
        })
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.list.iter().any(|attempt| attempt.is_moving(now))
    }
}

/// How long an attempt may take
pub(crate) const LONGEST: Duration = Duration::from_secs(90);

#[cfg(test)]
mod tests {
    use super::*;

    fn later(start: Instant, milliseconds: u64) -> Instant {
        start + Duration::from_millis(milliseconds)
    }

    #[test]
    fn fills_only_when_it_worked() {
        let start = Instant::now();
        let mut attempts = Attempts::new(true);
        let number = attempts.start("work", start);
        let filled = |attempts: &Attempts<_>, time| {
            let line = attempts.line(&"work", later(start, time));
            line.map(|line| line.filled)
        };
        assert_eq!(filled(&attempts, 0), Some(0.0));
        assert!(filled(&attempts, 60_000).unwrap() <= 0.6);
        let before = filled(&attempts, 1000);
        attempts.hear(number, News::Step(Step::Address), later(start, 1000));
        assert_eq!(filled(&attempts, 1000), before, "it doesn't jump");
        assert_eq!(attempts.words(&"work"), Some("Getting an address…"));
        let end = attempts.hear(number, News::Ended(Ok(())), later(start, 2000));
        assert_eq!(end, Some(("work", None)));
        assert!(attempts.words(&"work").is_some(), "until the list says so");
        assert_eq!(filled(&attempts, 2300), Some(1.0));
        assert_eq!(filled(&attempts, 3000), None);
        attempts.settle(|_| true, later(start, 3000));
        assert_eq!(attempts.words(&"work"), None);
        assert!(!attempts.is_moving(later(start, 3000)));
    }

    #[test]
    fn a_failure_stays_until_the_next_attempt() {
        let start = Instant::now();
        let mut attempts = Attempts::new(false);
        let old = attempts.start(1, start);
        let new = attempts.start(1, start);
        let failed = || News::Ended(Err(Failure::new("No answer.")));
        assert_eq!(attempts.hear(old, failed(), start), None);
        assert!(attempts.hear(new, failed(), start).is_some());
        attempts.settle(|_| false, later(start, 5000));
        assert_eq!(attempts.failure(&1), Some("No answer."));
        assert!(attempts.shake(&1, later(start, 67)) < -4.0);
        assert_eq!(attempts.shake(&1, later(start, 500)), 0.0);
        attempts.start(1, start);
        assert_eq!(attempts.failure(&1), None);
    }
}
