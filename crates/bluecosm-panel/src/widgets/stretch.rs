//! Something whose width glides when what is in it is swapped, such as the clock that makes way for a
//! notification. At all other times it is as wide as its content.

use std::time::Instant;

use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse,
        renderer::Style,
        widget::{Operation, Tree, tree},
    },
    window,
};

use bluecosm_ui::motion::{Pull, Spring};

/// It arrives with a little swing, as the menus do
const GLIDE: Pull = Pull {
    time: 0.34,
    hold: 0.85,
};

/// How wide it gets
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fit {
    /// As wide as its content, which is what it goes back to
    Rest,
    /// The same, while something else still shows on the way there
    BackToRest,
    Wide(f32),
}

pub struct Stretch<'a, M> {
    content: Element<'a, M>,
    /// Another number is other content, so it glides
    key: u32,
    fit: Fit,
}

impl<'a, M> Stretch<'a, M> {
    pub fn new(content: impl Into<Element<'a, M>>, key: u32, fit: Fit) -> Self {
        Self {
            content: content.into(),
            key,
            fit,
        }
    }
}

struct State {
    key: u32,
    width: Spring,
    rest: f32,
    now: Instant,
}

impl<M> Widget<M, Theme, Renderer> for Stretch<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            key: self.key,
            width: Spring::new(0.0, GLIDE),
            rest: 0.0,
            now: Instant::now(),
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self.content.as_widget_mut();
        let node = content.layout(&mut tree.children[0], renderer, limits);
        let own = node.size();
        let state = tree.state.downcast_mut::<State>();
        let to = match self.fit {
            Fit::Rest => own.width,
            Fit::BackToRest => state.rest,
            Fit::Wide(width) => width,
        };
        if self.fit == Fit::Rest {
            state.rest = own.width;
        }
        let now = Instant::now();
        if state.key != self.key {
            state.key = self.key;
            state.width.pull_to(to, GLIDE, now);
        } else if !state.width.is_moving(now) {
            state.width.jump(to);
        } else if (state.width.to() - to).abs() > 0.5 {
            state.width.pull_to(to, GLIDE, now);
        }
        state.now = now;
        let size = Size::new(state.width.at(now).max(0.0), own.height);
        let aside = (size.width - own.width) / 2.0;
        layout::Node::with_children(size, vec![node.move_to(Point::new(aside, 0.0))])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(layout) = layout.children().next() {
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
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_ref::<State>();
            if state.width.is_moving(*now) || state.width.is_moving(state.now) {
                shell.invalidate_layout();
                shell.request_redraw();
            }
        }
        if let Some(layout) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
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
        let (Some(inner), Some(area)) = (
            layout.children().next(),
            layout.bounds().intersection(viewport),
        ) else {
            return;
        };
        renderer.with_layer(area, |renderer| {
            let content = self.content.as_widget();
            content.draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                inner,
                cursor,
                &area,
            );
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let Some(layout) = layout.children().next() else {
            return mouse::Interaction::None;
        };
        let content = self.content.as_widget();
        content.mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
}

impl<'a, M: 'a> From<Stretch<'a, M>> for Element<'a, M> {
    fn from(stretch: Stretch<'a, M>) -> Self {
        Self::new(stretch)
    }
}
