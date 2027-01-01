//! The displays as they are next to each other. They can be dragged, or moved with the arrow keys.

use std::{collections::HashMap, time::Instant};

use iced::{
    Alignment, Border, Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Renderer,
    Shadow, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        text::{self as letters, Renderer as _},
        widget::{Operation, Tree, tree},
    },
    alignment, border, keyboard,
    keyboard::key::Named,
    touch,
    widget::{column, container, text},
    window,
};

use crate::kit::Colors;
use crate::motion::{Motion, mix};
use crate::services::displays::{Display, settle};
use crate::widgets::lanes::{DRAG, Focus};
use crate::widgets::page::SMALL;

/// The room for all of them
pub const ROOM: Size = Size::new(500.0, 130.0);
/// A display is never drawn larger than this share of its size
const LARGEST: f32 = 0.065;
/// A window in the pixels that windows see, so it shows how big they look
const WINDOW: Size = Size::new(520.0, 320.0);
const RADIUS: f32 = 7.0;
/// The height of a name in a display
const NAME: f32 = 14.0;

/// What somebody does with a display
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Choose,
    /// Goes near here, in the pixels that windows see
    Drop(i32, i32),
    /// Goes to this side of the others
    Shift(Side),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}

/// One of the displays in the picture
pub struct Tile {
    /// The number in its corner. It may be that of several with the same picture.
    pub number: String,
    pub name: String,
    pub is_chosen: bool,
    pub display: Display,
}

type OnAct<'a, M> = Box<dyn Fn(&str, Act) -> M + 'a>;

pub struct Arrangement<'a, M> {
    tiles: Vec<Tile>,
    kit: Colors,
    on_act: OnAct<'a, M>,
}

/// How the places of displays become places in the picture
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fit {
    share: f32,
    from: Vector,
}

impl Fit {
    fn new(areas: &[Rectangle], room: Size) -> Self {
        let all = areas.iter().copied().reduce(|all, area| all.union(&area));
        let all = all.unwrap_or(Rectangle::with_size(Size::new(1.0, 1.0)));
        let share = ((room.width - 40.0) / all.width)
            .min((room.height - 8.0) / all.height)
            .min(LARGEST);
        let left = (room.width - all.width * share) / 2.0 - all.x * share;
        let top = (room.height - all.height * share) / 2.0 - all.y * share;
        Self {
            share,
            from: Vector::new(left, top),
        }
    }

    fn place(self, area: Rectangle) -> Rectangle {
        // The line of light between two displays
        let gap = 1.0;
        Rectangle {
            x: self.from.x + area.x * self.share + gap,
            y: self.from.y + area.y * self.share + gap,
            width: (area.width * self.share - 2.0 * gap).max(1.0),
            height: (area.height * self.share - 2.0 * gap).max(1.0),
        }
    }

    fn back(self, at: Point) -> (i32, i32) {
        let x = (at.x - 1.0 - self.from.x) / self.share;
        let y = (at.y - 1.0 - self.from.y) / self.share;
        (x.round() as i32, y.round() as i32)
    }
}

#[derive(Default)]
struct State {
    fit: Option<Fit>,
    width: f32,
    /// Where each one is in the picture, and where it comes from
    spots: HashMap<String, (Rectangle, Rectangle)>,
    moved: Option<Motion>,
    now: Option<Instant>,
    focus: HashMap<String, Focus>,
    held: Option<Held>,
    pointed: Option<String>,
}

struct Held {
    id: String,
    start: Point,
    at: Point,
    /// The pointer on the tile
    grip: Vector,
    is_dragged: bool,
}

impl State {
    /// Where one shows at this moment
    fn shown(&self, id: &str) -> Option<Rectangle> {
        let (from, to) = self.spots.get(id)?;
        let way = match (self.moved, self.now) {
            (Some(moved), Some(now)) => moved.at(now),
            _ => 1.0,
        };
        Some(Rectangle {
            x: mix(from.x, to.x, way),
            y: mix(from.y, to.y, way),
            width: mix(from.width, to.width, way),
            height: mix(from.height, to.height, way),
        })
    }

    fn is_moving(&self) -> bool {
        let both = self.moved.zip(self.now);
        both.is_some_and(|(moved, now)| moved.is_moving(now))
    }

    fn go(&mut self) {
        let now = Instant::now();
        let mut moved = Motion::new(0.0, 250);
        moved.go(1.0, now);
        self.moved = Some(moved);
        self.now = Some(now);
    }

    /// Notes where they go now. Those that are elsewhere are on their way.
    fn settle(&mut self, places: Vec<(String, Rectangle)>, width: f32) {
        let has_same = |(id, place): &(String, Rectangle)| {
            self.spots.get(id).is_some_and(|(_, to)| to == place)
        };
        if places.len() == self.spots.len() && places.iter().all(has_same) {
            return;
        }
        let glides = self.width == width && !self.spots.is_empty();
        let spots = places.into_iter().map(|(id, place)| {
            let from = self.shown(&id).filter(|_| glides).unwrap_or(place);
            (id, (from, place))
        });
        self.spots = spots.collect();
        self.width = width;
        if glides {
            self.go();
        }
    }
}

impl<M> Arrangement<'_, M> {
    fn can_move(&self) -> bool {
        self.tiles.len() > 1
    }

    fn tile_at(&self, state: &State, layout: Layout<'_>, at: Option<Point>) -> Option<&Tile> {
        let at = at? - (layout.position() - Point::ORIGIN);
        let is_there = |tile: &&Tile| {
            let area = state.shown(&tile.display.id);
            area.is_some_and(|area| area.contains(at))
        };
        self.tiles.iter().find(is_there)
    }

    /// Where the one that is held is now, from the corner of the picture. It stays inside.
    fn held_at(&self, state: &State, layout: Layout<'_>) -> Option<(Rectangle, Fit)> {
        let held = state.held.as_ref().filter(|held| held.is_dragged)?;
        let (_, place) = state.spots.get(&held.id)?;
        let bounds = layout.bounds();
        let at = held.at - held.grip - (bounds.position() - Point::ORIGIN);
        let area = Rectangle {
            x: at.x.clamp(0.0, (bounds.width - place.width).max(0.0)),
            y: at.y.clamp(0.0, (bounds.height - place.height).max(0.0)),
            ..*place
        };
        Some((area, state.fit?))
    }

    /// Where it would go from there
    fn landing(&self, id: &str, at: Point, fit: Fit) -> Option<Rectangle> {
        let displays = self.tiles.iter().map(|tile| tile.display.clone());
        let mut displays: Vec<_> = displays.collect();
        let of = |displays: &[Display], other: bool| {
            let mut all = displays.iter();
            all.find(|it| (it.id != id) == other).map(Display::area)
        };
        let before = of(&displays, true)?;
        displays.iter_mut().find(|it| it.id == id)?.position = fit.back(at);
        settle(&mut displays, id, None);
        // All of them may start elsewhere then
        let start = before.position() - of(&displays, true)?.position();
        Some(fit.place(of(&displays, false)? + start))
    }

    fn draw_tile(&self, renderer: &mut Renderer, tile: &Tile, area: Rectangle, state: &State) {
        let kit = self.kit;
        let id = &tile.display.id;
        let is_marked = state.focus.get(id).is_some_and(|focus| focus.shows);
        let is_held = state
            .held
            .as_ref()
            .is_some_and(|it| it.is_dragged && it.id == *id);
        let background = if tile.is_chosen { kit.tint } else { kit.off };
        let line = if is_marked {
            kit.text
        } else if tile.is_chosen {
            kit.accent
        } else if state.pointed.as_ref() == Some(id) {
            kit.dots
        } else {
            kit.line
        };
        let shadow = if is_held {
            Shadow {
                color: kit.shadow,
                offset: Vector::new(0.0, 4.0),
                blur_radius: 12.0,
            }
        } else {
            Shadow::default()
        };
        let quad = Quad {
            bounds: area,
            border: Border {
                color: line,
                width: 2.0,
                radius: RADIUS.into(),
            },
            shadow,
            snap: false,
        };
        if is_held {
            // What it goes over doesn't show through
            let surface = Color {
                a: 1.0,
                ..kit.surface
            };
            renderer.fill_quad(quad, surface);
        }
        renderer.fill_quad(quad, background);

        let share = area.width / tile.display.area().width.max(1.0);
        let size = WINDOW * share;
        // The window is above the name, and the name only shows where there is room for both
        let is_high = area.height >= size.height + NAME + 12.0;
        let above = Rectangle {
            height: area.height - if is_high { NAME } else { 0.0 },
            ..area
        };
        if size.width < area.width - 12.0 && size.height < above.height - 8.0 {
            self.draw_window(renderer, above, size);
        }
        let mut write = |words: &str, size: f32, font: Font, at: Point, center: bool, color| {
            let words = letters::Text {
                content: words.to_owned(),
                bounds: Size::new(area.width, size * 1.4),
                size: Pixels(size),
                line_height: letters::LineHeight::default(),
                font,
                align_x: if center {
                    letters::Alignment::Center
                } else {
                    letters::Alignment::Left
                },
                align_y: alignment::Vertical::Top,
                shaping: letters::Shaping::Advanced,
                wrapping: letters::Wrapping::None,
            };
            renderer.fill_text(words, at, color, area);
        };
        let corner = area.position() + Vector::new(7.0, 5.0);
        write(&tile.number, 11.0, kit.strong(), corner, false, kit.text);
        if is_high {
            let name = kit.fit(&tile.name, 10.0, area.width - 10.0);
            let at = Point::new(area.center_x(), area.y + area.height - 18.0);
            write(&name, 10.0, kit.font, at, true, kit.quiet);
        }
    }

    /// A small window in the middle, with its title and three buttons
    fn draw_window(&self, renderer: &mut Renderer, area: Rectangle, size: Size) {
        let kit = self.kit;
        let corner = area.center() - Vector::new(size.width / 2.0, size.height / 2.0);
        let mut shape = |bounds: Rectangle, radius: f32, line: f32, fill: Color| {
            let quad = Quad {
                bounds,
                border: border::rounded(radius).color(kit.dots).width(line),
                snap: false,
                ..Quad::default()
            };
            renderer.fill_quad(quad, fill);
        };
        let surface = Color {
            a: 1.0,
            ..kit.surface
        };
        shape(Rectangle::new(corner, size), 3.0, 1.0, surface);
        let bar = (size.height * 0.3).min(6.0);
        let line = Rectangle::new(corner + Vector::new(0.0, bar), Size::new(size.width, 1.0));
        shape(line, 0.0, 0.0, kit.dots);
        for index in 0..3 {
            let x = size.width - 5.0 - 4.0 * index as f32;
            let at = corner + Vector::new(x, (bar - 1.0) / 2.0);
            shape(Rectangle::new(at, Size::new(2.0, 2.0)), 1.0, 0.0, kit.dots);
        }
    }
}

impl<M> Widget<M, Theme, Renderer> for Arrangement<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(ROOM.height))
    }

    fn layout(&mut self, tree: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let size = Size::new(limits.max().width.min(ROOM.width), ROOM.height);
        let state = tree.state.downcast_mut::<State>();
        // While one is held, the others stay where they are
        if !state.held.as_ref().is_some_and(|held| held.is_dragged) {
            let areas: Vec<_> = self.tiles.iter().map(|tile| tile.display.area()).collect();
            let fit = Fit::new(&areas, size);
            let ids = self.tiles.iter().map(|tile| tile.display.id.clone());
            let places = ids.zip(areas.into_iter().map(|area| fit.place(area)));
            state.settle(places.collect(), size.width);
            state.fit = Some(fit);
        }
        layout::Node::new(size)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_mut::<State>();
        for tile in &self.tiles {
            let focus = state.focus.entry(tile.display.id.clone()).or_default();
            operation.focusable(None, layout.bounds(), focus);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let here = cursor.position().filter(|at| viewport.contains(*at));
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = Some(*now);
                if state.is_moving() {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                state.focus.clear();
                if let (Some(tile), Some(at)) = (self.tile_at(state, layout, here), here)
                    && let Some(area) = state.shown(&tile.display.id)
                    && !shell.is_event_captured()
                {
                    let id = tile.display.id.clone();
                    let focus = Focus {
                        is_focused: true,
                        shows: false,
                    };
                    state.focus.insert(id.clone(), focus);
                    let corner = area.position() + (layout.position() - Point::ORIGIN);
                    state.held = Some(Held {
                        id,
                        start: at,
                        at,
                        grip: at - corner,
                        is_dragged: false,
                    });
                    shell.capture_event();
                }
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                let dragged = self.held_at(state, layout);
                let Some(held) = state.held.take() else {
                    return;
                };
                if let Some((area, fit)) = dragged {
                    // It goes on from the pointer
                    let places = state.spots.iter_mut();
                    for (id, (from, to)) in places {
                        *from = if *id == held.id { area } else { *to };
                    }
                    state.go();
                    let (x, y) = fit.back(area.position());
                    shell.publish((self.on_act)(&held.id, Act::Drop(x, y)));
                } else {
                    shell.publish((self.on_act)(&held.id, Act::Choose));
                }
                shell.capture_event();
                shell.invalidate_layout();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => {
                let can_move = self.can_move();
                if let (Some(held), Some(at)) = (&mut state.held, cursor.position()) {
                    held.at = at;
                    held.is_dragged |= can_move && held.start.distance(at) >= DRAG;
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) => {
                let mut focused = state.focus.iter().filter(|(_, focus)| focus.is_focused);
                let Some((id, _)) = focused.next() else {
                    return;
                };
                if shell.is_event_captured() || state.held.is_some() {
                    return;
                }
                let side = match key {
                    keyboard::Key::Named(Named::ArrowLeft) => Some(Side::Left),
                    keyboard::Key::Named(Named::ArrowRight) => Some(Side::Right),
                    keyboard::Key::Named(Named::ArrowUp) => Some(Side::Above),
                    keyboard::Key::Named(Named::ArrowDown) => Some(Side::Below),
                    keyboard::Key::Named(Named::Enter | Named::Space) => None,
                    _ => return,
                };
                if side.is_some() && !self.can_move() {
                    return;
                }
                let act = side.map_or(Act::Choose, Act::Shift);
                shell.publish((self.on_act)(id, act));
                shell.capture_event();
            }
            _ => {}
        }
        let pointed = self.tile_at(state, layout, here);
        let pointed = pointed.map(|tile| tile.display.id.clone());
        if pointed != state.pointed {
            state.pointed = pointed;
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.held.as_ref().is_some_and(|held| held.is_dragged) {
            mouse::Interaction::Grabbing
        } else if self.tile_at(state, layout, cursor.position()).is_none() {
            mouse::Interaction::default()
        } else if self.can_move() {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::Pointer
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let origin = layout.position() - Point::ORIGIN;
        let held = self.held_at(state, layout);
        let held_id = state.held.as_ref().map(|held| held.id.as_str());
        for tile in &self.tiles {
            let id = tile.display.id.as_str();
            if held.is_some() && held_id == Some(id) {
                continue;
            }
            if let Some(area) = state.shown(id) {
                self.draw_tile(renderer, tile, area + origin, state);
            }
        }
        let (Some((area, fit)), Some(id)) = (held, held_id) else {
            return;
        };
        // It may end outside of the picture, but not on top of the sidebar
        let around = layout.bounds().expand(20.0);
        renderer.with_layer(around, |renderer| {
            if let Some(landing) = self.landing(id, area.position(), fit) {
                let quad = Quad {
                    bounds: landing + origin,
                    border: border::rounded(RADIUS).color(self.kit.accent).width(1.0),
                    snap: false,
                    ..Quad::default()
                };
                renderer.fill_quad(quad, self.kit.accent.scale_alpha(0.15));
            }
        });
        renderer.with_layer(*viewport, |renderer| {
            if let Some(tile) = self.tiles.iter().find(|tile| tile.display.id == id) {
                self.draw_tile(renderer, tile, area + origin, state);
            }
        });
    }
}

impl<'a, M: 'a> From<Arrangement<'a, M>> for Element<'a, M> {
    fn from(arrangement: Arrangement<'a, M>) -> Self {
        Element::new(arrangement)
    }
}

impl Colors {
    /// The displays above their settings
    pub fn displays<'a, M: 'a>(
        self,
        tiles: Vec<Tile>,
        caption: String,
        width: f32,
        on_act: impl Fn(&str, Act) -> M + 'a,
    ) -> Element<'a, M> {
        let arrangement = Arrangement {
            tiles,
            kit: self,
            on_act: Box::new(on_act),
        };
        let picture = column![
            container(arrangement).center_x(Length::Fill),
            self.words(caption, SMALL, self.quiet)
        ]
        .spacing(8)
        .align_x(Alignment::Center);
        self.above((picture, ROOM.height + 26.0), width)
    }

    /// A number that is seen from far away. `shown` fades it in.
    pub fn large_number<'a, M: 'a>(self, number: &'a str, shown: f32) -> Element<'a, M> {
        let number = text(number)
            .size(if number.contains('·') { 72 } else { 128 })
            .font(self.strong())
            .color(self.text.scale_alpha(shown));
        let radius = self.window_radius + 14.0;
        let background = self.glass_surface().scale_alpha(shown);
        let border_color = self.border_over(self.glass_surface()).scale_alpha(shown);
        let card = container(number)
            .center(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(background.into()),
                border: border::rounded(radius).color(border_color).width(1),
                ..container::Style::default()
            });
        crate::widgets::blur::BlurFrame::new(card, radius, self.is_glass() && shown > 0.05).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_go_there_and_back() {
        let area = |x: f32, y: f32, width: f32, height: f32| Rectangle {
            x,
            y,
            width,
            height,
        };
        let areas = [
            area(0.0, 437.0, 1504.0, 1003.0),
            area(1504.0, 0.0, 2560.0, 1440.0),
        ];
        let fit = Fit::new(&areas, ROOM);
        let places = areas.map(|area| fit.place(area));
        // In the middle, with a little room between them
        assert!((places[0].x + places[1].x + places[1].width - ROOM.width).abs() < 0.1);
        assert!((places[1].x - places[0].x - places[0].width - 2.0).abs() < 0.01);
        assert_eq!(fit.back(places[1].position()), (1504, 0));
        assert_eq!(fit.back(places[0].position()), (0, 437));
    }
}
