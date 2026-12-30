//! The Displays page: where the displays are next to each other, and how each is set up. What could
//! leave a screen dark asks whether to stay, and goes back by itself.

use std::{
    io,
    time::{Duration, Instant},
};

use bluecosm_core::hardware::system::{self, System};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::services::displays::{
    self, Adaptive, Adapts, Display, SCALE_STEP, SCALES, Turn, rate_label, settle,
};
use bluecosm_ui::widgets::arrangement::{Act, Side, Tile};
use bluecosm_ui::widgets::gallery::Offer;
use bluecosm_ui::widgets::page::Group;
use iced::{Element, Rectangle, Task};

use crate::{Found, Page};

const ENABLE: &str = "Enable display";
const MIRRORING: &str = "Mirroring";
const RESOLUTION: &str = "Resolution";
const RATE: &str = "Refresh rate";
const ADAPTIVE: &str = "Variable refresh rate";
const SCALE: &str = "Scale";
const ORIENTATION: &str = "Orientation";
const BRIGHTNESS: &str = "Brightness";
const WHICH: &str = "Show which display is which";
const NUMBERS: &str = "bluecosm-display-numbers";
/// How long there is to answer, as in COSMIC
const ANSWER: Duration = Duration::from_secs(10);
/// How long the pill at the bottom stays
const PILL: Duration = Duration::from_secs(5);

pub const SETTINGS: &[Found] = &[
    Found(Page::Displays, ENABLE),
    Found(Page::Displays, MIRRORING),
    Found(Page::Displays, RESOLUTION),
    Found(Page::Displays, RATE),
    Found(Page::Displays, ADAPTIVE),
    Found(Page::Displays, SCALE),
    Found(Page::Displays, ORIENTATION),
    Found(Page::Displays, BRIGHTNESS),
    Found(Page::Displays, WHICH),
];

#[derive(Debug, Clone)]
pub enum Message {
    /// What there is, unless something changed since this was asked
    Listed(u64, Result<Vec<Display>, String>),
    Changed(Result<(), String>, Vec<Display>),
    Choose(String),
    Act(String, Act),
    Toggle(Fold),
    Enable,
    Mirror(Mirroring),
    Size((u32, u32)),
    Rate(u32),
    Adaptive(Adaptive),
    /// While the line moves, only the picture follows
    Scale(u32),
    UseScale,
    Turn(Turn),
    Which,
    Keep,
    Revert,
    /// The time to answer this question is over
    TimeUp(u64),
    Dismiss(u64),
}

/// How a display and another one show the same
#[derive(Debug, Clone, PartialEq)]
pub enum Mirroring {
    No,
    /// The other one shows the picture of this one
    Project(String),
    /// This one shows the picture of the other one
    Mirror(String),
}

/// What can be open on the page
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fold {
    Mirroring,
    Size,
    Rate,
    Adaptive,
    Turn,
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Displays(message)
    }
}

/// A row with choices, which are what they are called, whether they are in use, and what they do
type Choices = Vec<(String, bool, Message)>;

pub struct State {
    is_here: bool,
    /// How they were set up when COSMIC last said so
    actual: Vec<Display>,
    /// How they are meant to be, which is what shows
    displays: Vec<Display>,
    names: Vec<String>,
    short_names: Vec<String>,
    /// The connector of the one whose settings show
    chosen: String,
    is_changing: bool,
    /// Whether they have to change once more after that
    has_more: bool,
    /// Counts the changes, so that an older list doesn't undo one
    changes: u64,
    /// How they were when somebody took the line for the scale
    scaling: Option<Vec<Display>>,
    problem: Option<&'static str>,
    open: Shown<Fold>,

    /// How everything was before the change in question
    before: Option<Vec<Display>>,
    asked: Instant,
    questions: u64,
    question: Motion,

    note: &'static str,
    noted: Instant,
    notes: u64,
    pill: Motion,
}

impl State {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            is_here: false,
            actual: Vec::new(),
            displays: Vec::new(),
            names: Vec::new(),
            short_names: Vec::new(),
            chosen: String::new(),
            is_changing: false,
            has_more: false,
            changes: 0,
            scaling: None,
            problem: None,
            open: Shown::new(240),
            before: None,
            asked: now,
            questions: 0,
            question: Motion::new(0.0, 180),
            note: "",
            noted: now,
            notes: 0,
            pill: Motion::new(0.0, 220),
        }
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        self.open.show(None, now);
        self.pill.go(0.0, now);
        self.is_here = page == Page::Displays;
        self.refresh()
    }

    /// Escape closes what is open. For a question that is the safe answer.
    pub fn reset(&mut self, now: Instant) -> Task<Message> {
        self.open.show(None, now);
        self.pill.go(0.0, now);
        self.revert(now)
    }

    /// Goes back before the window closes, since nothing would do it afterwards.
    pub fn leave(&mut self) -> Task<Message> {
        let Some(before) = self.before.take() else {
            return Task::none();
        };
        let back = displays::change(self.displays.clone(), before);
        Task::perform(back, |(result, now)| {
            Message::Changed(result.map_err(|why| why.to_string()), now)
        })
    }

    pub fn refresh(&self) -> Task<Message> {
        if !self.is_here || self.is_changing || self.scaling.is_some() {
            return Task::none();
        }
        let changes = self.changes;
        Task::perform(displays::list(), move |list| {
            Message::Listed(changes, list.map_err(|why| why.to_string()))
        })
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.is_here
            && (self.open.is_moving(now)
                || self.pill.is_moving(now)
                || self.pill.at(now) > 0.0
                || self.question.is_moving(now)
                || self.before.is_some())
    }

    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.current().is_some() && self.open.is_moving(now)
    }

    fn take(&mut self, displays: Vec<Display>) {
        if displays == self.displays && !self.names.is_empty() {
            return;
        }
        self.names = displays.iter().map(Display::name).collect();
        self.short_names = displays.iter().map(Display::short_name).collect();
        if displays.iter().all(|display| display.id != self.chosen) {
            let first = displays.iter().find(|display| display.is_on);
            self.chosen = first.map(|display| display.id.clone()).unwrap_or_default();
        }
        self.displays = displays;
    }

    fn shown(&self) -> Option<&Display> {
        self.displays
            .iter()
            .find(|display| display.id == self.chosen)
    }

    // Changing

    /// Changes the displays to this. One change follows the other.
    fn set(&mut self, displays: Vec<Display>) -> Task<Message> {
        self.changes += 1;
        self.take(displays);
        if self.is_changing {
            self.has_more = true;
            return Task::none();
        }
        self.is_changing = true;
        let change = displays::change(self.actual.clone(), self.displays.clone());
        Task::perform(change, |(result, now): (io::Result<()>, _)| {
            Message::Changed(result.map_err(|why| why.to_string()), now)
        })
    }

    /// Changes the display that shows. If its size changes, the others make room.
    fn edit(&mut self, change: impl FnOnce(&mut Display)) -> Vec<Display> {
        let mut displays = self.displays.clone();
        if let Some(display) = displays.iter_mut().find(|it| it.id == self.chosen) {
            let before = display.area();
            change(display);
            if display.is_placed() && display.area() != before {
                settle(&mut displays, &self.chosen, Some(before));
            }
        }
        displays
    }

    /// The same for something that may leave the screen dark
    fn try_out(&mut self, change: impl FnOnce(&mut Display), now: Instant) -> Task<Message> {
        self.open.show(None, now);
        let displays = self.edit(change);
        if displays == self.displays {
            return Task::none();
        }
        self.before = Some(self.displays.clone());
        self.asked = now;
        self.questions += 1;
        self.question.go(1.0, now);
        let question = self.questions;
        let answer = Task::perform(tokio::time::sleep(ANSWER), move |()| {
            Message::TimeUp(question)
        });
        Task::batch([self.set(displays), answer])
    }

    fn answer(&mut self, now: Instant) -> Option<Vec<Display>> {
        self.question.go(0.0, now);
        self.before.take()
    }

    fn revert(&mut self, now: Instant) -> Task<Message> {
        match self.answer(now) {
            Some(before) => self.set(before),
            None => Task::none(),
        }
    }

    fn tell(&mut self, note: &'static str, now: Instant) -> Task<Message> {
        self.note = note;
        self.noted = now;
        self.notes += 1;
        self.pill.go(1.0, now);
        let notes = self.notes;
        Task::perform(tokio::time::sleep(PILL), move |()| Message::Dismiss(notes))
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<crate::Message> {
        if matches!(message, Message::Which) {
            return self.show_numbers();
        }
        self.apply(message, now).map(crate::Message::from)
    }

    fn apply(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Listed(changes, list) => match list {
                _ if changes != self.changes || self.scaling.is_some() => {}
                Ok(list) => {
                    self.problem = list.is_empty().then_some("No displays found");
                    self.actual.clone_from(&list);
                    self.take(list);
                }
                Err(why) => {
                    eprintln!("The displays can't be listed: {why}");
                    self.problem = Some("COSMIC doesn’t say which displays there are");
                }
            },
            Message::Changed(result, actual) => {
                self.is_changing = false;
                self.actual = actual;
                if std::mem::take(&mut self.has_more) {
                    return self.set(self.displays.clone());
                }
                self.take(self.actual.clone());
                if let Err(why) = result {
                    eprintln!("The displays didn't change: {why}");
                    let back = self.revert(now);
                    return Task::batch([back, self.tell("That didn’t work", now)]);
                }
            }
            Message::Choose(id) => {
                self.chosen = id;
                self.open.show(None, now);
            }
            Message::Act(id, act) => return self.act(id, act, now),
            Message::Toggle(fold) => {
                let opens = self.open.current() != Some(&fold);
                self.open.show(opens.then_some(fold), now);
            }
            Message::Enable => {
                let change = |display: &mut Display| {
                    display.is_on = !display.is_on;
                    display.mirrors = None;
                };
                return self.try_out(change, now);
            }
            Message::Mirror(mirroring) => {
                let displays = mirroring.apply(&self.displays, &self.chosen);
                if displays != self.displays {
                    self.open.show(None, now);
                    return self.set(displays);
                }
            }
            Message::Size(size) => return self.try_out(|display| display.resize(size), now),
            Message::Rate(rate) => {
                let change = |display: &mut Display| {
                    if let Some(mode) = &mut display.mode {
                        mode.rate = rate;
                    }
                };
                return self.try_out(change, now);
            }
            Message::Adaptive(adaptive) => {
                return self.try_out(|display| display.adaptive = adaptive, now);
            }
            Message::Turn(turn) => return self.try_out(|display| display.turn = turn, now),
            Message::Scale(at) => {
                // The others make room as if it went there at once
                let from = self.scaling.get_or_insert_with(|| self.displays.clone());
                let from = from.clone();
                self.take(from);
                let scale = SCALES.0 + at * SCALE_STEP;
                let displays = self.edit(|display| display.scale = scale);
                self.take(displays);
            }
            Message::UseScale => {
                if self.scaling.take().is_some() {
                    return self.set(self.displays.clone());
                }
            }
            Message::Keep => {
                self.answer(now);
            }
            Message::Revert => return self.revert(now),
            Message::TimeUp(question) if question == self.questions && self.before.is_some() => {
                let back = self.revert(now);
                let tell = self.tell("Display settings were reverted", now);
                return Task::batch([back, tell]);
            }
            Message::Dismiss(notes) if notes == self.notes => self.pill.go(0.0, now),
            Message::TimeUp(_) | Message::Dismiss(_) | Message::Which => {}
        }
        Task::none()
    }

    fn act(&mut self, id: String, act: Act, now: Instant) -> Task<Message> {
        if id != self.chosen {
            self.open.show(None, now);
            self.chosen.clone_from(&id);
        }
        let mut displays = self.displays.clone();
        let others = displays
            .iter()
            .filter(|display| display.is_placed() && display.id != id);
        let others = others
            .map(Display::area)
            .reduce(|all, area| all.union(&area));
        let Some(display) = displays.iter_mut().find(|display| display.id == id) else {
            return Task::none();
        };
        match act {
            Act::Choose => return Task::none(),
            Act::Drop(x, y) => display.position = (x, y),
            Act::Shift(side) => {
                if let Some(others) = others {
                    display.position = beside(display.area(), others, side);
                }
            }
        }
        settle(&mut displays, &id, None);
        if displays == self.displays {
            return Task::none();
        }
        self.set(displays)
    }

    /// The displays in the picture, with their numbers. Those with the same picture are one.
    fn numbered(&self) -> impl Iterator<Item = (&Display, String, bool)> {
        let placed = self.displays.iter().filter(|display| display.is_placed());
        placed.map(|display| {
            let same = self.displays.iter().enumerate().filter(|(_, other)| {
                let mirrors = other.is_on && other.mirrors.as_ref() == Some(&display.id);
                other.id == display.id || mirrors
            });
            let mut is_chosen = false;
            let mut numbers = Vec::new();
            for (at, other) in same {
                is_chosen |= other.id == self.chosen;
                numbers.push((at + 1).to_string());
            }
            (display, numbers.join(" · "), is_chosen)
        })
    }

    fn show_numbers(&self) -> Task<crate::Message> {
        let numbers = self.numbered();
        let numbers = numbers.map(|(display, number, _)| format!("{}={number}", display.id));
        crate::run(NUMBERS, numbers.collect())
    }

    // What shows

    /// A tab for each display, if there are several
    pub fn tabs(&self, kit: Colors, has_room: bool) -> Option<Element<'_, crate::Message>> {
        let names = if has_room && self.displays.len() == 2 {
            &self.names
        } else {
            &self.short_names
        };
        let tabs = self.displays.iter().zip(names).map(|(display, name)| {
            let choose = Message::Choose(display.id.clone());
            (name.as_str(), display.id == self.chosen, choose.into())
        });
        (self.displays.len() > 1).then(|| kit.tabs(tabs))
    }

    pub fn picture(&self, kit: Colors, width: f32) -> Option<Element<'_, crate::Message>> {
        let tiles: Vec<_> = self
            .numbered()
            .map(|(display, number, is_chosen)| Tile {
                name: if number.contains('·') {
                    "Same picture".to_owned()
                } else {
                    display.short_name()
                },
                // The only one needs none
                number: if self.displays.len() > 1 {
                    number
                } else {
                    String::new()
                },
                is_chosen,
                display: display.clone(),
            })
            .collect();
        let first = tiles.first()?;
        let off = self.displays.iter().filter(|display| !display.is_on);
        let off: Vec<_> = off.map(Display::short_name).collect();
        let is_mirrored = self
            .displays
            .iter()
            .any(|display| display.mirrors.is_some());
        let caption = if !off.is_empty() {
            let verb = if off.len() == 1 { "is" } else { "are" };
            format!("{} {verb} off", off.join(" and "))
        } else if self.displays.len() == 2 && is_mirrored {
            "Both displays show the same picture".to_owned()
        } else if tiles.len() > 1 {
            "Drag displays to rearrange them".to_owned()
        } else {
            format!("Windows look this big at {}%", first.display.scale)
        };
        let on_act = |id: &str, act| Message::Act(id.to_owned(), act).into();
        Some(kit.displays(tiles, caption, width, on_act))
    }

    pub fn view(&self, kit: Colors, system: &System, now: Instant) -> Element<'_, crate::Message> {
        let Some(display) = self.shown() else {
            let problem = self.problem.map(|problem| kit.centered(None, problem));
            return problem.unwrap_or_else(|| kit.groups([]));
        };
        let count = self.displays.iter().filter(|display| display.is_on).count();
        let has_several = self.displays.len() > 1;
        let mut groups = Vec::new();
        if has_several && (count > 1 || !display.is_on) {
            let mut rows = vec![kit.toggle(ENABLE, None, display.is_on, Message::Enable.into())];
            if display.is_on {
                let (value, choices) = self.mirrorings(display);
                rows.extend(self.choices(kit, (MIRRORING, Fold::Mirroring), value, choices, now));
            }
            groups.push(Group { title: None, rows });
        }

        let rows = if !display.is_on {
            vec![kit.remark("This display is off.")]
        } else if let Some(other) = &display.mirrors {
            vec![kit.remark(format!("This display shows what {other} shows."))]
        } else {
            self.view_options(kit, display, system, now)
        };
        let title = (!has_several).then(|| "Display options".into());
        groups.push(Group { title, rows });

        if self.numbered().count() > 1 {
            let which = kit.reset_row(WHICH, Message::Which.into());
            let rows = vec![which];
            groups.push(Group { title: None, rows });
        }
        kit.groups(groups)
    }

    fn mirrorings(&self, display: &Display) -> (String, Choices) {
        let used = Mirroring::of(&self.displays, &display.id);
        let others = || self.displays.iter().filter(|it| it.id != display.id);
        let mut all = vec![Mirroring::No];
        all.extend(others().map(|other| Mirroring::Project(other.id.clone())));
        // Only one that has a picture can give it
        let with_picture = others().filter(|other| other.is_on);
        all.extend(with_picture.map(|other| Mirroring::Mirror(other.id.clone())));
        let choices = all.into_iter().map(|choice| {
            let on = choice == used;
            (choice.label(), on, Message::Mirror(choice))
        });
        (used.label(), choices.collect())
    }

    fn view_options(
        &self,
        kit: Colors,
        display: &Display,
        system: &System,
        now: Instant,
    ) -> Vec<Element<'_, crate::Message>> {
        let Some(mode) = display.mode else {
            return vec![kit.remark("This display doesn’t say what it can show.")];
        };
        let size_label = |(width, height): (u32, u32)| format!("{width}×{height}");
        let sizes = display
            .sizes()
            .into_iter()
            .map(|size| (size_label(size), size == mode.size, Message::Size(size)));
        let rates = display.rates(mode.size);
        let picks = rates.iter().map(|rate| {
            let label = rate_label(*rate, &rates);
            (label, *rate == mode.rate, Message::Rate(*rate))
        });

        let size = (RESOLUTION, Fold::Size);
        let mut rows = self.choices(kit, size, size_label(mode.size), sizes.collect(), now);
        let rate = rate_label(mode.rate, &rates);
        rows.extend(self.choices(kit, (RATE, Fold::Rate), rate, picks.collect(), now));

        let adaptive: &[(Adaptive, &str)] = match display.adapts {
            Adapts::Never => &[],
            Adapts::Always => &[(Adaptive::Always, "Enabled"), (Adaptive::Off, "Disabled")],
            Adapts::Freely => &[
                (Adaptive::Always, "Always"),
                (Adaptive::Automatic, "Automatic"),
                (Adaptive::Off, "Disabled"),
            ],
        };
        if !adaptive.is_empty() {
            // It can't be automatic where that isn't one of the choices
            let is_known = adaptive
                .iter()
                .any(|(choice, _)| *choice == display.adaptive);
            let used = if is_known {
                display.adaptive
            } else {
                Adaptive::Always
            };
            let label = adaptive.iter().find(|(choice, _)| *choice == used);
            let label = label.map_or("", |(_, label)| label).to_owned();
            let choices = adaptive.iter().map(|(choice, label)| {
                let set = Message::Adaptive(*choice);
                ((*label).to_owned(), *choice == used, set)
            });
            let name = (ADAPTIVE, Fold::Adaptive);
            rows.extend(self.choices(kit, name, label, choices.collect(), now));
        }

        let step = |scale: u32| (scale.clamp(SCALES.0, SCALES.1) - SCALES.0) / SCALE_STEP;
        rows.push(kit.amount_until(
            (SCALE, 132.0),
            (format!("{}%", display.scale), ""),
            [step(display.scale), step(SCALES.1)],
            Some(step(display.usual_scale())),
            |at| Message::Scale(at).into(),
            Some(Message::UseScale.into()),
        ));

        let turns = Turn::ALL.map(|(turn, label)| {
            let on = turn == display.turn;
            (label.to_owned(), on, Message::Turn(turn))
        });
        let turn = display.turn.label().to_owned();
        let name = (ORIENTATION, Fold::Turn);
        rows.extend(self.choices(kit, name, turn, turns.into(), now));

        // COSMIC has one brightness, that of the built-in display if there is one
        let has_built_in = self.displays.iter().any(Display::is_built_in);
        if let Some(brightness) = system.brightness
            && (display.is_built_in() || !has_built_in)
        {
            let value = format!("{brightness}%");
            let set = |to| crate::Message::Change(system::Change::Brightness(to));
            rows.push(kit.amount(BRIGHTNESS, value, [brightness, 100], None, set));
        }
        rows
    }

    /// A row with the choice in use, and all of them under it
    fn choices(
        &self,
        kit: Colors,
        (name, fold): (&'static str, Fold),
        value: String,
        choices: Choices,
        now: Instant,
    ) -> Vec<Element<'_, crate::Message>> {
        let open = self.open.at(&fold, now);
        let opens = self.open.current() == Some(&fold);
        let mut rows = vec![kit.unfold(name, value, open, Message::Toggle(fold).into())];
        if opens || open > 0.0 {
            let choices = choices.into_iter();
            let choices =
                choices.map(|(name, on, message)| kit.pick_under(name, on, message.into()));
            let picks = kit.picks_in_line(choices.collect());
            rows.push(kit.slide(picks, open, opens));
        }
        rows
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let shown = self.pill.at(now);
        let passed = now.saturating_duration_since(self.noted).as_secs_f32();
        let offer = Offer {
            words: self.note.to_owned(),
            dot: None,
            action: None,
            close: Some(Message::Dismiss(self.notes).into()),
            left: Some((1.0 - passed / PILL.as_secs_f32()).max(0.0)),
        };
        (shown > 0.0).then(|| kit.offer(offer, shown))
    }

    /// The question whether a change stays, over the whole window
    pub fn question(
        &self,
        kit: Colors,
        maximized: bool,
        now: Instant,
    ) -> Option<Element<'_, crate::Message>> {
        let shown = self.question.at(now);
        if shown <= 0.0 && self.before.is_none() {
            return None;
        }
        let passed = now.saturating_duration_since(self.asked);
        let left = ANSWER.saturating_sub(passed).as_secs_f32();
        let seconds = left.ceil() as u32;
        let unit = if seconds == 1 { "second" } else { "seconds" };
        let words = format!("Settings changes will automatically revert in {seconds} {unit}.");
        Some(kit.timed_question(
            ("Keep these display settings?", words),
            left / ANSWER.as_secs_f32(),
            [
                ("Revert settings", Message::Revert.into()),
                ("Keep changes", Message::Keep.into()),
            ],
            maximized,
            shown,
        ))
    }
}

/// The place on this side of all others, in the middle of it or at its bottom
fn beside(area: Rectangle, others: Rectangle, side: Side) -> (i32, i32) {
    let middle = others.x + (others.width - area.width) / 2.0;
    let bottom = others.y + others.height - area.height;
    let (x, y) = match side {
        Side::Left => (others.x - area.width, bottom),
        Side::Right => (others.x + others.width, bottom),
        Side::Above => (middle, others.y - area.height),
        Side::Below => (middle, others.y + others.height),
    };
    (x.round() as i32, y.round() as i32)
}

impl Mirroring {
    /// What this display does now
    fn of(displays: &[Display], id: &str) -> Self {
        let own = displays.iter().find(|display| display.id == id);
        if let Some(other) = own.and_then(|display| display.mirrors.clone()) {
            return Self::Mirror(other);
        }
        let mut others = displays.iter();
        let other = others.find(|other| other.is_on && other.mirrors.as_deref() == Some(id));
        other.map_or(Self::No, |other| Self::Project(other.id.clone()))
    }

    fn label(&self) -> String {
        match self {
            Self::No => "Don’t mirror".to_owned(),
            Self::Project(other) => format!("Project to {other}"),
            Self::Mirror(other) => format!("Mirror {other}"),
        }
    }

    /// The displays with this for one of them
    fn apply(&self, displays: &[Display], id: &str) -> Vec<Display> {
        let mut displays = displays.to_vec();
        for display in &mut displays {
            let is_this = display.id == id;
            if is_this || display.mirrors.as_deref() == Some(id) {
                display.mirrors = None;
            }
            match self {
                Self::Mirror(other) if is_this => display.mirrors = Some(other.clone()),
                // It needs a picture of its own to give
                Self::Mirror(other) if display.id == *other => display.mirrors = None,
                Self::Project(other) if display.id == *other => {
                    display.is_on = true;
                    display.mirrors = Some(id.to_owned());
                }
                _ => {}
            }
        }
        displays
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrors_one_way_at_a_time() {
        let display = |id: &str| Display {
            id: id.to_owned(),
            is_on: true,
            ..Display::default()
        };
        let all = [display("eDP-1"), display("DP-2")];
        assert_eq!(Mirroring::of(&all, "DP-2"), Mirroring::No);
        let mirror = Mirroring::Mirror("eDP-1".to_owned());
        let all = mirror.apply(&all, "DP-2");
        assert_eq!(Mirroring::of(&all, "DP-2"), mirror);
        let project = Mirroring::Project("DP-2".to_owned());
        assert_eq!(Mirroring::of(&all, "eDP-1"), project);
        // The other way round
        let project = Mirroring::Project("eDP-1".to_owned());
        let all = project.apply(&all, "DP-2");
        assert_eq!(Mirroring::of(&all, "DP-2"), project);
        assert_eq!(all[1].mirrors, None);
        let all = Mirroring::No.apply(&all, "eDP-1");
        assert!(all.iter().all(|display| display.mirrors.is_none()));
    }
}
