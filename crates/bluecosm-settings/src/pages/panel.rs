//! The Panel tab: how the panel looks, and which applets are where in it. All of it is in one file,
//! which the panel follows.

use std::time::{Duration, Instant, SystemTime};

use bluecosm_core::desktop::panel::{
    Appearance, Applet, Edge, MOST_DELAY, MOST_GAP, Menus, Panel, PanelSize, Place, Shape,
};
use bluecosm_core::hardware::wallpapers::{self, Display};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::widgets::gallery::{Choice, Offer};
use bluecosm_ui::widgets::lanes::{Act, Chip, Lane, Sign};
use bluecosm_ui::widgets::page::Group;
use bluecosm_ui::widgets::reveal::reveal;
use iced::{Element, Task, widget::column};

use crate::{Found, Page, dock::label, time};

const MAXIMIZED: &str = "One line while a window is maximized";
const ADD: &str = "Add applet";
const POSITION: &str = "Position on screen";
const DISPLAY: &str = "Show on display";
const HIDE: &str = "Automatically hide";
const MENUS: &str = "Menus";
const OPENS: &str = "Open menus";
const DELAY: &str = "Hover delay";
const APPEARANCE: &str = "Appearance";
const SIZE: &str = "Size";
const OPACITY: &str = "Background opacity";
const GAP: &str = "Gap to the screen edge";
const VOLUME: &str = "Show volume and other news in the clock";
const KEYS: &str = "Show keys while Super is held";
const ALL: &str = "All displays";
/// How long the pill at the bottom stays
const PILL: Duration = Duration::from_secs(6);

const HERE: Page = Page::Panel(Tab::Panel);
pub const SETTINGS: &[Found] = &[
    Found(HERE, MAXIMIZED),
    Found(HERE, "Applets"),
    Found(HERE, ADD),
    Found(HERE, POSITION),
    Found(HERE, DISPLAY),
    Found(HERE, HIDE),
    Found(HERE, OPENS),
    Found(HERE, DELAY),
    Found(HERE, MENUS),
    Found(HERE, APPEARANCE),
    Found(HERE, SIZE),
    Found(HERE, OPACITY),
    Found(HERE, GAP),
    Found(HERE, VOLUME),
    Found(HERE, KEYS),
];

const SHAPES: [(Shape, &str); 3] = [
    (Shape::Islands, "Islands"),
    (Shape::Notches, "Notches"),
    (Shape::OneLine, "One line"),
];
const EDGES: [(Edge, &str); 2] = [(Edge::Top, "Top"), (Edge::Bottom, "Bottom")];
const JOINTS: [(Menus, &str); 2] = [(Menus::Whole, "One box"), (Menus::Pieces, "Two pieces")];
const OPENINGS: [(bool, &str); 2] = [(true, "On hover"), (false, "On click")];
/// Between two choices for the delay, in milliseconds
const DELAY_STEP: u32 = 50;
const LOOKS: [(Appearance, &str); 3] = [
    (Appearance::MatchDesktop, "Match desktop"),
    (Appearance::Light, "Light"),
    (Appearance::Dark, "Dark"),
];

/// The three parts of the page
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tab {
    Panel,
    Hub,
    Dock,
}

/// The tabs next to the title
pub fn tabs<'a>(kit: Colors, used: Tab) -> Element<'a, crate::Message> {
    let tabs = [
        (Tab::Panel, "Panel"),
        (Tab::Hub, "Hub"),
        (Tab::Dock, "Dock"),
    ];
    kit.tabs(tabs.map(|(tab, name)| {
        let go = crate::Message::Go(Page::Panel(tab));
        (name, tab == used, go)
    }))
}

#[derive(Debug, Clone)]
pub enum Message {
    Displays(Vec<Display>),
    Toggle(Fold),
    Act(Applet, Act),
    Put(Applet, Place),
    Text(Applet),
    Search(String),
    Add(Applet),
    Set(Change),
    Reset,
    Undo,
    Dismiss(u64),
}

/// A setting that has a new value
#[derive(Debug, Clone)]
pub enum Change {
    Shape(Shape),
    Maximized,
    WindowLines,
    Edge(Edge),
    Display(Option<String>),
    Hides,
    Opens(bool),
    Delay(u32),
    Menus(Menus),
    Appearance(Appearance),
    Size(u32),
    Opacity(u32),
    Gap(u32),
    Volume,
    Keys,
}

/// What can be open on the page
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fold {
    Applet(Applet),
    Add,
    Edge,
    Display,
    Opens,
    Menus,
    Appearance,
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Panel(message)
    }
}

pub struct State {
    is_here: bool,
    panel: Panel,
    /// When the file was as it is here
    changed: Option<SystemTime>,
    displays: Vec<Display>,
    open: Shown<Fold>,
    query: String,

    note: String,
    /// The panel before the last change that can be undone
    before: Option<Panel>,
    since: Instant,
    notes: u64,
    pill: Motion,
}

impl State {
    pub fn new() -> Self {
        Self {
            is_here: false,
            panel: Panel::default(),
            changed: None,
            displays: Vec::new(),
            open: Shown::new(240),
            query: String::new(),
            note: String::new(),
            before: None,
            since: Instant::now(),
            notes: 0,
            pill: Motion::new(0.0, 220),
        }
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        self.reset(now);
        self.is_here = page == Page::Panel(Tab::Panel);
        if !self.is_here {
            return Task::none();
        }
        self.read();
        Task::perform(wallpapers::displays(), Message::Displays)
    }

    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
        self.query.clear();
        self.pill.go(0.0, now);
    }

    fn read(&mut self) {
        self.changed = Panel::changed();
        self.panel = Panel::read();
    }

    /// Follows the file, since the panel can be arranged in place too.
    pub fn refresh(&mut self) {
        if self.is_here && Panel::changed() != self.changed {
            self.read();
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.is_here
            && (self.open.is_moving(now) || self.pill.is_moving(now) || self.pill.at(now) > 0.0)
    }

    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.current().is_some() && self.open.is_moving(now)
    }

    fn change(&mut self, change: impl FnOnce(&mut Panel)) {
        // What the panel itself changed meanwhile stays
        self.refresh();
        change(&mut self.panel);
        if let Err(why) = self.panel.write() {
            eprintln!("The panel wasn't saved: {why}");
        }
        // What is on screen is what got saved
        self.read();
    }

    /// Says what happened, with a way back
    fn tell(&mut self, note: String, before: Panel, now: Instant) -> Task<Message> {
        self.note = note;
        self.before = Some(before);
        self.since = now;
        self.notes += 1;
        self.pill.go(1.0, now);
        let notes = self.notes;
        Task::perform(tokio::time::sleep(PILL), move |()| Message::Dismiss(notes))
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Displays(displays) => self.displays = displays,
            Message::Toggle(fold) => {
                let opens = self.open.current() != Some(&fold);
                self.open.show(opens.then_some(fold), now);
                self.query.clear();
            }
            Message::Act(applet, Act::Press) => {
                return self.update(Message::Toggle(Fold::Applet(applet)), now);
            }
            Message::Act(applet, Act::Drop(place, index)) => {
                self.change(|panel| panel.put(applet, place, index));
            }
            Message::Act(applet, Act::Shift(on)) => {
                if let Some((place, index)) = shifted(&self.panel, applet, on) {
                    self.change(|panel| panel.put(applet, place, index));
                }
            }
            Message::Act(applet, Act::Remove) => {
                let before = self.panel.clone();
                self.open.show(None, now);
                self.change(|panel| panel.remove(applet));
                return self.tell(format!("{} removed", applet.label()), before, now);
            }
            Message::Put(applet, place) => {
                if self.panel.place_of(applet) != Some(place) {
                    self.change(|panel| panel.put(applet, place, usize::MAX));
                    return reveal();
                }
            }
            Message::Text(applet) => self.change(|panel| panel.toggle_text(applet)),
            Message::Search(words) => self.query = words,
            Message::Add(applet) => self.change(|panel| panel.add(applet)),
            Message::Set(change) => self.change(|panel| change.apply(panel)),
            Message::Reset => {
                let before = self.panel.clone();
                self.open.show(None, now);
                self.change(|panel| *panel = usual(panel));
                let note = "Back to how Bluecosm sets it up".to_owned();
                return self.tell(note, before, now);
            }
            Message::Undo => {
                self.pill.go(0.0, now);
                if let Some(before) = self.before.take() {
                    self.change(|panel| *panel = before);
                }
            }
            Message::Dismiss(notes) if notes == self.notes => self.pill.go(0.0, now),
            Message::Dismiss(_) => {}
        }
        Task::none()
    }

    // What shows

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let panel = &self.panel;
        let set = |change| Message::Set(change).into();
        let shapes = SHAPES.map(|(shape, name)| Choice {
            picture: kit.panel_picture(shape, panel.edge),
            name,
            on: panel.shape == shape,
            press: set(Change::Shape(shape)),
            point: None,
        });
        let maximized = kit.toggle(
            MAXIMIZED,
            None,
            panel.one_line_when_maximized,
            set(Change::Maximized),
        );

        let lanes = Place::ALL.map(|place| self.lane(kit, place, now));
        let chosen = match self.open.current() {
            Some(Fold::Applet(applet)) => Some(*applet),
            _ => None,
        };
        let on_act = |applet, act| Message::Act(applet, act).into();
        let mut applets = vec![
            kit.lanes(lanes.into(), chosen, on_act),
            kit.add_row(ADD, Message::Toggle(Fold::Add).into()),
        ];
        applets.extend(self.fold(kit, Fold::Add, now, || self.view_new(kit)));

        let mut place = self.choices(kit, POSITION, Fold::Edge, now, EDGES, panel.edge, |edge| {
            Change::Edge(edge)
        });
        place.extend(self.view_displays(kit, now));
        place.push(kit.toggle(
            HIDE,
            Some("Move the pointer to the edge of the screen to bring it back"),
            panel.hides,
            set(Change::Hides),
        ));

        // The longest value, so that all lines end at the same place
        let room = PanelSize::ExtraLarge.label();
        let line = |name, value: String, places, change: fn(u32) -> Change| {
            kit.amount_for((name, 160.0), (value, room), places, None, move |at| {
                Message::Set(change(at)).into()
            })
        };
        place.extend(self.choices(
            kit,
            OPENS,
            Fold::Opens,
            now,
            OPENINGS,
            panel.opens_on_hover,
            Change::Opens,
        ));
        if panel.opens_on_hover {
            let delay = format!("{} ms", panel.hover_delay);
            let places = [panel.hover_delay / DELAY_STEP, MOST_DELAY / DELAY_STEP];
            place.push(line(DELAY, delay, places, Change::Delay));
        }

        let used = panel.appearance;
        let mut style = self.choices(
            kit,
            APPEARANCE,
            Fold::Appearance,
            now,
            LOOKS,
            used,
            Change::Appearance,
        );
        let joints = Change::Menus;
        style.extend(self.choices(kit, MENUS, Fold::Menus, now, JOINTS, panel.menus, joints));
        let size = PanelSize::ALL.iter().position(|size| *size == panel.size);
        let size = size.unwrap_or_default() as u32;
        let last = PanelSize::ALL.len() as u32 - 1;
        style.push(line(
            SIZE,
            panel.size.label().to_owned(),
            [size, last],
            Change::Size,
        ));
        let opacity = format!("{}%", panel.opacity);
        style.push(line(
            OPACITY,
            opacity,
            [panel.opacity, 100],
            Change::Opacity,
        ));
        // The others are at the edge
        if panel.shape == Shape::Islands {
            let gap = format!("{} px", panel.gap);
            style.push(line(GAP, gap, [panel.gap, MOST_GAP], Change::Gap));
        }

        let work = vec![
            kit.toggle(
                VOLUME,
                Some("Also brightness, the battery and what else changes, for a moment"),
                panel.shows_volume,
                set(Change::Volume),
            ),
            kit.toggle(
                KEYS,
                Some("Each applet shows the F key that opens it"),
                panel.shows_keys,
                set(Change::Keys),
            ),
        ];
        let mut end = Vec::new();
        if *panel != usual(panel) {
            end.push(kit.reset_row("Reset to default", Message::Reset.into()));
        }

        let group = |title: Option<&'static str>, rows| Group {
            title: title.map(Into::into),
            rows,
        };
        kit.groups([
            group(None, vec![kit.pictures(shapes, 9.0), maximized]),
            group(Some("Applets"), applets),
            group(Some("Behavior and position"), place),
            group(Some("Style"), style),
            group(Some("While you work"), work),
            group(None, end),
        ])
    }

    /// What is open on the page, as far as it is
    fn fold<'a>(
        &self,
        kit: Colors,
        fold: Fold,
        now: Instant,
        content: impl FnOnce() -> Element<'a, crate::Message>,
    ) -> Option<Element<'a, crate::Message>> {
        let open = self.open.at(&fold, now);
        let opens = self.open.current() == Some(&fold);
        (opens || open > 0.0).then(|| kit.slide(content(), open, opens))
    }

    /// A row with the choice in use, and all of them under it
    #[expect(clippy::too_many_arguments, reason = "each is about something else")]
    fn choices<T: Copy + PartialEq, const N: usize>(
        &self,
        kit: Colors,
        name: &'static str,
        fold: Fold,
        now: Instant,
        choices: [(T, &'static str); N],
        used: T,
        change: impl Fn(T) -> Change,
    ) -> Vec<Element<'_, crate::Message>> {
        let value = choices.iter().find(|(choice, _)| *choice == used);
        let value = value.map_or("", |(_, name)| name);
        let open = self.open.at(&fold, now);
        let row = kit.unfold(name, value, open, Message::Toggle(fold).into());
        let picks = self.fold(kit, fold, now, || {
            let picks = choices.map(|(choice, name)| {
                let set = Message::Set(change(choice));
                (name, choice == used, set.into())
            });
            kit.picks(None, picks)
        });
        [row].into_iter().chain(picks).collect()
    }

    fn view_displays(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let used = self.panel.display.as_deref();
        let mut all = vec![(None, ALL.to_owned())];
        let displays = self.displays.iter();
        all.extend(displays.map(|display| (Some(display.id.clone()), label(display))));
        // One that isn't plugged in now keeps its place
        if let Some(gone) = used.filter(|id| self.displays.iter().all(|it| it.id != *id)) {
            all.push((Some(gone.to_owned()), format!("{gone}, not connected")));
        }
        let value = all.iter().find(|(id, _)| id.as_deref() == used);
        let value = value.map(|(_, name)| name.clone()).unwrap_or_default();
        let open = self.open.at(&Fold::Display, now);
        let toggle = Message::Toggle(Fold::Display).into();
        let row = kit.unfold(DISPLAY, value, open, toggle);
        let picks = self.fold(kit, Fold::Display, now, || {
            let rows = all.into_iter().map(|(id, name)| {
                let on = id.as_deref() == used;
                let set = Message::Set(Change::Display(id));
                kit.pick_under(name, on, set.into())
            });
            kit.picks_in_line(rows.collect())
        });
        [row].into_iter().chain(picks).collect()
    }

    fn lane(&self, kit: Colors, place: Place, now: Instant) -> Lane<'_, crate::Message> {
        let applets = self.panel.at(place).to_vec();
        let mut shown = applets.iter().filter_map(|applet| {
            let content = || self.view_applet(kit, *applet, place);
            self.fold(kit, Fold::Applet(*applet), now, content)
        });
        let first = shown.next();
        let more = match (first, shown.next()) {
            // One closes while another one opens
            (Some(one), Some(other)) => Some(column![one, other].into()),
            (one, _) => one,
        };
        let chips = applets.into_iter().map(|applet| Chip {
            it: applet,
            name: applet.label().to_owned(),
            sign: Sign::Icon(applet.icon()),
            is_fixed: applet.is_fixed(),
        });
        Lane {
            place,
            name: place.label(),
            chips: chips.collect(),
            empty: "Empty",
            // Workspaces stay first
            takes_after: (place != Place::Middle).then_some(usize::from(place == Place::FarLeft)),
            more,
        }
    }

    fn view_applet(
        &self,
        kit: Colors,
        applet: Applet,
        place: Place,
    ) -> Element<'static, crate::Message> {
        let mut rows = Vec::new();
        if !applet.is_fixed() {
            let places = Place::ALL.into_iter().filter(|it| *it != Place::Middle);
            let places = places.map(|it| {
                let name = match it {
                    Place::WithMenu => "With a menu",
                    it => it.label(),
                };
                (name, it == place, Message::Put(applet, it).into())
            });
            rows.push(kit.places(places));
        }
        if applet == Applet::Workspaces {
            rows.push(kit.toggle(
                "Show windows as lines",
                None,
                self.panel.window_lines,
                Message::Set(Change::WindowLines).into(),
            ));
        }
        if applet.has_text() {
            let on = self.panel.shows_text(applet);
            rows.push(kit.toggle("Show text", None, on, Message::Text(applet).into()));
        }
        let more = match applet {
            Applet::QuickMenu => Some((
                "Add or remove settings in the quick menu",
                crate::Message::QuickMenu,
            )),
            Applet::Centre => Some((
                "Tabs of the hub and more",
                crate::Message::Go(Page::Panel(Tab::Hub)),
            )),
            Applet::DateTime => Some((
                "Date and time settings",
                crate::Message::Go(Page::Time(time::Tab::Date)),
            )),
            _ => None,
        };
        let remove =
            (!applet.is_fixed()).then(|| ("Remove", Message::Act(applet, Act::Remove).into()));
        if more.is_some() || remove.is_some() {
            rows.push(kit.applet_end(more, remove));
        }
        column(rows).into()
    }

    fn view_new(&self, kit: Colors) -> Element<'_, crate::Message> {
        let query = self.query.trim().to_lowercase();
        let found = self.panel.spare().filter(|applet| {
            // It comes by itself
            !applet.is_fixed() && applet.label().to_lowercase().contains(&query)
        });
        let field = kit
            .field("Search applets", &self.query)
            .on_change(|words| Message::Search(words).into());
        let found = found.map(|applet| {
            let sign = Sign::Icon(applet.icon());
            let name = applet.label().to_owned();
            (sign, name, Message::Add(applet).into())
        });
        kit.new_applets(field, ("Add", "No applets found"), found)
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let shown = self.pill.at(now);
        let passed = now.saturating_duration_since(self.since).as_secs_f32();
        let offer = Offer {
            words: self.note.clone(),
            dot: None,
            action: Some(("Undo", Message::Undo.into())),
            close: None,
            left: Some((1.0 - passed / PILL.as_secs_f32()).max(0.0)),
        };
        (shown > 0.0).then(|| kit.offer(offer, shown))
    }
}

impl Change {
    fn apply(self, panel: &mut Panel) {
        match self {
            Self::Shape(shape) => panel.shape = shape,
            Self::Maximized => panel.one_line_when_maximized = !panel.one_line_when_maximized,
            Self::WindowLines => panel.window_lines = !panel.window_lines,
            Self::Edge(edge) => panel.edge = edge,
            Self::Display(display) => panel.display = display,
            Self::Hides => panel.hides = !panel.hides,
            Self::Opens(on_hover) => panel.opens_on_hover = on_hover,
            Self::Delay(at) => panel.hover_delay = at * DELAY_STEP,
            Self::Menus(menus) => panel.menus = menus,
            Self::Appearance(appearance) => panel.appearance = appearance,
            Self::Size(at) => {
                let size = PanelSize::ALL.get(at as usize);
                panel.size = size.copied().unwrap_or(panel.size);
            }
            Self::Opacity(opacity) => panel.opacity = opacity,
            Self::Gap(gap) => panel.gap = gap,
            Self::Volume => panel.shows_volume = !panel.shows_volume,
            Self::Keys => panel.shows_keys = !panel.shows_keys,
        }
    }
}

/// The panel as Bluecosm sets it up. The hub has a tab of its own.
fn usual(panel: &Panel) -> Panel {
    Panel {
        hub: panel.hub.clone(),
        ..Panel::default()
    }
}

/// Where an applet goes with one step on or back, through all places as if they were one line
fn shifted(panel: &Panel, applet: Applet, on: bool) -> Option<(Place, usize)> {
    let mut all = Vec::new();
    for place in Place::ALL {
        if place != Place::Middle {
            // Workspaces stay first
            let first = usize::from(place == Place::FarLeft);
            let spots = first..=panel.at(place).len();
            all.extend(spots.map(|index| (place, index)));
        }
    }
    let place = panel.place_of(applet)?;
    let index = panel.at(place).iter().position(|it| *it == applet)?;
    let at = all.iter().position(|spot| *spot == (place, index))?;
    // The spot right after it is where it is already
    let to = if on { at + 2 } else { at.checked_sub(1)? };
    all.get(to).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_through_all_places() {
        let mut panel = Panel::default();
        let mut step = |applet, on| {
            if let Some((place, index)) = shifted(&panel, applet, on) {
                panel.put(applet, place, index);
            }
            let place = panel.place_of(applet).unwrap();
            let index = panel.at(place).iter().position(|it| *it == applet);
            (place, index.unwrap())
        };
        // It can't get in front of the workspaces
        assert_eq!(step(Applet::Tiling, false), (Place::FarLeft, 1));
        assert_eq!(step(Applet::Tiling, true), (Place::LeftOfCentre, 0));
        assert_eq!(step(Applet::Tiling, true), (Place::RightOfCentre, 0));
        assert_eq!(step(Applet::Tiling, true), (Place::FarRight, 0));
        assert_eq!(step(Applet::Tiling, true), (Place::FarRight, 1));
        assert_eq!(step(Applet::Tiling, false), (Place::FarRight, 0));
        assert_eq!(step(Applet::Tiling, false), (Place::RightOfCentre, 0));
        // The last one stays the last
        let last = (Place::WithMenu, 3);
        assert_eq!(step(Applet::Accessibility, true), last);
    }
}
