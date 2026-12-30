//! The desktop in miniature, to show what a setting does before it is felt.

pub mod spaces;
pub mod windows;

use iced::{
    Color, Element, Length, Point, Rectangle, Size, Vector, alignment::Horizontal, color,
    mouse::Interaction, widget::column,
};

use crate::kit::Colors;
use crate::widgets::page::SMALL;
use crate::widgets::stage::{Piece, Pointer, Stage};
use bluecosm_core::desktop::dock::{
    APP_TRAY, Background, Dock, Edge, Output, Segment, Size as DockSize,
};
use bluecosm_core::desktop::panel;

/// The wallpaper, which is the same in light and dark
const WALL: Color = color!(0x232d55);
const GRAY: Color = color!(0x8b8984);
/// Icons of apps
const APPS: [Color; 6] = [
    color!(0xe0a040),
    color!(0x5b92f0),
    color!(0x4fb08a),
    color!(0xe0607a),
    color!(0x9a7be0),
    color!(0x565c68),
];
/// The room for the panel
const PANEL: f32 = 13.0;
/// Between two screens, and under each for its name
const BETWEEN: f32 = 18.0;
const LABEL: f32 = 20.0;
/// How close to the edge the pointer brings a hidden dock back
const REACH: f32 = 9.0;
/// More screens than this don't fit
const MOST: usize = 3;

/// A screen in a picture
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub id: String,
    pub name: String,
    /// Its width divided by its height
    pub shape: f32,
    pub is_built_in: bool,
}

impl Screen {
    fn size(&self, [small, large]: [f32; 2]) -> Size {
        let height = if self.is_built_in { small } else { large };
        // Very wide ones are less high instead
        let width = (height * self.shape).min(height * 1.9).max(height * 0.5);
        Size::new(width.round(), (width / self.shape).min(height).round())
    }
}

/// Where the screens are in the picture, which stand on one line, and how large it is
fn places(screens: &[Screen], heights: [f32; 2]) -> (Vec<Rectangle>, Size) {
    let sizes = screens.iter().take(MOST).map(|it| it.size(heights));
    let sizes: Vec<_> = sizes.collect();
    let height = sizes.iter().map(|size| size.height).fold(0.0, f32::max);
    let mut x = 0.0;
    let places = sizes.into_iter().map(|size| {
        let at = Point::new(x, height - size.height);
        x += size.width + BETWEEN;
        Rectangle::new(at, size)
    });
    let places: Vec<_> = places.collect();
    (places, Size::new((x - BETWEEN).max(1.0), height + LABEL))
}

const DOCK_HEIGHTS: [f32; 2] = [116.0, 142.0];

/// How the dock is in the pictures of all screens
pub struct DockPicture<'a> {
    /// None if it is off
    pub dock: Option<&'a Dock>,
    pub screens: &'a [Screen],
    pub panel: panel::Edge,
    /// How many apps are pinned
    pub pinned: usize,
    /// The screen where the pointer has brought the dock back
    pub peek: Option<usize>,
}

/// The dock on one screen
struct Spot {
    area: Rectangle,
    /// How round it is
    radius: f32,
    icons: Vec<(Rectangle, Color)>,
    unit: f32,
}

impl DockPicture<'_> {
    /// The room between the panel and the other edge
    fn free(&self, screen: Rectangle) -> Rectangle {
        let y = match self.panel {
            panel::Edge::Top => screen.y + PANEL,
            panel::Edge::Bottom => screen.y,
        };
        Rectangle {
            y,
            height: screen.height - PANEL,
            ..screen
        }
    }

    fn spot(&self, dock: &Dock, screen: Rectangle) -> Spot {
        let free = self.free(screen);
        let is_side = dock.anchor.is_side();
        let room = if is_side { free.height } else { free.width };
        let gap = if dock.anchor_gap { 3.0 } else { 0.0 };
        let segments = Segment::ALL.map(|segment| {
            let applets = dock.at(segment).iter();
            let icons = applets.flat_map(|applet| {
                let is_tray = applet == APP_TRAY;
                let count = if is_tray { self.pinned.clamp(1, 8) } else { 1 };
                (0..count).map(move |index| {
                    if is_tray {
                        APPS[index % APPS.len()]
                    } else {
                        GRAY
                    }
                })
            });
            icons.collect::<Vec<_>>()
        });
        let unit = match dock.size {
            DockSize::Custom(size) => (size as f32 / 8.0).clamp(5.0, 16.0),
            size => 6.0 + 2.0 * size.step() as f32,
        };
        // The size of an icon, the room between two of them and between two segments, and around all
        let mut sizes = [unit, 3.0, 7.0, 3.0];
        let used = segments.iter().filter(|icons| !icons.is_empty()).count() as f32;
        let count = segments.iter().map(Vec::len).sum::<usize>() as f32;
        let whole = |[unit, small, large, pad]: [f32; 4]| {
            count * unit
                + (count - used).max(0.0) * small
                + (used - 1.0).max(0.0) * large
                + 2.0 * pad
        };
        let most = room - 2.0 * gap - 6.0;
        // It gets smaller before it gets longer than the screen
        if whole(sizes) > most {
            let share = most / whole(sizes);
            sizes = sizes.map(|size| size * share);
        }
        let [unit, small, large, pad] = sizes;
        let thick = unit + 2.0 * pad;
        let long = |icons: &Vec<_>| (icons.len() as f32 * (unit + small) - small).max(0.0);
        let length = if dock.expand_to_edges {
            room - 2.0 * gap
        } else {
            whole(sizes).max(thick)
        };
        let start = (room - length) / 2.0;
        let area = match dock.anchor {
            Edge::Left => [free.x + gap, free.y + start, thick, length],
            Edge::Right => {
                let x = free.x + free.width - thick - gap;
                [x, free.y + start, thick, length]
            }
            Edge::Top => [free.x + start, free.y + gap, length, thick],
            Edge::Bottom => {
                let y = free.y + free.height - thick - gap;
                [free.x + start, y, length, thick]
            }
        };
        let [x, y, width, height] = area;

        let mut icons = Vec::new();
        let mut along = pad;
        for (segment, colors) in Segment::ALL.into_iter().zip(&segments) {
            let at = match segment {
                _ if !dock.expand_to_edges => along,
                Segment::Start => pad,
                Segment::Center => (length - long(colors)) / 2.0,
                Segment::End => length - pad - long(colors),
            };
            for (index, color) in colors.iter().enumerate() {
                let at = at + index as f32 * (unit + small);
                let (left, top) = if is_side { (pad, at) } else { (at, pad) };
                let corner = Point::new(x + left, y + top);
                icons.push((Rectangle::new(corner, Size::new(unit, unit)), *color));
            }
            if !colors.is_empty() {
                along += long(colors) + large;
            }
        }
        let radius = if dock.anchor_gap {
            (thick / 2.0).min(8.0)
        } else if dock.expand_to_edges {
            0.0
        } else {
            4.0
        };
        Spot {
            area: Rectangle::new(Point::new(x, y), Size::new(width, height)),
            radius,
            icons,
            unit,
        }
    }

    /// A strip along the edge that the dock is at
    fn strip(&self, dock: &Dock, screen: Rectangle, thick: f32, inset: f32) -> Rectangle {
        let free = self.free(screen);
        let Rectangle {
            x,
            y,
            width,
            height,
        } = free;
        let far = thick + inset;
        let (x, y, width, height) = match dock.anchor {
            Edge::Left => (x + inset, y + height * 0.25, thick, height * 0.5),
            Edge::Right => (x + width - far, y + height * 0.25, thick, height * 0.5),
            Edge::Top => (x + width * 0.3, y + inset, width * 0.4, thick),
            Edge::Bottom => (x + width * 0.3, y + height - far, width * 0.4, thick),
        };
        Rectangle {
            x,
            y,
            width,
            height,
        }
    }

    /// The dock, on a screen that has it
    fn dock_on(&self, index: usize) -> Option<&Dock> {
        let screen = self.screens.get(index)?;
        self.dock.filter(|dock| match &dock.output {
            Output::All => true,
            // It goes to one of them
            Output::Active => index == 0,
            Output::Name(name) => *name == screen.id,
        })
    }

    /// Where the dock is back once the pointer is here
    pub fn peek_at(&self, at: Point) -> Option<usize> {
        let (places, _) = places(self.screens, DOCK_HEIGHTS);
        let index = places.iter().position(|screen| screen.contains(at))?;
        let dock = self.dock_on(index).filter(|dock| dock.hides())?;
        let is_at_edge = self.strip(dock, places[index], REACH, 0.0).contains(at);
        // It stays for as long as the pointer is on it
        let is_on = self.peek == Some(index) && {
            let area = self.spot(dock, places[index]).area;
            area.expand(4.0).contains(at)
        };
        (is_at_edge || is_on).then_some(index)
    }

    fn caption(&self) -> &'static str {
        match self.dock {
            None => "The dock is off",
            Some(dock) if dock.hides() => {
                "A window covers it, so it hides. Point at the thin line to bring it back."
            }
            Some(_) => "The dock, as it will look",
        }
    }

    pub fn view<'a, M: 'a>(
        &self,
        kit: Colors,
        width: f32,
        on_pointer: impl Fn(Pointer) -> M + 'a,
    ) -> Element<'a, M> {
        let (places, size) = places(self.screens, DOCK_HEIGHTS);
        let mut pieces = Vec::new();
        let mut hands = Vec::new();
        for (index, (place, screen)) in places.iter().zip(self.screens).enumerate() {
            pieces.extend(self.screen(kit, index, *place));
            let below = [place.x, size.height - 15.0, place.width, SMALL];
            pieces.push(Piece::words("name", index, below, &screen.name, kit.quiet));
            if let Some(dock) = self.dock_on(index).filter(|dock| dock.hides()) {
                hands.push((self.strip(dock, *place, REACH, 0.0), Interaction::Pointer));
            }
        }
        let stage = Stage::new(size, pieces, kit.fonts());
        let stage = stage.on_pointer(on_pointer).hands(hands);
        kit.captioned((stage, size), self.caption(), width)
    }

    fn screen(&self, kit: Colors, index: usize, screen: Rectangle) -> Vec<Piece> {
        let dock = self.dock_on(index);
        let free = self.free(screen);
        let hides = dock.is_some_and(Dock::hides);
        let mut pieces = wall(index, screen);

        // Three islands
        let y = match self.panel {
            panel::Edge::Top => screen.y + 4.0,
            panel::Edge::Bottom => screen.y + screen.height - 10.0,
        };
        let middle = screen.center_x() - 13.0;
        let right = screen.x + screen.width - 35.0;
        for (at, (x, width, color)) in [
            (screen.x + 5.0, 30.0, GRAY),
            (middle, 26.0, color!(0x0d0d0f)),
            (right, 30.0, GRAY),
        ]
        .into_iter()
        .enumerate()
        {
            let island = Piece::new("island", index * 3 + at, [x, y, width, 6.0], 3.0, color);
            pieces.push(island.inside(screen));
        }

        let window = if hides {
            free
        } else {
            Rectangle {
                x: free.x + (screen.width * 0.2).round(),
                y: free.y + (free.height * 0.15).round(),
                width: (screen.width * 0.52).round(),
                height: (free.height * 0.5).round(),
            }
        };
        pieces.extend(window_pieces(kit, "window", index, window, screen));

        // The line at the edge, where the pointer brings the dock back
        let ink = if hides && self.peek != Some(index) {
            kit.quiet
        } else {
            kit.quiet.scale_alpha(0.0)
        };
        // One that is off keeps its place in the picture, to come back from
        let off = Dock::default();
        let shown = self.dock.unwrap_or(&off);
        let line = self.strip(shown, screen, 3.0, 1.0);
        let line = [line.x, line.y, line.width, line.height];
        let line = Piece::new("line", index, line, 1.5, ink);
        pieces.push(line.inside(screen));

        let spot = self.spot(shown, screen);
        let is_away = dock.is_none() || (hides && self.peek != Some(index));
        let far = if shown.anchor.is_side() {
            spot.area.width
        } else {
            spot.area.height
        } + 4.0;
        let by = match shown.anchor {
            _ if !is_away => Vector::ZERO,
            Edge::Left => Vector::new(-far, 0.0),
            Edge::Right => Vector::new(far, 0.0),
            Edge::Top => Vector::new(0.0, -far),
            Edge::Bottom => Vector::new(0.0, far),
        };
        let alpha = if is_away { 0.0 } else { 1.0 };
        let background = match shown.background {
            Background::ThemeDefault => Color {
                a: 1.0,
                ..kit.surface
            },
            Background::Light => color!(0xeceae5),
            Background::Dark => color!(0x101012),
            Background::Color([red, green, blue]) => Color::from_rgb(red, green, blue),
        };
        let Rectangle {
            x,
            y,
            width,
            height,
        } = spot.area + by;
        let fill = background.scale_alpha(alpha * shown.opacity);
        let dock = Piece::new("dock", index, [x, y, width, height], spot.radius, fill);
        let dock = dock.outlined(kit.dots.scale_alpha(alpha), 1.0);
        pieces.push(dock.inside(free));
        let radius = (spot.unit / 3.0).round();
        for (at, (area, color)) in spot.icons.into_iter().enumerate() {
            let Rectangle {
                x,
                y,
                width,
                height,
            } = area + by;
            let area = [x, y, width, height];
            let icon = Piece::new(
                "icon",
                index * 100 + at,
                area,
                radius,
                color.scale_alpha(alpha),
            );
            pieces.push(icon.inside(free));
        }
        pieces
    }
}

fn wall(index: usize, screen: Rectangle) -> Vec<Piece> {
    let area = [screen.x, screen.y, screen.width, screen.height];
    vec![Piece::new("wall", index, area, 8.0, WALL)]
}

/// A window with a line under its title
fn window_pieces(
    kit: Colors,
    name: &'static str,
    index: usize,
    window: Rectangle,
    clip: Rectangle,
) -> [Piece; 2] {
    let surface = Color {
        a: 1.0,
        ..kit.surface
    };
    let area = [window.x, window.y, window.width, window.height];
    let line = [window.x, window.y + 8.0, window.width, 1.0];
    [
        Piece::new(name, 2 * index, area, 5.0, surface)
            .outlined(kit.dots, 1.0)
            .inside(clip),
        Piece::new(name, 2 * index + 1, line, 0.0, kit.dots).inside(clip),
    ]
}

impl Colors {
    /// A picture above a page, with a few words about it
    fn captioned<'a, M: 'a>(
        self,
        (stage, size): (Stage<'a, M>, Size),
        caption: &'a str,
        width: f32,
    ) -> Element<'a, M> {
        let caption = iced::widget::text(caption)
            .size(SMALL)
            .font(self.font)
            .color(self.quiet)
            .align_x(Horizontal::Center);
        let content = column![stage, caption]
            .spacing(6)
            .width(Length::Fill)
            .align_x(Horizontal::Center);
        // With less room the stage gets smaller
        let share = (width / size.width).min(1.0);
        self.above((content, size.height * share + 24.0), width)
    }

    fn fonts(self) -> [iced::Font; 2] {
        [self.font, self.strong()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens() -> Vec<Screen> {
        let screen = |id: &str, shape, is_built_in| Screen {
            id: id.to_owned(),
            name: id.to_owned(),
            shape,
            is_built_in,
        };
        vec![
            screen("eDP-1", 1.5, true),
            screen("DP-2", 16.0 / 9.0, false),
        ]
    }

    #[test]
    fn the_dock_stays_on_its_screen() {
        let screens = screens();
        let (places, _) = places(&screens, DOCK_HEIGHTS);
        let mut dock = Dock {
            plugins_wings: Some((vec!["a".into(); 9], vec!["b".into(); 9])),
            ..Dock::default()
        };
        for anchor in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            for size in DockSize::ALL {
                for expand in [false, true] {
                    dock.anchor = anchor;
                    dock.set_size(size);
                    dock.expand_to_edges = expand;
                    let picture = DockPicture {
                        dock: Some(&dock),
                        screens: &screens,
                        panel: panel::Edge::Top,
                        pinned: 5,
                        peek: None,
                    };
                    for screen in &places {
                        let spot = picture.spot(&dock, *screen);
                        let free = picture.free(*screen).expand(0.01);
                        let area = spot.area.expand(0.01);
                        assert!(spot.area.is_within(&free), "{anchor:?} {size:?} {expand}");
                        assert!(spot.icons.iter().all(|(icon, _)| icon.is_within(&area)));
                    }
                }
            }
        }
    }

    #[test]
    fn a_hidden_dock_comes_back_at_the_edge() {
        let screens = screens();
        let (places, _) = places(&screens, DOCK_HEIGHTS);
        let mut dock = Dock::default();
        let edge = Point::new(places[1].center_x(), places[1].y + places[1].height - 2.0);
        let above = edge - Vector::new(0.0, 14.0);
        let peek = |dock: &Dock, peek, at| {
            let picture = DockPicture {
                dock: Some(dock),
                screens: &screens,
                panel: panel::Edge::Top,
                pinned: 3,
                peek,
            };
            picture.peek_at(at)
        };
        assert_eq!(peek(&dock, None, edge), None);
        dock.set_hides(true);
        assert_eq!(peek(&dock, None, edge), Some(1));
        assert_eq!(peek(&dock, None, above), None);
        assert_eq!(peek(&dock, Some(1), above), Some(1));
        dock.output = Output::Name("eDP-1".to_owned());
        assert_eq!(peek(&dock, None, edge), None);
    }
}
