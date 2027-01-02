//! Kinetic Compact controls: symmetric pill-to-rounded-rectangle morphing widgets.
//!
//! - [`Capsule`]: single-line split connectivity capsule (icon button on the left, label + chevron
//!   on the right) whose outer frame and inner icon morph cleanly between a full pill when off and
//!   a crisp rounded rectangle when on.
//! - [`Stadium`]: oblong Soft Stadium toggle (~1.4:1) that morphs symmetrically between a full pill
//!   when off and a machined rounded rectangle when on, with optional centered caption underneath.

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

use crate::kit::{Colors, Icon, IconExt as _};
use crate::motion::{Motion, mix};
use crate::widgets::switch::between;

/// Duration of color and hover transitions, in milliseconds.
const FADE: u64 = 180;
/// Duration of the pill ↔ rounded-rectangle corner morph, in milliseconds.
const MORPH: u64 = 260;

/// Inner padding around the left icon square/circle inside a [`Capsule`].
const CAPSULE_INSET: f32 = 4.0;
const CAPSULE_LABEL: f32 = 12.5;
const CAPSULE_CHEVRON: f32 = 13.0;
const CAPSULE_OUTER_ON_RADIUS: f32 = 12.0;
const CAPSULE_INNER_ON_RADIUS: f32 = 9.0;

/// Caption typography and spacing below a [`Stadium`] button.
const STADIUM_LABEL: f32 = 11.5;
const STADIUM_LABEL_GAP: f32 = 6.0;
const STADIUM_LABEL_HEIGHT: f32 = 15.0;
const REMOVE_BADGE: f32 = 15.0;

/// Symmetric corner radius morphing smoothly from a full pill (`morph = 0.0`) to a crisp rounded
/// rectangle (`morph = 1.0`).
pub(crate) fn morph_corners(height: f32, active_radius: f32, max_round: f32, morph: f32) -> Radius {
    let pill = height / 2.0;
    let rect = active_radius.min(max_round).min(pill);
    Radius::new(mix(pill, rect, morph.clamp(0.0, 1.0)))
}

// =============================================================================
// Capsule — Single-Line Split Connectivity Control (Wi-Fi / Bluetooth)
// =============================================================================

pub struct Capsule<M> {
    pub kit: Colors,
    pub icon: Icon,
    pub is_on: bool,
    pub label: String,
    pub is_open: bool,
    pub height: f32,
    pub switch: M,
    pub open: Option<M>,
    pub removes: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Icon,
    Body,
}

struct CapsuleState {
    pointed: Option<Part>,
    pressed: Option<Part>,
    morph: Motion,
    on: Motion,
    hover_icon: Motion,
    hover_body: Motion,
    now: Instant,
}

impl CapsuleState {
    fn is_moving(&self, now: Instant) -> bool {
        [self.morph, self.on, self.hover_icon, self.hover_body]
            .into_iter()
            .any(|m| m.is_moving(now))
    }
}

impl<M> Capsule<M> {
    fn icon_box(&self, bounds: Rectangle) -> Rectangle {
        let size = (self.height - CAPSULE_INSET * 2.0).max(16.0);
        Rectangle {
            x: bounds.x + CAPSULE_INSET,
            y: bounds.y + (bounds.height - size) / 2.0,
            width: size,
            height: size,
        }
    }

    fn part_at(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Part> {
        let at = cursor.position_in(bounds)?;
        if self.removes || self.open.is_none() {
            return Some(Part::Icon);
        }
        let split = CAPSULE_INSET + (self.height - CAPSULE_INSET * 2.0) + 4.0;
        Some(if at.x <= split {
            Part::Icon
        } else {
            Part::Body
        })
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for Capsule<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<CapsuleState>()
    }

    fn state(&self) -> tree::State {
        let initial = f32::from(u8::from(self.is_on));
        tree::State::new(CapsuleState {
            pointed: None,
            pressed: None,
            morph: Motion::new(initial, MORPH),
            on: Motion::new(initial, FADE),
            hover_icon: Motion::new(0.0, FADE),
            hover_body: Motion::new(0.0, FADE),
            now: Instant::now(),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, self.height)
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
        let state = tree.state.downcast_mut::<CapsuleState>();
        let part = self.part_at(layout.bounds(), cursor);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = *now;
                let on = f32::from(u8::from(self.is_on));
                state.morph.go(on, *now);
                state.on.go(on, *now);
                state
                    .hover_icon
                    .go(f32::from(u8::from(state.pointed == Some(Part::Icon))), *now);
                state
                    .hover_body
                    .go(f32::from(u8::from(state.pointed == Some(Part::Body))), *now);
                if state.is_moving(*now) {
                    shell.request_redraw();
                }
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if part.is_some() =>
            {
                state.pressed = part;
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if part.is_some() => {
                if !self.removes
                    && let Some(open) = &self.open
                {
                    shell.publish(open.clone());
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                let is_lost = matches!(event, Event::Touch(touch::Event::FingerLost { .. }));
                if let Some(pressed) = state.pressed.take() {
                    if part == Some(pressed) && !is_lost {
                        let message = match (&self.open, pressed) {
                            (Some(open), Part::Body) if !self.removes => open.clone(),
                            _ => self.switch.clone(),
                        };
                        shell.publish(message);
                        shell.capture_event();
                    }
                    shell.request_redraw();
                }
            }
            _ => {}
        }
        let pointed = part.filter(|_| !matches!(event, Event::Touch(_)));
        if state.pointed != pointed {
            state.pointed = pointed;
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
        let state = tree.state.downcast_ref::<CapsuleState>();
        let kit = self.kit;
        let morph = state.morph.at(state.now);
        let on = state.on.at(state.now);
        let hover_icon = state.hover_icon.at(state.now);
        let hover_body = state.hover_body.at(state.now);

        // Outer capsule background
        let rest_bg = if self.is_open {
            between(kit.off, kit.text, 0.05)
        } else {
            kit.off
        };
        let hovered_bg = between(kit.off, kit.text, 0.07);
        let outer_hover = if self.removes {
            hover_icon.max(hover_body)
        } else {
            hover_body
        };
        let mut outer_bg = between(rest_bg, hovered_bg, outer_hover);
        if state.pressed == Some(Part::Body) || (self.removes && state.pressed.is_some()) {
            outer_bg = between(outer_bg, Color::BLACK, 0.08);
        }
        let outer_radius = morph_corners(bounds.height, CAPSULE_OUTER_ON_RADIUS, kit.round, morph);
        renderer.fill_quad(
            Quad {
                bounds,
                border: border::rounded(outer_radius),
                ..Quad::default()
            },
            outer_bg,
        );

        // Inner left icon chip (high-contrast inverted when ON, recessed well when OFF)
        let (inv_bg, inv_fg) = kit.inverted();
        let icon_rest = between(kit.well_color(), inv_bg, on);
        let icon_hover_target = if self.is_on {
            between(inv_bg, kit.surface, 0.10)
        } else {
            between(kit.well_color(), kit.text, 0.10)
        };
        let mut icon_bg = between(icon_rest, icon_hover_target, hover_icon);
        let mut icon_box = self.icon_box(bounds);
        if state.pressed == Some(Part::Icon) && !self.removes {
            icon_bg = between(icon_bg, Color::BLACK, 0.10);
            icon_box = icon_box.shrink(1.0);
        }
        let icon_radius = morph_corners(icon_box.height, CAPSULE_INNER_ON_RADIUS, kit.round, morph);
        renderer.fill_quad(
            Quad {
                bounds: icon_box,
                border: border::rounded(icon_radius),
                ..Quad::default()
            },
            icon_bg,
        );

        let glyph_size = if self.height >= 48.0 { 17.0 } else { 16.0 };
        let glyph_color = between(kit.quiet, inv_fg, on);
        let glyph_place = Rectangle {
            x: icon_box.center_x() - glyph_size / 2.0,
            y: icon_box.center_y() - glyph_size / 2.0,
            width: glyph_size,
            height: glyph_size,
        };
        renderer.draw_svg(
            Svg::new(svg::Handle::from_memory(self.icon.bytes())).color(glyph_color),
            glyph_place,
            visible,
        );

        // Right chevron or remove minus
        let right_pad = 10.0;
        let has_tail = self.removes || self.open.is_some();
        let tail_space = if has_tail { CAPSULE_CHEVRON + 6.0 } else { 0.0 };
        if has_tail {
            let (tail_icon, tail_color) = if self.removes {
                (
                    Icon::Minus,
                    between(kit.quiet, kit.danger, outer_hover.max(0.6)),
                )
            } else if self.is_open {
                (Icon::ChevronDown, kit.accent)
            } else {
                (Icon::ChevronRight, between(kit.quiet, kit.text, hover_body))
            };
            let tail_place = Rectangle {
                x: bounds.x + bounds.width - right_pad - CAPSULE_CHEVRON,
                y: bounds.center_y() - CAPSULE_CHEVRON / 2.0,
                width: CAPSULE_CHEVRON,
                height: CAPSULE_CHEVRON,
            };
            renderer.draw_svg(
                Svg::new(svg::Handle::from_memory(tail_icon.bytes())).color(tail_color),
                tail_place,
                visible,
            );
        }

        // Single-line label
        let text_left = icon_box.x + icon_box.width + 8.0;
        let room = (bounds.x + bounds.width - right_pad - tail_space - text_left).max(0.0);
        if room > 4.0 {
            let font = if self.is_on { kit.strong() } else { kit.font };
            let size = kit.text_size(CAPSULE_LABEL);
            let color = between(kit.quiet, kit.text, on);
            let text = Text {
                content: kit.fit_in(&self.label, CAPSULE_LABEL, room, font),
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
                Point::new(text_left, bounds.center_y()),
                color,
                visible,
            );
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

impl<'a, M: Clone + 'a> From<Capsule<M>> for Element<'a, M> {
    fn from(capsule: Capsule<M>) -> Self {
        Element::new(capsule)
    }
}

// =============================================================================
// Stadium — Soft Stadium (~1.4:1) Reactive Morph Toggle
// =============================================================================

pub struct Stadium<M> {
    pub kit: Colors,
    pub icon: Icon,
    pub is_on: bool,
    /// When `true`, active state uses `kit.accent` + `on_accent()`.
    /// When `false`, active state uses high-contrast inverted `kit.inverted()`.
    pub use_accent: bool,
    pub width: f32,
    pub height: f32,
    pub icon_size: f32,
    pub active_radius: f32,
    pub label: Option<String>,
    pub press: M,
    pub secondary: Option<M>,
    pub removes: bool,
}

struct StadiumState {
    hovered: bool,
    pressed: bool,
    morph: Motion,
    on: Motion,
    hover: Motion,
    now: Instant,
}

impl StadiumState {
    fn is_moving(&self, now: Instant) -> bool {
        [self.morph, self.on, self.hover]
            .into_iter()
            .any(|m| m.is_moving(now))
    }
}

impl<M> Stadium<M> {
    fn button_bounds(&self, bounds: Rectangle) -> Rectangle {
        let w = self.width.min(bounds.width);
        Rectangle {
            x: bounds.x + (bounds.width - w) / 2.0,
            y: bounds.y,
            width: w,
            height: self.height,
        }
    }

    fn total_height(&self) -> f32 {
        if self.label.is_some() {
            self.height + STADIUM_LABEL_GAP + self.kit.text_size(STADIUM_LABEL_HEIGHT)
        } else {
            self.height
        }
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for Stadium<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<StadiumState>()
    }

    fn state(&self) -> tree::State {
        let initial = f32::from(u8::from(self.is_on));
        tree::State::new(StadiumState {
            hovered: false,
            pressed: false,
            morph: Motion::new(initial, MORPH),
            on: Motion::new(initial, FADE),
            hover: Motion::new(0.0, FADE),
            now: Instant::now(),
        })
    }

    fn size(&self) -> Size<Length> {
        let width = if self.label.is_some() {
            Length::Fill
        } else {
            Length::Fixed(self.width)
        };
        Size::new(width, Length::Fixed(self.total_height()))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let width = if self.label.is_some() {
            Length::Fill
        } else {
            Length::Fixed(self.width)
        };
        layout::atomic(limits, width, self.total_height())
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
        let state = tree.state.downcast_mut::<StadiumState>();
        let bounds = layout.bounds();
        let over = if self.label.is_some() {
            cursor.is_over(bounds)
        } else {
            cursor.is_over(self.button_bounds(bounds))
        };
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = *now;
                let on = f32::from(u8::from(self.is_on));
                state.morph.go(on, *now);
                state.on.go(on, *now);
                state.hover.go(f32::from(u8::from(state.hovered)), *now);
                if state.is_moving(*now) {
                    shell.request_redraw();
                }
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if over =>
            {
                state.pressed = true;
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if over => {
                if !self.removes
                    && let Some(secondary) = &self.secondary
                {
                    shell.publish(secondary.clone());
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                let is_lost = matches!(event, Event::Touch(touch::Event::FingerLost { .. }));
                if state.pressed {
                    state.pressed = false;
                    if over && !is_lost {
                        shell.publish(self.press.clone());
                        shell.capture_event();
                    }
                    shell.request_redraw();
                }
            }
            _ => {}
        }
        let hovered = over && !matches!(event, Event::Touch(_));
        if state.hovered != hovered {
            state.hovered = hovered;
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
        let state = tree.state.downcast_ref::<StadiumState>();
        let kit = self.kit;
        let morph = state.morph.at(state.now);
        let on = state.on.at(state.now);
        let hover = state.hover.at(state.now);

        let (active_bg, active_fg) = if self.use_accent {
            (kit.accent, kit.on_accent())
        } else {
            kit.inverted()
        };
        let rest_fg = if self.label.is_some() {
            kit.text
        } else {
            kit.quiet
        };
        let base_bg = between(kit.off, active_bg, on);
        let hover_bg = if self.is_on {
            between(base_bg, kit.surface, 0.08)
        } else {
            between(kit.off, kit.text, 0.08)
        };
        let mut bg = between(base_bg, hover_bg, hover);
        let fg = between(rest_fg, active_fg, on);

        let mut btn = self.button_bounds(bounds);
        if state.pressed {
            bg = between(bg, Color::BLACK, 0.10);
            btn = btn.shrink(1.0);
        }

        let radius = morph_corners(btn.height, self.active_radius, kit.round, morph);
        renderer.fill_quad(
            Quad {
                bounds: btn,
                border: border::rounded(radius),
                ..Quad::default()
            },
            bg,
        );

        let glyph = Rectangle {
            x: btn.center_x() - self.icon_size / 2.0,
            y: btn.center_y() - self.icon_size / 2.0,
            width: self.icon_size,
            height: self.icon_size,
        };
        renderer.draw_svg(
            Svg::new(svg::Handle::from_memory(self.icon.bytes())).color(fg),
            glyph,
            visible,
        );

        if self.removes {
            let badge = Rectangle {
                x: btn.x + btn.width - REMOVE_BADGE + 3.0,
                y: btn.y - 3.0,
                width: REMOVE_BADGE,
                height: REMOVE_BADGE,
            };
            renderer.fill_quad(
                Quad {
                    bounds: badge,
                    border: border::rounded(REMOVE_BADGE / 2.0),
                    ..Quad::default()
                },
                kit.danger,
            );
            let minus_size = 9.0;
            let minus = Rectangle {
                x: badge.center_x() - minus_size / 2.0,
                y: badge.center_y() - minus_size / 2.0,
                width: minus_size,
                height: minus_size,
            };
            renderer.draw_svg(
                Svg::new(svg::Handle::from_memory(Icon::Minus.bytes()))
                    .color(kit.ink_on(kit.danger)),
                minus,
                visible,
            );
        }

        if let Some(label) = &self.label {
            let font = if self.is_on { kit.strong() } else { kit.font };
            let size = kit.text_size(STADIUM_LABEL);
            let label_h = kit.text_size(STADIUM_LABEL_HEIGHT);
            let color = between(kit.quiet, kit.text, on);
            let text = Text {
                content: kit.fit_in(label, STADIUM_LABEL, bounds.width, font),
                bounds: Size::new(bounds.width, label_h),
                size: Pixels(size),
                line_height: text::LineHeight::default(),
                font,
                align_x: text::Alignment::Center,
                align_y: alignment::Vertical::Center,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            };
            renderer.fill_text(
                text,
                Point::new(
                    bounds.center_x(),
                    bounds.y + self.height + STADIUM_LABEL_GAP + label_h / 2.0,
                ),
                color,
                visible,
            );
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
        let bounds = layout.bounds();
        let over = if self.label.is_some() {
            cursor.is_over(bounds)
        } else {
            cursor.is_over(self.button_bounds(bounds))
        };
        if over {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, M: Clone + 'a> From<Stadium<M>> for Element<'a, M> {
    fn from(stadium: Stadium<M>) -> Self {
        Element::new(stadium)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_morphs_symmetrically_to_rounded_rect() {
        let off = <[f32; 4]>::from(morph_corners(40.0, 11.0, 16.0, 0.0));
        assert_eq!(off, [20.0; 4]);
        let mid = <[f32; 4]>::from(morph_corners(40.0, 11.0, 16.0, 0.5));
        assert_eq!(mid, [15.5; 4]);
        let on = <[f32; 4]>::from(morph_corners(40.0, 11.0, 16.0, 1.0));
        assert_eq!(on, [11.0; 4]);
        // Square theme clamps active corners cleanly without breaking symmetry
        let square = <[f32; 4]>::from(morph_corners(40.0, 11.0, 2.0, 1.0));
        assert_eq!(square, [2.0; 4]);
    }
}
