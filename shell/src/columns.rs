//! Lays out the groups of a page: one below the other with a line in between, and next to each
//! other where the window has room for that.

use std::hash::{DefaultHasher, Hash, Hasher};

use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay,
        renderer::{Quad, Renderer as _, Style},
        widget::{Operation, Tree, tree},
    },
};

/// The room above and below a line, and between columns
const GAP: f32 = 10.0;
const BETWEEN: f32 = 41.0;
/// The least width of a column when there are two
const NARROWEST: f32 = 500.0;
/// How much shorter the page has to get for groups to change places. They don't jump around just
/// because something opens in one of them.
const WORTH: f32 = 320.0;

pub struct Columns<'a, M> {
    groups: Vec<Element<'a, M>>,
    /// Tells pages apart
    key: u64,
    line: Color,
}

impl<'a, M> Columns<'a, M> {
    /// `names` are the titles of the groups.
    pub fn new(groups: Vec<Element<'a, M>>, names: impl Hash, line: Color) -> Self {
        let mut key = DefaultHasher::new();
        names.hash(&mut key);
        Self {
            groups,
            key: key.finish(),
            line,
        }
    }
}

/// How the groups are spread now
#[derive(Default)]
struct State {
    key: u64,
    /// The first group of the second column. None if there is only one.
    second: Option<usize>,
}

fn has_room_for_two(width: f32) -> bool {
    width >= NARROWEST * 2.0 + BETWEEN
}

/// The height of the higher column
fn height(heights: &[f32], second: Option<usize>) -> f32 {
    let (first, second) = heights.split_at(second.unwrap_or(heights.len()));
    let column = |groups: &[f32]| {
        let lines = groups.len().saturating_sub(1) as f32;
        groups.iter().sum::<f32>() + lines * (GAP * 2.0 + 1.0)
    };
    column(first).max(column(second))
}

/// Spreads the groups over two columns in their order, so that the higher one is as low as it can.
fn spread(heights: &[f32]) -> Option<usize> {
    let ways = 1..heights.len();
    ways.min_by(|a, b| height(heights, Some(*a)).total_cmp(&height(heights, Some(*b))))
}

impl<M> Widget<M, Theme, Renderer> for Columns<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.groups.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.groups);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let whole = limits.max().width;
        let two = has_room_for_two(whole) && self.groups.len() > 1;
        let width = if two { (whole - BETWEEN) / 2.0 } else { whole };
        let room = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
        let nodes: Vec<layout::Node> = self
            .groups
            .iter_mut()
            .zip(&mut tree.children)
            .map(|(group, tree)| group.as_widget_mut().layout(tree, renderer, &room))
            .collect();
        let heights: Vec<f32> = nodes.iter().map(|node| node.size().height).collect();
        let state = tree.state.downcast_mut::<State>();
        let best = if two { spread(&heights) } else { None };
        let is_same = state.key == self.key
            && state.second.is_some() == two
            && state.second.is_none_or(|second| second < heights.len());
        if !is_same || height(&heights, state.second) > height(&heights, best) + WORTH {
            state.second = best;
            state.key = self.key;
        }
        let (mut x, mut y) = (0.0, 0.0);
        let nodes = nodes.into_iter().enumerate().map(|(index, node)| {
            if state.second == Some(index) {
                (x, y) = (width + BETWEEN, 0.0);
            } else if index > 0 {
                y += GAP * 2.0 + 1.0;
            }
            let place = Point::new(x, y);
            y += node.size().height;
            node.move_to(place)
        });
        let nodes = nodes.collect();
        layout::Node::with_children(Size::new(whole, height(&heights, state.second)), nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((group, tree), layout) in self
                .groups
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                group
                    .as_widget_mut()
                    .operate(tree, layout, renderer, operation);
            }
        });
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
        for ((group, tree), layout) in self
            .groups
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            group.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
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
        let groups = self.groups.iter().zip(&tree.children);
        groups
            .zip(layout.children())
            .map(|((group, tree), layout)| {
                group
                    .as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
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
        let bounds = layout.bounds();
        let mut line = |bounds: Rectangle| {
            let quad = Quad {
                bounds,
                ..Quad::default()
            };
            renderer.fill_quad(quad, self.line);
        };
        let mut last: Option<Rectangle> = None;
        for group in layout.children().map(|layout| layout.bounds()) {
            match last {
                Some(last) if last.x == group.x => line(Rectangle {
                    y: group.y - GAP - 1.0,
                    height: 1.0,
                    ..group
                }),
                Some(_) => line(Rectangle {
                    x: group.x - (BETWEEN + 1.0) / 2.0,
                    width: 1.0,
                    ..bounds
                }),
                None => {}
            }
            last = Some(group);
        }
        let groups = self.groups.iter().zip(&tree.children);
        for ((group, tree), layout) in groups.zip(layout.children()) {
            if layout.bounds().intersects(viewport) {
                group
                    .as_widget()
                    .draw(tree, renderer, theme, style, layout, cursor, viewport);
            }
        }
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, M, Theme, Renderer>> {
        overlay::from_children(
            &mut self.groups,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, M: 'a> From<Columns<'a, M>> for Element<'a, M> {
    fn from(columns: Columns<'a, M>) -> Self {
        Element::new(columns)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_wide_page_has_two_columns() {
        assert!(!has_room_for_two(1040.0));
        assert!(has_room_for_two(1041.0));
    }

    #[test]
    fn groups_keep_their_order() {
        assert_eq!(spread(&[300.0, 100.0, 100.0, 100.0]), Some(1));
        assert_eq!(spread(&[100.0, 100.0, 100.0, 300.0]), Some(3));
        assert_eq!(spread(&[100.0]), None);
        assert_eq!(height(&[], None), 0.0);
        assert_eq!(height(&[100.0, 50.0, 60.0], Some(1)), 131.0);
        assert_eq!(height(&[100.0, 50.0, 60.0], None), 252.0);
    }
}
