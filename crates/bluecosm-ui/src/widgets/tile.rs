//! A setting in the quick menu, in two halves: the icon switches it, and its name opens what belongs to
//! it. Under the pointer each half says what a click does. A setting without a list is in one piece.
//!
//! What the pointer does stays in here, so moving it over a menu sends no messages.

use crate::kit::IconExt as _;
use std::time::Instant;

use iced::{
    Color, Element, Event, Length, Pixels, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse,
        renderer::{Quad, Style},
        svg::{self, Renderer as _, Svg},
        text::{self, Renderer as _, Text},
        widget::{Tree, tree},
    },
    alignment,
    border::{self, Radius},
    touch, window,
};

use crate::kit::{Colors, Icon};
use crate::motion::{Motion, mix};
use crate::widgets::switch::between;

pub const HEIGHT: f32 = 44.0;
/// The half with the icon, and the gap to the other one
const SWITCH: f32 = 42.0;
const GAP: f32 = 2.0;
const ICON: f32 = 20.0;
/// The corners. A setting that is off is a pill. One that is on is a leaf: two corners opposite each
/// other are round, and the other two sharp.
const ROUND: f32 = HEIGHT / 2.0;
const SHARP: f32 = 4.0;
/// Beside the name
const INSET: f32 = 9.0;
const NAME: f32 = 12.5;
const STATUS: f32 = 11.5;
/// How long something takes to fade into something else, in milliseconds
const FADE: u64 = 150;
/// How long the pill takes to turn into the leaf
const TURN: u64 = 280;
/// The minus on a setting that can be taken away
const MINUS: f32 = 18.0;

pub struct Tile<M> {
    pub kit: Colors,
    /// What it shows now, and after a click
    pub icons: [Icon; 2],
    pub is_on: bool,
    pub name: String,
    pub status: String,
    /// What a click on the icon does, in words
    pub result: String,
    pub switch: M,
    pub list: Option<List<M>>,
    /// Whether a click takes it away
    pub removes: bool,
}

/// What the other half opens
pub struct List<M> {
    /// What is in it, in words
    pub holds: String,
    pub is_open: bool,
    pub show: M,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Half {
    Icon,
    Name,
}

struct State {
    pointed: Option<Half>,
    pressed: Option<Half>,
    /// Clicked, and the pointer hasn't left since. It shows what it is then, not what comes next.
    is_done: bool,
    /// How far each half shows what a click does
    hints: [Motion; 2],
    on: Motion,
    /// How far it is a leaf. Pointing at it doesn't change that.
    leaf: Motion,
    now: Instant,
}

impl State {
    fn is_moving(&self, now: Instant) -> bool {
        let [icon, name] = self.hints;
        let motions = [icon, name, self.on, self.leaf];
        motions.iter().any(|it| it.is_moving(now))
    }
}

/// The colours that only tiles use, between those of the kit
struct Paint {
    fill: Color,
    fill_pointed: Color,
    tint: Color,
    tint_pointed: Color,
    ink: Color,
    /// For what a click does. Off and on, since the accent colour is hard to read on some fills.
    hints: [Color; 2],
}

/// The colour itself, or as much closer to `ink` as it takes to be read on this
fn legible(color: Color, on: Color, ink: Color) -> Color {
    /// What the web's guidelines ask for small words
    const CONTRAST: f32 = 4.5;
    let steps = (0..=20).map(|step| between(color, ink, step as f32 / 20.0));
    let mut readable = steps.filter(|color| color.relative_contrast(on) >= CONTRAST);
    readable.next().unwrap_or(ink)
}

impl Paint {
    fn new(kit: Colors) -> Self {
        let fill_pointed = between(kit.off, kit.text, 0.06);
        let tint_pointed = between(kit.tint, kit.accent, 0.12);
        let hint = |on| legible(kit.accent, on, kit.text);
        Self {
            fill: kit.off,
            fill_pointed,
            tint: kit.tint,
            tint_pointed,
            ink: kit.on_accent(),
            hints: [fill_pointed, tint_pointed].map(hint),
        }
    }
}

/// The corners of a whole tile on its way from the pill to the leaf
fn corners(leaf: f32) -> Radius {
    let turning = mix(ROUND, SHARP, leaf);
    Radius::new(ROUND).top_right(turning).bottom_left(turning)
}

impl<M> Tile<M> {
    /// The half at this place, and its area
    fn half(&self, bounds: Rectangle, half: Half) -> Rectangle {
        let width = if self.list.is_some() {
            SWITCH
        } else {
            bounds.width
        };
        match half {
            Half::Icon => Rectangle { width, ..bounds },
            Half::Name => Rectangle {
                x: bounds.x + SWITCH + GAP,
                width: (bounds.width - SWITCH - GAP).max(0.0),
                ..bounds
            },
        }
    }

    fn half_at(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Half> {
        let at = cursor.position_in(bounds)?;
        let is_name = self.list.is_some() && at.x > SWITCH;
        Some(if is_name { Half::Name } else { Half::Icon })
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for Tile<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            pointed: None,
            pressed: None,
            is_done: false,
            hints: [Motion::new(0.0, FADE); 2],
            on: Motion::new(f32::from(u8::from(self.is_on)), FADE),
            leaf: Motion::new(f32::from(u8::from(self.is_on)), TURN),
            now: Instant::now(),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, HEIGHT)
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
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let half = self.half_at(layout.bounds(), cursor);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = *now;
                let shown = state.pointed.filter(|_| !state.is_done);
                for (hint, half) in state.hints.iter_mut().zip([Half::Icon, Half::Name]) {
                    hint.go(f32::from(u8::from(shown == Some(half))), *now);
                }
                state.on.go(f32::from(u8::from(self.is_on)), *now);
                state.leaf.go(f32::from(u8::from(self.is_on)), *now);
                if state.is_moving(*now) {
                    shell.request_redraw();
                }
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if half.is_some() =>
            {
                state.pressed = half;
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if half.is_some() => {
                if let Some(list) = &self.list {
                    shell.publish(list.show.clone());
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                let is_lost = matches!(event, Event::Touch(touch::Event::FingerLost { .. }));
                if let Some(pressed) = state.pressed.take() {
                    if half == Some(pressed) && !is_lost {
                        shell.publish(match (&self.list, pressed) {
                            (Some(list), Half::Name) => list.show.clone(),
                            _ => self.switch.clone(),
                        });
                        state.is_done = pressed == Half::Icon;
                        shell.capture_event();
                    }
                    shell.request_redraw();
                }
            }
            _ => {}
        }
        // A finger points at nothing once it is lifted
        let pointed = half.filter(|_| !matches!(event, Event::Touch(_)));
        if state.pointed != pointed {
            state.pointed = pointed;
            state.is_done = false;
            shell.request_redraw();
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
        let bounds = layout.bounds();
        let Some(visible) = bounds.intersection(viewport) else {
            return;
        };
        let state = tree.state.downcast_ref::<State>();
        let kit = self.kit;
        let paint = Paint::new(kit);
        let on = state.on.at(state.now);
        let [next, inside] = state.hints.map(|hint| hint.at(state.now));

        // The icon already takes the colours of what comes next, only quieter
        let (quiet, quiet_ink) = if self.is_on {
            (paint.fill_pointed, kit.text)
        } else {
            (paint.tint_pointed, kit.accent)
        };
        let press = |color, half| {
            if state.pressed == Some(half) {
                between(color, Color::BLACK, 0.1)
            } else {
                color
            }
        };
        let switch = between(between(paint.fill, kit.accent, on), quiet, next);
        let ink = between(between(kit.text, paint.ink, on), quiet_ink, next);
        let icon_area = self.half(bounds, Half::Icon);
        let corners = corners(state.leaf.at(state.now));
        let icon_corners = if self.list.is_some() {
            corners.right(SHARP)
        } else {
            corners
        };
        let mut fill = |bounds, radius, color, line: Option<Color>| {
            let quad = Quad {
                bounds,
                border: border::rounded(radius)
                    .color(line.unwrap_or(Color::TRANSPARENT))
                    .width(if line.is_some() { 1.5 } else { 0.0 }),
                ..Quad::default()
            };
            renderer.fill_quad(quad, color);
        };
        fill(icon_area, icon_corners, press(switch, Half::Icon), None);
        if let Some(list) = &self.list {
            let rest = between(paint.fill, paint.tint, on);
            let pointed = between(paint.fill_pointed, paint.tint_pointed, on);
            let color = press(between(rest, pointed, inside), Half::Name);
            let line = list.is_open.then_some(kit.accent);
            fill(
                self.half(bounds, Half::Name),
                corners.left(SHARP),
                color,
                line,
            );
        }

        let icon_place = Rectangle {
            x: bounds.x + (SWITCH - ICON) / 2.0,
            y: bounds.y + (HEIGHT - ICON) / 2.0,
            width: ICON,
            height: ICON,
        };
        let [now, after] = self.icons;
        let mut icon = |icon: Icon, color: Color, opacity: f32, place| {
            if opacity > 0.0 {
                let icon = Svg::new(svg::Handle::from_memory(icon.bytes()))
                    .color(color)
                    .opacity(opacity);
                renderer.draw_svg(icon, place, visible);
            }
        };
        if now == after {
            icon(now, ink, 1.0, icon_place);
        } else {
            icon(now, ink, 1.0 - next, icon_place);
            icon(after, ink, next, icon_place);
        }

        let is_split = self.list.is_some();
        let left = SWITCH + if is_split { GAP + INSET } else { 0.0 };
        let mut room = bounds.width - left - INSET;
        if self.removes {
            let place = Rectangle {
                x: bounds.x + bounds.width - MINUS - INSET,
                y: bounds.center_y() - MINUS / 2.0,
                width: MINUS,
                height: MINUS,
            };
            icon(Icon::Minus, ink, 1.0, place.shrink(2.0));
            room -= MINUS;
        }
        // In one piece the words lie on the same colour as the icon
        let words = if is_split { kit.text } else { ink };
        let mut write = |words: &str, size: f32, font, top: f32, color: Color| {
            if color.a <= 0.0 {
                return;
            }
            let text = Text {
                content: kit.fit_in(words, size, room, font),
                bounds: Size::new(room, size * 1.4),
                size: Pixels(size),
                line_height: text::LineHeight::default(),
                font,
                align_x: text::Alignment::Left,
                align_y: alignment::Vertical::Center,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            };
            renderer.fill_text(
                text,
                Point::new(bounds.x + left, bounds.y + top),
                color,
                visible,
            );
        };
        write(&self.name, NAME, kit.strong(), 14.5, words);
        // Quieter than the name, unless it lies on the accent colour
        let status = if is_split { 0.9 } else { mix(0.9, 1.0, on) };
        let status = mix(status, 0.0, next.max(inside));
        write(
            &self.status,
            STATUS,
            kit.font,
            30.0,
            words.scale_alpha(status),
        );
        // The name lies on the tint while the setting is on. In one piece, the tile already takes the
        // colour of what comes next.
        let hint = |is_tinted| paint.hints[usize::from(is_tinted)];
        write(
            &self.result,
            STATUS,
            kit.font,
            30.0,
            hint(self.is_on == is_split).scale_alpha(next),
        );
        if let Some(list) = &self.list {
            let fold_away = crate::fl!("common-tile-fold-away");
            let holds = if list.is_open {
                fold_away.as_str()
            } else {
                &list.holds
            };
            let color = hint(self.is_on).scale_alpha(inside);
            write(holds, STATUS, kit.font, 30.0, color);
        }
    }

    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, M: Clone + 'a> From<Tile<M>> for Element<'a, M> {
    fn from(tile: Tile<M>) -> Self {
        Element::new(tile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_can_be_read() {
        for dark in [false, true] {
            let kit = crate::kit::colors(dark);
            let paint = Paint::new(kit);
            for (hint, fill) in paint
                .hints
                .into_iter()
                .zip([paint.fill_pointed, paint.tint_pointed])
            {
                assert!(hint.relative_contrast(fill) >= 4.5, "dark: {dark}");
            }
        }
    }

    #[test]
    fn a_pill_turns_into_a_leaf() {
        assert_eq!(<[f32; 4]>::from(corners(0.0)), [22.0; 4]);
        assert_eq!(<[f32; 4]>::from(corners(1.0)), [22.0, 4.0, 22.0, 4.0]);
        let icon = corners(1.0).right(SHARP);
        assert_eq!(<[f32; 4]>::from(icon), [22.0, 4.0, 4.0, 4.0]);
        let name = corners(1.0).left(SHARP);
        assert_eq!(<[f32; 4]>::from(name), [4.0, 4.0, 22.0, 4.0]);
    }
}
