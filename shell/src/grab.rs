//! Something to click that can also be dragged to other windows. `drops` does the dragging.

use std::time::Instant;

use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, overlay,
        renderer::{Quad, Style},
        widget::{Operation, Tree, tree},
    },
    border, touch, window,
};

use crate::{kit::Colors, motion::Motion, switch::between};

/// How far the pointer moves before it drags
const FAR: f32 = 5.0;
const FADE: u64 = 150;

pub struct Grab<'a, M> {
    pub kit: Colors,
    pub content: Element<'a, M>,
    pub radius: f32,
    /// Around it, if it is the one in use
    pub line: Option<Color>,
    pub press: M,
    pub drag: M,
}

struct State {
    light: Motion,
    now: Instant,
    is_lit: bool,
    pressed: Option<Point>,
}

impl<M: Clone> Widget<M, Theme, Renderer> for Grab<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            light: Motion::new(0.0, FADE),
            now: Instant::now(),
            is_lit: false,
            pressed: None,
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self.content.as_widget_mut();
        let content = content.layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(content.size(), vec![content])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        for layout in layout.children() {
            let content = self.content.as_widget_mut();
            content.operate(&mut tree.children[0], layout, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        for layout in layout.children() {
            let content = self.content.as_widget_mut();
            let tree = &mut tree.children[0];
            content.update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
        let is_captured = shell.is_event_captured();
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let is_over = cursor.is_over(bounds);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = *now;
                if state.is_lit != is_over {
                    state.is_lit = is_over;
                    state.light.go(f32::from(u8::from(is_over)), *now);
                }
                if state.light.is_moving(*now) {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if is_over && !is_captured =>
            {
                state.pressed = cursor.position();
                shell.capture_event();
            }
            // The row that it is in may want to scroll
            Event::Touch(touch::Event::FingerPressed { .. }) if is_over && !is_captured => {
                state.pressed = cursor.position();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => {
                let to = cursor.land().position();
                if let Some((from, to)) = state.pressed.zip(to)
                    && from.distance(to) > FAR
                {
                    state.pressed = None;
                    let way = to - from;
                    // A finger that goes to the side scrolls
                    if matches!(event, Event::Mouse(_)) || way.y.abs() > way.x.abs() {
                        shell.publish(self.drag.clone());
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                if state.pressed.take().is_some() && is_over {
                    shell.publish(self.press.clone());
                    shell.capture_event();
                }
            }
            // While something is dragged, nobody tells when it is let go
            Event::Mouse(mouse::Event::CursorLeft)
            | Event::Touch(touch::Event::FingerLost { .. }) => {
                state.pressed = None;
            }
            _ => {}
        }
        if state.is_lit != is_over && matches!(event, Event::Mouse(_) | Event::Touch(_)) {
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let Some(visible) = bounds.intersection(viewport) else {
            return;
        };
        let back = |line: Option<Color>| Quad {
            bounds,
            border: border::rounded(self.radius)
                .color(line.unwrap_or(Color::TRANSPARENT))
                .width(if line.is_some() { 1.5 } else { 0.0 }),
            ..Quad::default()
        };
        let (rest, lit) = (self.kit.hover_color(), self.kit.line_color());
        let fill = between(rest, lit, state.light.at(state.now));
        renderer.fill_quad(back(None), fill);
        for layout in layout.children() {
            let content = self.content.as_widget();
            let tree = &tree.children[0];
            content.draw(tree, renderer, theme, style, layout, cursor, &visible);
        }
        if self.line.is_some() {
            renderer.with_layer(visible, |renderer| {
                renderer.fill_quad(back(self.line), Color::TRANSPARENT);
            });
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

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let layout = layout.children().next()?;
        let content = self.content.as_widget_mut();
        content.overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, M: Clone + 'a> From<Grab<'a, M>> for Element<'a, M> {
    fn from(grab: Grab<'a, M>) -> Self {
        Element::new(grab)
    }
}
