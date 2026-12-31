//! Two windows that show how windows look and which one has the focus. One of them can be dragged.

use iced::{Color, Element, Point, Rectangle, Size, Vector, color, mouse::Interaction};

use super::{
    spaces::{Over, over},
    wall,
};
use crate::kit::{Colors, Icon};
use crate::title_bar::{Button, Side, Style, Title, TitleBar};
use crate::widgets::stage::{Piece, Pointer, Stage};

const SCREEN: Size = Size::new(480.0, 160.0);
const STAYS: Rectangle = Rectangle {
    x: 8.0,
    y: 12.0,
    width: 182.0,
    height: 138.0,
};
const FLOATS: Size = Size::new(170.0, 92.0);
/// The window that can be dragged
pub const FLOATING: usize = 1;
/// How close to an edge it gets pulled there
const PULL: f32 = 22.0;
/// How large the picture is
const SCALE: f32 = 0.58;

/// Where the floating window is at first
pub const START: Point = Point::new(236.0, 34.0);

/// What the settings say
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Looks {
    pub system_headers: bool,
    pub hint: bool,
    pub bar: TitleBar,
}

pub struct WindowsPicture {
    pub looks: Looks,
    /// Where the floating window is
    pub at: Point,
    pub is_held: bool,
    pub focus: usize,
    /// The window that gets the focus soon, and how much of the time has passed
    pub waits: Option<(usize, f32)>,
    /// The window that the pointer in the picture is on. None if the real one is there.
    pub pointer: Option<usize>,
    pub over: Option<Over>,
    pub caption: std::borrow::Cow<'static, str>,
}

fn areas(at: Point) -> [Rectangle; 2] {
    [STAYS, Rectangle::new(at, FLOATS)]
}

/// The window here
pub fn window_at(floating: Point, at: Point) -> Option<usize> {
    // The floating one is on top
    let areas = areas(floating);
    (0..2).rev().find(|index| areas[*index].contains(at))
}

/// Keeps the floating window on the screen.
pub fn inside(at: Point) -> Point {
    Point::new(
        at.x.clamp(0.0, SCREEN.width - FLOATS.width),
        at.y.clamp(0.0, SCREEN.height - FLOATS.height),
    )
}

/// Where a window goes that is let go here, if an edge pulls it
pub fn pulled(at: Point) -> Point {
    let near = |at: f32, edges: [f32; 3]| {
        let mut near = edges.into_iter().filter(|edge| (edge - at).abs() <= PULL);
        near.next().unwrap_or(at)
    };
    let beside = STAYS.x + STAYS.width + 6.0;
    Point::new(
        near(at.x, [0.0, beside, SCREEN.width - FLOATS.width]),
        near(at.y, [0.0, SCREEN.height - FLOATS.height, STAYS.y]),
    )
}

impl WindowsPicture {
    pub fn view<'a, M: 'a>(
        &self,
        kit: Colors,
        width: f32,
        on_pointer: impl Fn(Pointer) -> M + 'a,
    ) -> Element<'a, M> {
        let screen = Rectangle::with_size(SCREEN);
        let mut pieces = wall(0, screen);
        for (index, area) in areas(self.at).into_iter().enumerate() {
            pieces.extend(self.window(kit, index, area));
        }
        let shown = if self.pointer.is_some() { 1.0 } else { 0.0 };
        let on = areas(self.at)[self.pointer.unwrap_or(self.focus)];
        let corner = on.center() - Vector::new(6.0, -8.0);
        let ink = kit.text.scale_alpha(shown);
        let area = [corner.x, corner.y, 17.0, 17.0];
        pieces.push(Piece::icon("pointer", 0, area, Icon::Pointer, ink));
        pieces.extend(over(self.over, screen, 1.0));

        let hand = if self.is_held {
            Interaction::Grabbing
        } else {
            Interaction::Grab
        };
        let stage = Stage::new(SCREEN, pieces, kit.fonts())
            // What follows the pointer or the time is where it is
            .gliding(!self.is_held && self.waits.is_none())
            .on_pointer(on_pointer)
            .hands(vec![(areas(self.at)[FLOATING], hand)]);
        kit.captioned((stage, SCREEN), self.caption.clone(), width)
    }

    fn window(&self, kit: Colors, index: usize, window: Rectangle) -> Vec<Piece> {
        let looks = self.looks;
        let has_focus = self.focus == index;
        // An app that draws its own
        let is_own = !looks.system_headers && index == FLOATING;
        let clip = Rectangle::with_size(SCREEN);
        let name = |part: usize| index * 20 + part;
        let surface = Color {
            a: 1.0,
            ..kit.surface
        };
        let Rectangle {
            x,
            y,
            width,
            height,
        } = window;
        let mut pieces = Vec::new();

        let head = if is_own {
            30.0
        } else {
            looks.bar.height as f32 * SCALE
        };
        let (line, thick) = if looks.hint && has_focus {
            (kit.accent, 2.5)
        } else {
            (kit.dots, 1.0)
        };
        pieces.push(
            Piece::new("frame", name(0), [x, y, width, height], 7.0, surface).outlined(line, thick),
        );
        let bar = if is_own {
            color!(0x3b3350)
        } else if looks.bar.tint && has_focus {
            kit.tint
        } else {
            kit.line.scale_alpha(0.0)
        };
        let area = [x + 3.0, y + 3.0, width - 6.0, head - 3.0];
        pieces.push(Piece::new("head", name(0), area, 5.0, bar));
        let area = [x + 3.0, y + head, width - 6.0, 1.0];
        pieces.push(Piece::new("under", name(0), area, 0.0, kit.line));

        let ink = if is_own { Color::WHITE } else { kit.text };
        let title = match (is_own, index) {
            (true, _) => crate::fl!("common-mini-own-header"),
            (_, FLOATING) => crate::fl!("common-mini-notes"),
            _ => crate::fl!("common-mini-files"),
        };
        let middle = y + (head + 2.0) / 2.0;
        let (buttons, room) = self.buttons(kit, index, window, middle, is_own);
        let bar = looks.bar;
        if is_own || bar.title != Title::Hidden {
            let long = kit.width(&title, 11.0) + 2.0;
            let badge = if bar.icon && !is_own { 13.0 } else { 0.0 };
            let left = match (is_own, bar.title, bar.side) {
                (true, ..) => x + (84.0 - long) / 2.0,
                (_, Title::Side, Side::Left) => x + 12.0 + room,
                (_, Title::Side, Side::Right) => x + 10.0,
                // In the middle, unless the buttons are there
                (_, _, Side::Left) => (x + (width - long - badge) / 2.0).max(x + 12.0 + room),
                (_, _, Side::Right) => {
                    let most = x + width - 12.0 - room - long - badge;
                    (x + (width - long - badge) / 2.0).min(most)
                }
            };
            if badge > 0.0 {
                let color = [color!(0xd08a3c), color!(0x2f7ea6)][index];
                let area = [left, middle - 4.5, 9.0, 9.0];
                pieces.push(Piece::new("badge", name(0), area, 2.5, color));
            }
            let area = [left + badge, middle - 5.5, long, 11.0];
            // It has a name of its own, so that it doesn't stretch into the other one
            let words = Piece::words("title", name(usize::from(is_own)), area, &title, ink);
            pieces.push(words.bold(has_focus));
        }
        pieces.extend(buttons);
        for (line, share) in [0.7, 0.52].into_iter().enumerate() {
            let top = y + head + 8.0 + 9.0 * line as f32;
            let area = [x + 9.0, top, (width - 18.0) * share, 4.0];
            pieces.push(Piece::new("text", name(line), area, 2.0, kit.off));
        }
        if let Some((_, passed)) = self.waits.filter(|(waits, _)| *waits == index) {
            let area = [x + 6.0, y + height - 6.0, (width - 12.0) * passed, 3.0];
            pieces.push(Piece::new("wait", name(0), area, 1.5, kit.accent));
        }
        pieces.into_iter().map(|piece| piece.inside(clip)).collect()
    }

    /// The buttons of a window, and how much of its title bar they take
    fn buttons(
        &self,
        kit: Colors,
        index: usize,
        window: Rectangle,
        middle: f32,
        is_own: bool,
    ) -> (Vec<Piece>, f32) {
        let bar = self.looks.bar;
        let name = |part: usize| index * 20 + part;
        let is_tinted = bar.tint && self.focus == index && !is_own;
        let high = (bar.height as f32 * SCALE - 4.0).min(14.0);
        let (size, gap) = match bar.style {
            _ if is_own => (Size::new(14.0, 14.0), 5.0),
            Style::Plain => (Size::new(14.0, high), 1.0),
            Style::Round => (Size::new(high, high), 4.0),
            Style::Lines => (Size::new(13.0, high), 0.0),
            Style::Leaf => (Size::new(15.0, high), 2.0),
        };
        let shown = if is_own {
            let right = TitleBar {
                side: Side::Right,
                ..bar
            };
            right.buttons()
        } else {
            bar.buttons()
        };
        let room = shown.len() as f32 * (size.width + gap) - gap;
        let mut x = if is_own || bar.side == Side::Right {
            window.x + window.width - 7.0 - room
        } else {
            window.x + 7.0
        };
        let mut pieces = Vec::new();
        for button in shown {
            let kind = match button {
                Button::Close => "close",
                Button::Minimize => "minimize",
                Button::Maximize | Button::Restore => "maximize",
            };
            let is_close = button == Button::Close;
            let center = Point::new(x + size.width / 2.0, middle);
            x += size.width + gap;
            let around = |width: f32, height: f32| {
                [
                    center.x - width / 2.0,
                    center.y - height / 2.0,
                    width,
                    height,
                ]
            };
            if !is_own && bar.style == Style::Lines {
                let color = if is_close && self.focus == index {
                    kit.accent
                } else {
                    kit.dots
                };
                let width = if kind == "maximize" { 8.5 } else { 6.5 };
                pieces.push(Piece::new(kind, name(0), around(width, 2.0), 1.0, color));
                continue;
            }
            let (back, ink, radius) = match bar.style {
                _ if is_own && is_close => (color!(0xc9605a), Color::WHITE, 7.0),
                _ if is_own => (Color::TRANSPARENT, Color::WHITE, 7.0),
                Style::Leaf if is_tinted => (kit.track, kit.accent, 4.0),
                Style::Leaf => (kit.tint, kit.accent, 4.0),
                Style::Round => (kit.off, kit.text, 7.0),
                Style::Plain | Style::Lines => (kit.off.scale_alpha(0.0), kit.text, 7.0),
            };
            let area = around(size.width, size.height);
            pieces.push(Piece::new(kind, name(0), area, radius, back));
            pieces.push(match button {
                Button::Close => Piece::icon(kind, name(1), around(9.0, 9.0), Icon::Close, ink),
                Button::Minimize => Piece::icon(kind, name(1), around(9.0, 9.0), Icon::Minus, ink),
                _ => {
                    let clear = ink.scale_alpha(0.0);
                    Piece::new(kind, name(1), around(6.0, 6.0), 1.0, clear).outlined(ink, 1.0)
                }
            });
        }
        (pieces, room)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_pull_a_window_that_is_close() {
        assert_eq!(pulled(Point::new(15.0, 60.0)), Point::new(0.0, 68.0));
        assert_eq!(pulled(START), START + Vector::new(0.0, -22.0));
        assert_eq!(pulled(Point::new(250.0, 40.0)), Point::new(250.0, 40.0));
        assert_eq!(pulled(Point::new(300.0, 5.0)), Point::new(310.0, 0.0));
        assert_eq!(inside(Point::new(-5.0, 500.0)), Point::new(0.0, 68.0));
    }

    #[test]
    fn the_floating_window_is_on_top() {
        let floating = Point::new(100.0, 30.0);
        assert_eq!(window_at(floating, Point::new(120.0, 40.0)), Some(FLOATING));
        assert_eq!(window_at(floating, Point::new(20.0, 40.0)), Some(0));
        assert_eq!(window_at(floating, Point::new(470.0, 5.0)), None);
    }
}
