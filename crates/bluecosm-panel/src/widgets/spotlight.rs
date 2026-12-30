//! A light that glides to what is chosen. What it lies on shows in another colour in it, so that it can be
//! read all the way.

use std::time::Instant;

use iced::{
    Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse,
        renderer::{Quad, Style},
        widget::{Operation, Tree, tree},
    },
    border, window,
};

use bluecosm_ui::motion::{Pull, Spring};

const GLIDE: Pull = Pull {
    time: 0.36,
    hold: 0.8,
};

pub struct Spotlight<'a, M> {
    /// What it lies on, and the same as it looks in the light
    pub below: Element<'a, M>,
    pub above: Element<'a, M>,
    /// Where it is, from the top left
    pub at: Rectangle,
    pub radius: f32,
    pub color: Color,
    /// When this changes, everything is another one, and the light is in its place at once.
    pub page: u64,
}

struct State {
    x: Spring,
    y: Spring,
    page: u64,
    now: Instant,
}

impl<M> Widget<M, Theme, Renderer> for Spotlight<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            x: Spring::new(self.at.x, GLIDE),
            y: Spring::new(self.at.y, GLIDE),
            page: self.page,
            now: Instant::now(),
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.below), Tree::new(&self.above)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.below, &self.above]);
    }

    fn size(&self) -> Size<Length> {
        self.below.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let both = [&mut self.below, &mut self.above].into_iter();
        let both = both.zip(&mut tree.children);
        let both: Vec<_> = both
            .map(|(content, tree)| content.as_widget_mut().layout(tree, renderer, limits))
            .collect();
        layout::Node::with_children(both[0].size(), both)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(layout) = layout.children().next() {
            let below = self.below.as_widget_mut();
            below.operate(&mut tree.children[0], layout, renderer, operation);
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
        if let Some(layout) = layout.children().next() {
            let below = self.below.as_widget_mut();
            let tree = &mut tree.children[0];
            below.update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return;
        };
        let state = tree.state.downcast_mut::<State>();
        state.now = *now;
        if state.page != self.page {
            state.page = self.page;
            state.x.jump(self.at.x);
            state.y.jump(self.at.y);
        }
        state.x.go(self.at.x, *now);
        state.y.go(self.at.y, *now);
        if state.x.is_moving(*now) || state.y.is_moving(*now) {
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
        let away = Vector::new(state.x.at(state.now), state.y.at(state.now));
        let light = Rectangle::new(layout.position() + away, self.at.size());
        let mut both = [&self.below, &self.above].into_iter();
        let mut both = both.by_ref().zip(&tree.children).zip(layout.children());
        if let Some(((below, tree), layout)) = both.next() {
            let below = below.as_widget();
            below.draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
        if let Some(((above, tree), layout)) = both.next()
            && let Some(area) = light.intersection(viewport)
        {
            // Its corners are round, but what it lights can only be cut off along straight lines
            let is_moving = state.x.is_moving(state.now) || state.y.is_moving(state.now);
            let inside = light.shrink(if is_moving { self.radius * 0.3 } else { 0.0 });
            renderer.with_layer(area, |renderer| {
                let quad = Quad {
                    bounds: light,
                    border: border::rounded(self.radius),
                    snap: false,
                    ..Quad::default()
                };
                renderer.fill_quad(quad, self.color);
            });
            let Some(area) = inside.intersection(viewport) else {
                return;
            };
            renderer.with_layer(area, |renderer| {
                let above = above.as_widget();
                let away = mouse::Cursor::Unavailable;
                above.draw(tree, renderer, theme, style, layout, away, &area);
            });
        }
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
        let (below, tree) = (self.below.as_widget(), &tree.children[0]);
        below.mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
}

impl<'a, M: 'a> From<Spotlight<'a, M>> for Element<'a, M> {
    fn from(light: Spotlight<'a, M>) -> Self {
        Element::new(light)
    }
}
