//! Lays out the groups of a page in a single scrollable column, separated by thin horizontal lines.

use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay,
        renderer::{Quad, Renderer as _, Style},
        widget::{Operation, Tree},
    },
};

/// The room above and below each separator line
const GAP: f32 = 10.0;

pub struct Columns<'a, M> {
    groups: Vec<Element<'a, M>>,
    line: Color,
}

impl<'a, M> Columns<'a, M> {
    pub fn new(groups: Vec<Element<'a, M>>, line: Color) -> Self {
        Self { groups, line }
    }
}

/// Total height of stacked groups with separator lines between them
fn height(heights: &[f32]) -> f32 {
    let lines = heights.len().saturating_sub(1) as f32;
    heights.iter().sum::<f32>() + lines * (GAP * 2.0 + 1.0)
}

impl<M> Widget<M, Theme, Renderer> for Columns<'_, M> {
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
        let room = layout::Limits::new(Size::ZERO, Size::new(whole, f32::INFINITY));
        let nodes: Vec<layout::Node> = self
            .groups
            .iter_mut()
            .zip(&mut tree.children)
            .map(|(group, tree)| group.as_widget_mut().layout(tree, renderer, &room))
            .collect();
        let heights: Vec<f32> = nodes.iter().map(|node| node.size().height).collect();
        let mut y = 0.0;
        let nodes = nodes
            .into_iter()
            .enumerate()
            .map(|(index, node)| {
                if index > 0 {
                    y += GAP * 2.0 + 1.0;
                }
                let place = Point::new(0.0, y);
                y += node.size().height;
                node.move_to(place)
            })
            .collect();
        layout::Node::with_children(Size::new(whole, height(&heights)), nodes)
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
        for (index, group) in layout.children().map(|layout| layout.bounds()).enumerate() {
            if index > 0 {
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle {
                            y: group.y - GAP - 1.0,
                            height: 1.0,
                            ..group
                        },
                        ..Quad::default()
                    },
                    self.line,
                );
            }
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
    fn stacks_groups_vertically_with_separators() {
        assert_eq!(height(&[]), 0.0);
        assert_eq!(height(&[100.0]), 100.0);
        assert_eq!(height(&[100.0, 50.0, 60.0]), 252.0);
    }
}
