//! Pictures of a mouse, a touchpad and a drawing tablet that act out their settings.

use std::f32::consts::PI;

use iced::{
    Alignment, Color, Element, Length, Theme,
    border::{self, Radius},
    widget::{button, column, container, row, space, stack, svg, text},
};

use crate::kit::Colors;
use crate::motion::mix;
use crate::widgets::drawing::Drawing;
use crate::widgets::page::{EDGE, SMALL, START};
use crate::widgets::switch::between;
use bluecosm_core::desktop::pointing::{SCROLL_SPEED, Setup};

const HEIGHT: f32 = 108.0;
/// The room that the picture gets above its words
const SCENE: f32 = 116.0;
/// Room for the enlarged mouse illustration
const MOUSE_SCENE: f32 = 158.0;
const PAD: f32 = 190.0;
const MOUSE_PAD: f32 = 214.0;
const SIDE: f32 = 150.0;

/// What the pointer is on, which the picture then shows
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    Nothing,
    Primary,
    Speed,
    Acceleration,
    Scrolling,
    TwoFingers,
    Edge,
    FingerClicks,
    AreaClicks,
    Tap,
    Drag,
    DragLock,
    Typing,
    Gesture,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Mouse {
        is_plugged: bool,
    },
    /// With the reason that it is off, if it is
    Touchpad {
        off: Option<String>,
    },
}

/// A mouse or a touchpad, and what it shows
pub struct Hands<'a> {
    pub kind: Kind,
    pub about: About,
    pub setup: &'a Setup,
    /// Whether workspaces are above each other
    pub is_vertical: bool,
    /// For how many seconds it has shown this
    pub clock: f32,
    /// How far this has faded in
    pub shown: f32,
    /// How far the primary button is on its way to the right
    pub right: f32,
    /// 1 when the device is in use, and 0 when it rests
    pub awake: f32,
}

/// What is next to the device
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Beside {
    Nothing,
    Chart,
    Page,
    Workspaces,
}

/// A place on the touchpad
struct Zone {
    area: [f32; 4],
    words: String,
    fill: Option<Color>,
}

/// Fingers that do the same, by where each is and how it moves
struct Fingers {
    places: Vec<[f32; 2]>,
    /// The way from there, the size and how visible they are
    at: Step,
}

#[derive(Clone, Copy)]
struct Step {
    x: f32,
    y: f32,
    size: f32,
    seen: f32,
}

const STILL: Step = Step {
    x: 0.0,
    y: 0.0,
    size: 1.0,
    seen: 1.0,
};

/// The value at this time, between the moments that it is known for
fn track(time: f32, moments: &[(f32, f32)]) -> f32 {
    let after = moments.iter().position(|(at, _)| *at > time);
    let Some(after) = after else {
        return moments.last().map_or(0.0, |(_, value)| *value);
    };
    let Some(before) = after.checked_sub(1) else {
        return moments[after].1;
    };
    let ((start, from), (end, to)) = (moments[before], moments[after]);
    let share = (time - start) / (end - start);
    mix(from, to, share * share * (3.0 - 2.0 * share))
}

/// One finger or several, moving by this much and lifted in between
fn swipe(time: f32, way: f32) -> (f32, f32) {
    let place = track(time, &[(0.0, -way), (0.75, way)]);
    let seen = track(time, &[(0.0, 0.0), (0.15, 1.0), (0.75, 1.0), (1.0, 0.0)]);
    (place, seen)
}

fn drag(time: f32) -> Step {
    Step {
        x: track(time, &[(0.15, -45.0), (0.8, 45.0)]),
        size: track(time, &[(0.0, 1.0), (0.15, 1.25)]),
        ..STILL
    }
}

/// A drag that goes on although the finger is lifted in the middle
fn drag_twice(time: f32) -> Step {
    Step {
        x: track(time, &[(0.0, -45.0), (0.3, 0.0), (0.6, 0.0), (1.0, 45.0)]),
        size: track(time, &[(0.0, 1.0), (0.3, 1.25)]),
        seen: track(time, &[(0.3, 1.0), (0.45, 0.0), (0.6, 0.0), (0.65, 1.0)]),
        ..STILL
    }
}

impl About {
    fn is_scrolling(self) -> bool {
        matches!(self, Self::Scrolling | Self::TwoFingers | Self::Edge)
    }
}

impl Hands<'_> {
    fn is_mouse(&self) -> bool {
        matches!(self.kind, Kind::Mouse { .. })
    }

    fn is_natural(&self) -> bool {
        self.setup.is_natural(!self.is_mouse())
    }

    fn off(&self) -> Option<&str> {
        match &self.kind {
            Kind::Touchpad { off } => off.as_deref(),
            Kind::Mouse { .. } => None,
        }
    }

    /// Whether it scrolls with one finger, for what the pointer is on
    fn is_at_edge(&self) -> bool {
        match self.about {
            About::Edge => true,
            About::TwoFingers => false,
            _ => self.setup.scrolls_at_edge(),
        }
    }

    pub fn beside(&self) -> Beside {
        match self.about {
            _ if self.off().is_some() => Beside::Nothing,
            About::Nothing | About::Primary | About::Speed | About::Acceleration => Beside::Chart,
            about if about.is_scrolling() => Beside::Page,
            About::Gesture => Beside::Workspaces,
            _ => Beside::Nothing,
        }
    }

    /// Whether something in it moves on and on
    pub fn is_acting(&self) -> bool {
        let taps = self.setup.taps();
        self.off().is_none()
            && match self.about {
                About::Tap => taps.enabled,
                About::Drag => taps.drag,
                About::DragLock | About::Gesture => true,
                about => about.is_scrolling(),
            }
    }

    /// How long one scroll takes. Fast scrolling looks fast.
    fn turn(&self) -> f32 {
        let speed = self.setup.scroll_speed() as f32 - SCROLL_SPEED as f32;
        (1.7 / (speed / 40.0).exp2()).clamp(0.6, 3.2)
    }

    /// Where a movement that takes this many seconds is now
    fn time(&self, seconds: f32) -> f32 {
        (self.clock / seconds).fract()
    }

    /// What the picture shows, in words
    pub fn caption(&self) -> String {
        let setup = self.setup;
        let (left, right) = if setup.is_left_handed() {
            (
                crate::fl!("common-hands-side-right"),
                crate::fl!("common-hands-side-left"),
            )
        } else {
            (
                crate::fl!("common-hands-side-left"),
                crate::fl!("common-hands-side-right"),
            )
        };
        let taps = setup.taps();
        if self.off().is_some() {
            return crate::fl!("common-hands-touchpad-off-apply");
        }
        match self.about {
            About::Nothing if self.kind == (Kind::Mouse { is_plugged: false }) => {
                crate::fl!("common-hands-mouse-unplugged")
            }
            about if about.is_scrolling() => {
                let is_natural = self.is_natural();
                let way = |up| {
                    if up {
                        crate::fl!("common-hands-dir-up")
                    } else {
                        crate::fl!("common-hands-dir-down")
                    }
                };
                if self.is_mouse() {
                    let direction = way(!is_natural);
                    crate::fl!("common-hands-mouse-scroll", direction = direction.as_str())
                } else {
                    let direction = way(is_natural);
                    let fingers = match about {
                        About::Edge => crate::fl!("common-hands-scroll-edge-right"),
                        _ if self.is_at_edge() => crate::fl!("common-hands-scroll-edge"),
                        _ => crate::fl!("common-hands-scroll-two"),
                    };
                    crate::fl!(
                        "common-hands-touchpad-scroll",
                        fingers = fingers.as_str(),
                        direction = direction.as_str()
                    )
                }
            }
            About::Speed | About::Acceleration if setup.accelerates() => {
                crate::fl!("common-hands-accel")
            }
            About::Speed | About::Acceleration if self.is_mouse() => {
                crate::fl!("common-hands-linear-mouse")
            }
            About::Speed | About::Acceleration => crate::fl!("common-hands-linear-touchpad"),
            About::Primary if !self.is_mouse() => crate::fl!(
                "common-hands-primary-touchpad",
                left = left.as_str(),
                right = right.as_str()
            ),
            _ if self.is_mouse() => {
                let first = if setup.is_left_handed() {
                    crate::fl!("common-hands-first-right")
                } else {
                    crate::fl!("common-hands-first-left")
                };
                crate::fl!(
                    "common-hands-primary-mouse",
                    first = first.as_str(),
                    right = right.as_str()
                )
            }
            About::FingerClicks => crate::fl!("common-hands-finger-clicks"),
            About::Tap if taps.enabled => crate::fl!("common-hands-tap-on"),
            About::Tap => crate::fl!("common-hands-tap-off"),
            About::AreaClicks => crate::fl!("common-hands-area-clicks"),
            About::Drag => crate::fl!("common-hands-drag"),
            About::DragLock if taps.drag_lock => crate::fl!("common-hands-drag-lock-on"),
            About::DragLock => crate::fl!("common-hands-drag-lock-off"),
            About::Gesture if self.is_vertical => crate::fl!("common-hands-gesture-vertical"),
            About::Gesture => crate::fl!("common-hands-gesture-horizontal"),
            About::Typing if setup.rests_while_typing() => crate::fl!("common-hands-typing-on"),
            About::Typing => crate::fl!("common-hands-typing-off"),
            _ if setup.has_areas() => crate::fl!("common-hands-area-clicks"),
            _ => crate::fl!("common-hands-with-fingers"),
        }
    }

    fn fingers(&self) -> Fingers {
        let none = Fingers {
            places: Vec::new(),
            at: STILL,
        };
        if self.off().is_some() {
            return none;
        }
        let groups = || {
            [26.0, 72.0, 89.0, 132.0, 149.0, 166.0]
                .map(|x| [x, 40.0])
                .to_vec()
        };
        let one = vec![[88.0, 47.0]];
        let taps = self.setup.taps();
        let (places, at) = match self.about {
            about if about.is_scrolling() => {
                let (y, seen) = swipe(self.time(self.turn()), -18.0);
                let places = if self.is_at_edge() {
                    vec![[173.0, 47.0]]
                } else {
                    vec![[76.0, 47.0], [101.0, 47.0]]
                };
                (places, Step { y, seen, ..STILL })
            }
            About::Tap if taps.enabled => {
                let moments = [(0.0, 1.0), (0.3, 0.6), (0.6, 1.0)];
                let size = track(self.time(1.2), &moments);
                (groups(), Step { size, ..STILL })
            }
            About::Drag if taps.drag => (one, drag(self.time(1.8))),
            About::DragLock if taps.drag_lock => (one, drag_twice(self.time(2.4))),
            About::DragLock => (one, drag(self.time(1.8))),
            About::Gesture => {
                let places = [58.0, 77.0, 96.0, 115.0].map(|x| [x, 47.0]).to_vec();
                let way = if self.is_vertical { -18.0 } else { -24.0 };
                let (place, seen) = swipe(self.time(1.8), way);
                let (x, y) = if self.is_vertical {
                    (0.0, place)
                } else {
                    (place, 0.0)
                };
                (
                    places,
                    Step {
                        x,
                        y,
                        seen,
                        ..STILL
                    },
                )
            }
            About::FingerClicks => (groups(), STILL),
            About::Nothing if !self.setup.has_areas() => (groups(), STILL),
            _ => return none,
        };
        Fingers { places, at }
    }

    fn zones(&self, kit: Colors) -> Vec<Zone> {
        if self.off().is_some() {
            return Vec::new();
        }
        let zone = |area, words: String, fill| Zone { area, words, fill };
        let areas = || {
            let [middle, menu] = [[64.0, 74.0, 60.0, 30.0], [128.0, 74.0, 58.0, 30.0]];
            vec![
                zone(middle, crate::fl!("common-middle"), Some(kit.tint)),
                zone(menu, crate::fl!("common-hands-zone-menu"), Some(kit.tint)),
            ]
        };
        let words = || {
            [
                (12.0, 42.0, crate::fl!("common-hands-zone-click")),
                (66.0, 42.0, crate::fl!("common-hands-zone-menu")),
                (132.0, 47.0, crate::fl!("common-middle")),
            ]
            .map(|(x, width, words)| zone([x, 64.0, width, 22.0], words, None))
            .into()
        };
        match self.about {
            about if about.is_scrolling() && self.is_at_edge() => {
                vec![zone(
                    [170.0, 0.0, 20.0, HEIGHT],
                    String::new(),
                    Some(kit.tint),
                )]
            }
            About::FingerClicks => words(),
            About::Tap if self.setup.taps().enabled => words(),
            About::AreaClicks => areas(),
            About::Primary => {
                let [left, right] = if self.setup.is_left_handed() {
                    [
                        crate::fl!("common-hands-zone-menu"),
                        crate::fl!("common-hands-zone-click"),
                    ]
                } else {
                    [
                        crate::fl!("common-hands-zone-click"),
                        crate::fl!("common-hands-zone-menu"),
                    ]
                };
                let fill = |share| Some(between(kit.tint, kit.track, share));
                vec![
                    zone([2.0, 82.0, 92.0, 24.0], left, fill(1.0 - self.right)),
                    zone([96.0, 82.0, 92.0, 24.0], right, fill(self.right)),
                ]
            }
            About::Nothing if self.setup.has_areas() => areas(),
            About::Nothing => words(),
            _ => Vec::new(),
        }
    }

    /// Words on a touchpad that does nothing now
    fn rest(&self) -> String {
        let taps = self.setup.taps();
        match self.about {
            _ if self.off().is_some() => self.off().unwrap_or_default().to_owned(),
            About::Tap if !taps.enabled => crate::fl!("common-hands-rest-taps-off"),
            About::Drag if !taps.drag => crate::fl!("common-off"),
            About::Typing if self.setup.rests_while_typing() => {
                crate::fl!("common-hands-rest-typing")
            }
            _ => String::new(),
        }
    }
}

/// How far the pointer goes for how fast the hand moves, as the outline of a line
fn travel(speed: u32, is_curved: bool) -> String {
    let gain = 0.2 + speed as f32 / 100.0 * 0.6;
    let point = |at: u32| {
        let x = at as f32 / 20.0;
        let curve = if is_curved { 0.35 + 1.3 * x } else { 1.0 };
        let y = (gain * x * curve).min(1.0);
        format!("{:.1} {:.1}", 14.0 + x * 126.0, 92.0 - y * 82.0)
    };
    let points: Vec<String> = (0..=20).map(point).collect();
    format!("M{}", points.join("L"))
}

/// How a picture in SVG says that something, `fill` or `stroke`, has a colour
fn paint(what: &str, color: Color) -> String {
    let [red, green, blue, _] = color.into_rgba8();
    let cover = color.a;
    format!("{what}='rgb({red},{green},{blue})' {what}-opacity='{cover}'")
}

/// What a colour that lets something through looks like on a surface. Pictures in SVG are mixed
/// in another way than everything else, so there it would be too dark.
fn on(surface: Color, color: Color) -> Color {
    let (light, below) = (color.into_linear(), surface.into_linear());
    let part = |at: usize| mix(below[at], light[at], color.a);
    Color::from_linear_rgba(part(0), part(1), part(2), 1.0)
}

fn picture<'a>(content: &str, width: f32, height: f32) -> svg::Svg<'a> {
    let words = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {width} {height}' fill='none'>\
         {content}</svg>"
    );
    svg(svg::Handle::from_memory(words.into_bytes()))
        .width(width)
        .height(height)
}

/// Puts something in a place of its own.
pub(crate) fn at<'a, M: 'a>(
    [x, y]: [f32; 2],
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    container(content)
        .padding(iced::padding::left(x).top(y))
        .into()
}

impl Colors {
    /// The picture above the settings of a mouse or a touchpad, on a page this wide
    pub fn hands<'a, M: 'a>(self, hands: &Hands<'_>, width: f32) -> Element<'a, M> {
        let device = if hands.is_mouse() {
            self.mouse(hands)
        } else {
            self.touchpad(hands)
        };
        let beside: Element<'a, M> = match hands.beside() {
            Beside::Nothing => space().width(SIDE).into(),
            Beside::Chart => self.chart(hands),
            Beside::Page => self.moving_page(hands),
            Beside::Workspaces => self.workspaces(hands),
        };
        // With little room only the pages next to it are there, since what they show matters
        let (side, gap) = match hands.beside() {
            _ if !self.is_narrow => (SIDE, if hands.is_mouse() { 32.0 } else { 40.0 }),
            Beside::Page | Beside::Workspaces => (92.0, 14.0),
            Beside::Nothing | Beside::Chart => (0.0, 0.0),
        };
        let beside = container(beside).center_x(side).clip(true);
        let picture = row![device, beside].spacing(gap).align_y(Alignment::Center);
        let scene = if hands.is_mouse() { MOUSE_SCENE } else { SCENE };
        self.scene((picture, scene), hands.caption(), width)
    }

    /// A picture that stays above the settings, with what it shows
    pub(crate) fn scene<'a, M: 'a>(
        self,
        (picture, height): (impl Into<Element<'a, M>>, f32),
        caption: String,
        width: f32,
    ) -> Element<'a, M> {
        let caption = text(caption)
            .size(self.text_size(SMALL))
            .font(self.font)
            .color(self.quiet)
            .center()
            .width(Length::Fill);
        let content = column![
            container(picture).center_x(Length::Fill).center_y(height),
            container(caption).padding(iced::padding::left(START).right(EDGE)),
            self.hairline(Length::Fill, 1),
        ]
        .spacing(5)
        .max_width(width);
        container(content).center_x(Length::Fill).into()
    }

    fn mouse<'a, M: 'a>(self, hands: &Hands<'_>) -> Element<'a, M> {
        let seen = mix(0.4, 1.0, hands.awake);
        let fade = |color: Color| color.scale_alpha(seen);
        let gap = self.surface;
        let button = |share: f32| fade(between(self.off, self.track, share));
        let is_rolling = hands.about.is_scrolling();
        let corner = |left: f32, right: f32| Radius {
            top_left: left,
            top_right: right,
            bottom_right: 0.0,
            bottom_left: 0.0,
        };
        let mut picture = Drawing::new(98.0, 148.0)
            .shape(
                [0.0, 67.0, 98.0, 81.0],
                border::radius(0).bottom(49),
                fade(self.off),
            )
            .shape(
                [0.0, 0.0, 47.5, 64.0],
                corner(47.5, 0.0),
                button(1.0 - hands.right),
            )
            .shape(
                [50.5, 0.0, 47.5, 64.0],
                corner(0.0, 47.5),
                button(hands.right),
            )
            .shape([41.0, 14.0, 16.0, 36.0], 8, gap);
        let (y, wheel) = if is_rolling {
            let (y, seen) = swipe(hands.time(hands.turn()), 8.5);
            (y, self.accent.scale_alpha(seen))
        } else {
            (0.0, self.dots)
        };
        picture = picture.shape([46.0, 26.0 + y, 6.0, 12.0], 3, fade(wheel));
        let is_left_handed = hands.setup.is_left_handed();
        let word = |is_first: bool, share: f32| {
            let words = if is_first {
                crate::fl!("common-hands-zone-click")
            } else {
                crate::fl!("common-hands-zone-menu")
            };
            self.words(words, 11.5, fade(between(self.quiet, self.accent, share)))
        };
        let words_at = iced::padding::top(20);
        row![
            container(word(!is_left_handed, 1.0 - hands.right))
                .align_right(46)
                .padding(words_at),
            picture,
            container(word(is_left_handed, hands.right))
                .width(46)
                .padding(words_at),
        ]
        .spacing(12)
        .width(MOUSE_PAD)
        .into()
    }

    fn touchpad<'a, M: 'a>(self, hands: &Hands<'_>) -> Element<'a, M> {
        // While it rests, what is on it is paler
        let seen = hands.shown * mix(0.3, 1.0, hands.awake);
        let mut picture = Drawing::new(PAD, HEIGHT).shape([0.0, 0.0, PAD, HEIGHT], 12, self.off);
        let mut layers: Vec<Element<'a, M>> = Vec::new();
        for zone in hands.zones(self) {
            let [x, y, width, height] = zone.area;
            if let Some(fill) = zone.fill {
                // One at the edge has the corners of the touchpad
                let radius = if height == HEIGHT {
                    border::radius(0).right(12)
                } else {
                    border::radius(6)
                };
                picture = picture.shape(zone.area, radius, fill.scale_alpha(seen));
            }
            let words = self.words(zone.words, 11.0, self.accent.scale_alpha(seen));
            let words = container(words).center_x(width).center_y(height);
            layers.push(at([x, y], words));
        }
        let fingers = hands.fingers();
        let Step { x, y, size, .. } = fingers.at;
        let tint = self.accent.scale_alpha(seen * fingers.at.seen);
        for [left, top] in fingers.places {
            let wide = 13.0 * size;
            let edge = (13.0 - wide) / 2.0;
            let area = [left + x + edge, top + y + edge, wide, wide];
            picture = picture.shape(area, wide / 2.0, tint);
        }
        let rest = self.words(hands.rest(), SMALL, self.quiet.scale_alpha(hands.shown));
        let rest = container(rest).center_x(PAD).center_y(HEIGHT);
        stack![picture].extend(layers).push(rest).into()
    }

    fn chart<'a, M: 'a>(self, hands: &Hands<'_>) -> Element<'a, M> {
        let speed = hands.setup.speed();
        let is_curved = hands.setup.accelerates();
        let [line, dots, accent] = [self.dots.scale_alpha(0.5), self.dots, self.accent]
            .map(|color| paint("stroke", color));
        let even = if is_curved {
            let path = travel(speed, false);
            format!("<path d='{path}' {dots} stroke-dasharray='3 4'/>")
        } else {
            String::new()
        };
        let path = travel(speed, is_curved);
        let content = format!(
            "<path d='M14 6V92H142' {line}/>{even}\
             <path d='{path}' {accent} stroke-width='2' stroke-dasharray='10 4'/>"
        );
        let tint = self.quiet.scale_alpha(hands.shown);
        let hand = container(self.words(crate::fl!("common-hands-chart-hand-speed"), 10.0, tint))
            .align_right(142);
        stack![
            picture(&content, SIDE, HEIGHT).opacity(hands.shown),
            at(
                [20.0, 2.0],
                self.words(crate::fl!("common-hands-chart-pointer"), 10.0, tint)
            ),
            at([0.0, 94.0], hand),
        ]
        .into()
    }

    /// A page that follows the scrolling next to it
    fn moving_page<'a, M: 'a>(self, hands: &Hands<'_>) -> Element<'a, M> {
        const WIDTHS: [f32; 12] = [
            52.0, 68.0, 60.0, 34.0, 68.0, 56.0, 64.0, 44.0, 68.0, 52.0, 60.0, 40.0,
        ];
        let time = hands.time(hands.turn());
        // A wheel that rolls towards you moves like fingers that go down
        let goes_up = hands.is_natural() != hands.is_mouse();
        let (from, to) = if goes_up { (0.0, -42.0) } else { (-42.0, 0.0) };
        let mut top = track(time, &[(0.15, from), (0.75, to)]);
        let mut page = Drawing::new(88.0, 104.0);
        for (index, width) in WIDTHS.into_iter().enumerate() {
            let (height, fill) = if index == 3 {
                (24.0, self.track)
            } else {
                (5.0, self.off)
            };
            top += 7.0;
            let fill = fill.scale_alpha(hands.shown);
            page = page.shape([10.0, top, width, height], 3, fill);
            top += height;
        }
        let line = self.line.scale_alpha(hands.shown);
        container(page)
            .padding(1)
            .style(move |_: &Theme| container::Style {
                border: border::rounded(8).color(line).width(1),
                ..container::Style::default()
            })
            .into()
    }

    fn workspaces<'a, M: 'a>(self, hands: &Hands<'_>) -> Element<'a, M> {
        let time = track(hands.time(1.8), &[(0.15, 0.0), (0.75, 1.0)]);
        let mut picture = Drawing::new(SIDE, HEIGHT);
        for index in 0..3 {
            let fill = if index == 1 { self.track } else { self.off };
            let steps = index as f32 - time;
            let place = if hands.is_vertical {
                [42.0, 32.0 + 52.0 * steps]
            } else {
                [42.0 + 74.0 * steps, 32.0]
            };
            let [x, y] = place;
            picture = picture.shape([x, y, 66.0, 44.0], 7, fill.scale_alpha(hands.shown));
        }
        picture.into()
    }

    /// The picture above the settings of drawing tablets: the tablet and the screens
    pub fn tablet<'a, M: Clone + 'a>(
        self,
        tablet: TabletPicture<'a, M>,
        width: f32,
    ) -> Element<'a, M> {
        let off = on(self.surface, self.off);
        let [off, dots] = [off, self.dots].map(|color| paint("fill", color));
        let quiet = paint("stroke", self.quiet);
        let pen = paint("stroke", between(self.dots, self.accent, tablet.awake));
        // The tablet has the shape that it really has, within reason
        let height = tablet
            .shape
            .map_or(80.0, |shape| (116.0 / shape).clamp(50.0, 84.0));
        let top = (100.0 - height) / 2.0;
        let content = format!(
            "<rect width='148' height='100' rx='12' {off}/>\
             <g {dots}><circle cx='12' cy='32' r='4'/><circle cx='12' cy='50' r='4'/>\
             <circle cx='12' cy='68' r='4'/></g>\
             <rect x='24.5' y='{}' width='115' height='{}' rx='6' {quiet} \
             stroke-dasharray='3 3'/><circle cx='82' cy='50' r='13' {pen} \
             stroke-width='2'/>",
            top + 0.5,
            height - 1.0
        );
        // It shrinks while it turns, so that its corners stay inside the picture
        let (sin, cos) = (tablet.turned * PI).sin_cos();
        let size = 100.0 / (148.0 * sin.abs() + 100.0 * cos.abs()).max(100.0);
        let edge = (1.0 - size) / 2.0;
        let (x, y) = (148.0 * edge, 100.0 * edge);
        let content = format!("<g transform='translate({x} {y}) scale({size})'>{content}</g>");
        let device = picture(&content, 148.0, 100.0)
            .rotation(iced::Rotation::Floating((tablet.turned * PI).into()))
            .opacity(mix(0.4, 1.0, tablet.awake));
        let size = |screen: &Screen<'a, M>| {
            let height = if screen.is_built_in { 46.0 } else { 58.0 };
            [(height * screen.shape).clamp(26.0, 140.0), height]
        };
        let all: f32 = tablet
            .screens
            .iter()
            .map(|screen| size(screen)[0] + 10.0)
            .sum();
        let scale = (300.0 / all).min(1.0);
        let shape = tablet.shape;
        let screens = tablet.screens.into_iter().map(|screen| {
            let [width, height] = size(&screen).map(|length| length * scale);
            self.screen(screen, width, height, shape)
        });
        let screens = row(screens).spacing(10.0 * scale).align_y(Alignment::End);
        let picture = row![device, screens].spacing(34).align_y(Alignment::Center);
        self.scene((picture, SCENE), tablet.caption.into_owned(), width)
    }

    fn screen<'a, M: Clone + 'a>(
        self,
        screen: Screen<'a, M>,
        width: f32,
        height: f32,
        tablet: Option<f32>,
    ) -> Element<'a, M> {
        let chosen = screen.chosen;
        // A circle on the tablet is stretched to the shape of the screen
        let tall = height * 0.5;
        let stretch = tablet.map_or(1.0, |shape| screen.shape / shape);
        let wide = (tall * stretch).clamp(tall * 0.4, width - 8.0);
        let ring = paint("stroke", self.accent);
        let (rx, ry) = (wide / 2.0 - 1.0, tall / 2.0 - 1.0);
        let (cx, cy) = (width / 2.0, height / 2.0);
        let ring = picture(
            &format!(
                "<ellipse cx='{cx}' cy='{cy}' rx='{rx}' ry='{ry}' {ring} \
                 stroke-width='2'/>"
            ),
            width,
            height,
        )
        .opacity(chosen);
        let picture = container(ring).style(move |_: &Theme| container::Style {
            background: Some(self.tint.scale_alpha(chosen).into()),
            border: border::rounded(6)
                .color(between(self.line, self.accent, chosen))
                .width(1),
            ..container::Style::default()
        });
        let name = self.words(screen.name, 11.0, between(self.quiet, self.accent, chosen));
        let content = column![picture, name].spacing(4).align_x(Alignment::Center);
        button(content)
            .on_press_maybe(screen.press)
            .padding(0)
            .style(|_: &Theme, _| button::Style::default())
            .into()
    }
}

/// A drawing tablet and the screens that it can be for
pub struct TabletPicture<'a, M> {
    pub shape: Option<f32>,
    /// How far it is turned round
    pub turned: f32,
    /// 1 when it is in use
    pub awake: f32,
    pub screens: Vec<Screen<'a, M>>,
    pub caption: std::borrow::Cow<'a, str>,
}

pub struct Screen<'a, M> {
    pub name: std::borrow::Cow<'a, str>,
    pub shape: f32,
    pub is_built_in: bool,
    /// How far it is on its way to being the one that the pen is for
    pub chosen: f32,
    pub press: Option<M>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use bluecosm_core::desktop::pointing::{Clicks, ScrollBy};

    fn hands(setup: &Setup, kind: Kind, about: About) -> Hands<'_> {
        Hands {
            kind,
            about,
            setup,
            is_vertical: false,
            clock: 0.0,
            shown: 1.0,
            right: 0.0,
            awake: 1.0,
        }
    }

    const MOUSE: Kind = Kind::Mouse { is_plugged: true };
    const TOUCHPAD: Kind = Kind::Touchpad { off: None };

    #[test]
    fn says_which_way_the_page_goes() {
        let mut setup = Setup::default();
        let says = |setup: &Setup, kind, about| hands(setup, kind, about).caption();
        let up = crate::fl!("common-hands-dir-up");
        let down = crate::fl!("common-hands-dir-down");
        let two = crate::fl!("common-hands-scroll-two");
        let edge = crate::fl!("common-hands-scroll-edge");
        assert_eq!(
            says(&setup, MOUSE, About::Scrolling),
            crate::fl!("common-hands-mouse-scroll", direction = up.as_str())
        );
        assert_eq!(
            says(&setup, TOUCHPAD, About::Scrolling),
            crate::fl!(
                "common-hands-touchpad-scroll",
                fingers = two.as_str(),
                direction = up.as_str()
            )
        );
        setup.set_natural(true);
        assert_eq!(
            says(&setup, MOUSE, About::Scrolling),
            crate::fl!("common-hands-mouse-scroll", direction = down.as_str())
        );
        setup.set_natural(false);
        setup.set_scroll_by(ScrollBy::Edge);
        assert_eq!(
            says(&setup, TOUCHPAD, About::Scrolling),
            crate::fl!(
                "common-hands-touchpad-scroll",
                fingers = edge.as_str(),
                direction = down.as_str()
            )
        );
    }

    #[test]
    fn shows_the_buttons_as_they_are() {
        let mut setup = Setup::default();
        setup.set_left_handed(true);
        let first = crate::fl!("common-hands-first-right");
        let second = crate::fl!("common-hands-side-left");
        assert_eq!(
            hands(&setup, MOUSE, About::Nothing).caption(),
            crate::fl!(
                "common-hands-primary-mouse",
                first = first.as_str(),
                right = second.as_str()
            )
        );
        setup.set_clicks(Clicks::ButtonAreas);
        let zones = hands(&setup, TOUCHPAD, About::Nothing).zones(crate::kit::colors(true));
        assert_eq!(zones.len(), 2);
    }

    #[test]
    fn a_touchpad_that_is_off_does_nothing() {
        let setup = Setup::default();
        let off = Kind::Touchpad {
            off: Some("Off".to_owned()),
        };
        let hands = hands(&setup, off, About::Scrolling);
        assert!(!hands.is_acting() && hands.fingers().places.is_empty());
        assert_eq!(
            (hands.beside(), hands.rest()),
            (Beside::Nothing, "Off".to_owned())
        );
    }

    #[test]
    fn moves_between_its_moments() {
        let moments = [(0.15, -45.0), (0.8, 45.0)];
        assert_eq!(track(0.0, &moments), -45.0);
        assert!(track(0.475, &moments).abs() < 0.01);
        assert_eq!(track(0.9, &moments), 45.0);
    }
}
