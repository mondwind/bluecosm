//! The workspaces of all displays, with arrows to go through them as the settings say.

use iced::{
    Alignment, Color, Element, Length, Rectangle, Size, Vector, color,
    widget::{button, column, container, row},
};

use super::{BETWEEN, MOST, Screen, wall};
use crate::kit::{Colors, Icon};
use crate::widgets::page::SMALL;
use crate::widgets::stage::{Piece, Stage};

/// How many workspaces each display has in the picture
pub const COUNT: usize = 3;
const HEIGHTS: [f32; 2] = [96.0, 114.0];
const BUTTON: f32 = 26.0;
/// How far they give way where there are no more
const GIVE: f32 = 7.0;
/// Where windows are on the workspaces of two displays, as parts of the screen
const WINDOWS: [[&[[f32; 4]]; COUNT]; 2] = [
    [
        &[[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 0.5, 1.0]],
        &[[0.12, 0.08, 0.76, 0.84]],
        &[
            [0.0, 0.0, 0.6, 1.0],
            [0.6, 0.0, 0.4, 0.5],
            [0.6, 0.5, 0.4, 0.5],
        ],
    ],
    [
        &[[0.0, 0.0, 0.62, 1.0], [0.62, 0.0, 0.38, 1.0]],
        &[[0.0, 0.0, 1.0, 0.5], [0.0, 0.5, 1.0, 0.5]],
        &[[0.2, 0.16, 0.6, 0.68]],
    ],
];

/// What a key opens, over everything else
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Over {
    /// The overview, and whether somebody types in it
    Workspaces(bool),
    Launcher,
    Applications,
}

pub struct SpacesPicture<'a> {
    pub screens: &'a [Screen],
    pub is_vertical: bool,
    /// The workspace that each display shows
    pub current: &'a [usize],
    /// The display on which there are no more, and whether that is at the end
    pub bump: Option<(usize, bool)>,
    pub over: Option<Over>,
    pub caption: std::borrow::Cow<'a, str>,
}

impl SpacesPicture<'_> {
    /// `on_step` gets the number of a display, and whether to go on or back.
    pub fn view<'a, M: Clone + 'a>(
        &self,
        kit: Colors,
        width: f32,
        on_step: impl Fn(usize, bool) -> M,
    ) -> Element<'a, M> {
        let screens = self.screens.iter().take(MOST);
        let sizes: Vec<_> = screens.clone().map(|screen| screen.size(HEIGHTS)).collect();
        let count = sizes.len() as f32;
        let taken = count * 2.0 * (BUTTON + 2.0) + (count - 1.0).max(0.0) * BETWEEN / 2.0;
        let all: f32 = sizes.iter().map(|size| size.width).sum();
        let share = ((width - taken) / all).min(1.0);
        let highest = sizes.iter().map(|size| size.height).fold(0.0, f32::max) * share;

        let screens = screens
            .zip(sizes)
            .enumerate()
            .map(|(index, (screen, size))| {
                let size = size * share;
                let stage = Stage::new(size, self.pieces(kit, index, size), kit.fonts());
                let name = kit.words(screen.name.clone(), SMALL, kit.quiet);
                let screen = column![stage, name].spacing(4).align_x(Alignment::Center);
                let turn = std::f32::consts::FRAC_PI_2;
                let (back, on) = if self.is_vertical {
                    (2.0 * turn, 0.0)
                } else {
                    (turn, -turn)
                };
                row![
                    turned(kit, back, on_step(index, false)),
                    screen,
                    turned(kit, on, on_step(index, true))
                ]
                .spacing(2)
                .align_y(Alignment::Center)
                .into()
            });
        let content = row(screens)
            .spacing(BETWEEN / 2.0)
            .align_y(Alignment::Center);
        let content = column![
            content,
            kit.words(self.caption.clone().into_owned(), SMALL, kit.quiet)
        ]
        .spacing(6)
        .width(Length::Fill)
        .align_x(Alignment::Center);
        kit.above((content, highest + 44.0), width)
    }

    fn pieces(&self, kit: Colors, index: usize, size: Size) -> Vec<Piece> {
        let screen = Rectangle::with_size(size);
        let mut pieces = wall(0, screen);
        let current = self.current.get(index).copied().unwrap_or_default();
        let give = match self.bump {
            Some((bumped, is_end)) if bumped == index => GIVE * if is_end { -1.0 } else { 1.0 },
            _ => 0.0,
        };
        let surface = Color {
            a: 1.0,
            ..kit.surface
        };
        for (space, windows) in WINDOWS[index % 2].iter().enumerate() {
            let steps = space as f32 - current as f32;
            let by = if self.is_vertical {
                Vector::new(0.0, steps * size.height + give)
            } else {
                Vector::new(steps * size.width + give, 0.0)
            };
            for (at, [x, y, width, height]) in windows.iter().enumerate() {
                let (room, high) = (size.width - 12.0, size.height - 18.0);
                let area = [
                    x * room + 7.0,
                    y * high + 8.0,
                    width * room - 3.0,
                    height * high - 3.0,
                ];
                let window = Piece::new("window", space * 4 + at, area, 4.0, surface)
                    .outlined(kit.dots, 1.0)
                    .moved(by);
                pieces.push(window.inside(screen));
            }
        }
        for space in 0..COUNT {
            let is_here = space == current;
            let long = if is_here { 11.0 } else { 5.0 };
            let after = if space > current { 6.0 } else { 0.0 };
            let along = space as f32 * 10.0 + after - 15.0;
            let area = if self.is_vertical {
                [size.width - 7.0, size.height / 2.0 + along, 4.0, long]
            } else {
                [size.width / 2.0 + along, size.height - 7.0, long, 4.0]
            };
            let ink = Color::WHITE.scale_alpha(if is_here { 1.0 } else { 0.45 });
            pieces.push(Piece::new("mark", space, area, 2.0, ink).inside(screen));
        }
        pieces.extend(over(self.over, screen, 0.55));
        pieces
    }
}

/// An arrow in a round button
fn turned<'a, M: Clone + 'a>(kit: Colors, turn: f32, message: M) -> Element<'a, M> {
    let arrow = container(kit.arrow(Icon::ChevronDown, 15.0, turn)).center(BUTTON);
    button(arrow)
        .on_press(message)
        .padding(0)
        .style(move |_, status| button::Style {
            background: (status != button::Status::Active).then(|| kit.hover.into()),
            border: iced::border::rounded(BUTTON / 2.0),
            ..button::Style::default()
        })
        .into()
}

/// What is over a whole screen. `scale` is for how large it is.
pub(super) fn over(over: Option<Over>, screen: Rectangle, scale: f32) -> Vec<Piece> {
    let Some(over) = over else {
        return Vec::new();
    };
    let middle = screen.center();
    let place = |x: f32, y: f32, width: f32, height: f32| {
        [
            middle.x + (x - width / 2.0) * scale,
            middle.y + (y - height / 2.0) * scale,
            width * scale,
            height * scale,
        ]
    };
    let white = |alpha| Color::WHITE.scale_alpha(alpha);
    let dim = [screen.x, screen.y, screen.width, screen.height];
    let dim = Piece::new("dim", 0, dim, 8.0, color!(0x080a14, 0.72));
    let field = color!(0xf4f2ee);
    let mut pieces = vec![dim];
    match over {
        Over::Workspaces(types) => {
            for space in 0..COUNT {
                let x = (space as f32 - 1.0) * 76.0;
                let alpha = if space == 0 { 0.36 } else { 0.2 };
                let area = place(x, -8.0, 66.0, 42.0);
                let piece = Piece::new("space", space, area, 5.0 * scale, white(alpha));
                pieces.push(if space == 0 {
                    piece.outlined(color!(0x7fa9f5), 1.5)
                } else {
                    piece
                });
            }
            let words = if types {
                crate::fl!("common-mini-type-a")
            } else {
                crate::fl!("common-mini-workspaces")
            };
            let words_at = place(0.0, 30.0, 200.0, 11.0 / scale.max(0.6));
            pieces.push(Piece::words("typed", 0, words_at, &words, white(0.85)));
        }
        Over::Launcher => {
            let area = place(0.0, -24.0, 190.0, 26.0);
            pieces.push(Piece::new("field", 0, area, 13.0 * scale, field));
            for line in 0..2 {
                let area = place(0.0, 6.0 + 20.0 * line as f32, 190.0, 10.0);
                let alpha = 0.3 - 0.1 * line as f32;
                pieces.push(Piece::new("found", line, area, 5.0 * scale, white(alpha)));
            }
        }
        Over::Applications => {
            let area = place(0.0, -44.0, 120.0, 20.0);
            pieces.push(Piece::new("field", 0, area, 10.0 * scale, field));
            for app in 0..8 {
                let (x, y) = ((app % 4) as f32 - 1.5, (app / 4) as f32);
                let area = place(x * 38.0, y * 36.0 - 8.0, 24.0, 24.0);
                pieces.push(Piece::new("app", app, area, 6.0 * scale, white(0.4)));
            }
        }
    }
    pieces
        .into_iter()
        .map(|piece| piece.inside(screen))
        .collect()
}

/// The workspace after this one, or before it. None if there is no more.
pub fn step(from: usize, on: bool, wraps: bool) -> Option<usize> {
    match (from, on) {
        (0, false) => wraps.then_some(COUNT - 1),
        (from, false) => Some(from - 1),
        (from, true) if from + 1 < COUNT => Some(from + 1),
        _ => wraps.then_some(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stop_or_go_around() {
        assert_eq!(step(0, true, false), Some(1));
        assert_eq!(step(2, true, false), None);
        assert_eq!(step(2, true, true), Some(0));
        assert_eq!(step(0, false, false), None);
        assert_eq!(step(0, false, true), Some(2));
    }
}
