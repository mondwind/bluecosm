//! A list or a row whose entries glide to their new places. One that is new fades in while the others make
//! room for it, and when one goes, the others close the gap.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher as _},
    time::Instant,
};

use iced::{
    Alignment, Color, Element, Event, Length, Padding, Point, Rectangle, Renderer, Size, Theme,
    Vector,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget,
        layout::{self, flex},
        mouse,
        renderer::{Quad, Style},
        widget::{Operation, Tree, tree},
    },
    window,
};

use bluecosm_ui::motion::{Motion, Pull, Spring, part};

const GLIDE: Pull = Pull {
    time: 0.42,
    hold: 0.85,
};
const FADE: u64 = 420;
/// A new one waits for this part of that, until the others are out of its way
const WAITS: f32 = 0.8;

pub struct Flow<'a, M> {
    keys: Vec<u64>,
    entries: Vec<Element<'a, M>>,
    is_row: bool,
    spacing: f32,
    /// What lies behind it, which new entries fade in from
    surface: Color,
}

/// What tells an entry from the others, also after it moved. Two that are the same count as one, so what
/// is made of words that can be there twice needs more than them.
pub fn key(of: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    of.hash(&mut hasher);
    hasher.finish()
}

impl<'a, M: 'a> Flow<'a, M> {
    pub fn column(surface: Color, entries: impl Iterator<Item = (u64, Element<'a, M>)>) -> Self {
        let (keys, entries) = entries.unzip();
        Self {
            keys,
            entries,
            is_row: false,
            spacing: 0.0,
            surface,
        }
    }

    pub fn row(
        surface: Color,
        spacing: f32,
        entries: impl Iterator<Item = (u64, Element<'a, M>)>,
    ) -> Self {
        Self {
            is_row: true,
            spacing,
            ..Self::column(surface, entries)
        }
    }
}

struct Entry {
    /// Its place in the list
    at: Point,
    /// How far it still is from there
    away: (Spring, Spring),
    shown: Motion,
}

impl Entry {
    fn away(&self, now: Instant) -> Vector {
        Vector::new(self.away.0.at(now), self.away.1.at(now))
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.away.0.is_moving(now) || self.away.1.is_moving(now) || self.shown.is_moving(now)
    }

    /// Has a new place, and sets off to it from where it is now.
    fn go(&mut self, to: Point, now: Instant) {
        if to == self.at {
            return;
        }
        let from = self.at + self.away(now) - to;
        self.at = to;
        for (away, from) in [(&mut self.away.0, from.x), (&mut self.away.1, from.y)] {
            away.jump(from);
            away.go(0.0, now);
        }
    }
}

struct State {
    keys: Vec<u64>,
    entries: HashMap<u64, Entry>,
    now: Instant,
    /// Whether it has been on screen. What is there from the start doesn't fade in.
    is_shown: bool,
}

impl<M> Widget<M, Theme, Renderer> for Flow<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            keys: self.keys.clone(),
            entries: HashMap::new(),
            now: Instant::now(),
            is_shown: false,
        })
    }

    fn children(&self) -> Vec<Tree> {
        self.entries.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        if state.keys != self.keys {
            // Each entry keeps what it knows, such as whether the pointer is on it
            let keys = std::mem::replace(&mut state.keys, self.keys.clone());
            let mut trees: HashMap<_, _> = keys.into_iter().zip(tree.children.drain(..)).collect();
            let entries = self.keys.iter().zip(&self.entries);
            tree.children = entries
                .map(|(key, entry)| trees.remove(key).unwrap_or_else(|| Tree::new(entry)))
                .collect();
        }
        tree.diff_children(&self.entries);
    }

    fn size(&self) -> Size<Length> {
        Size::new(
            if self.is_row {
                Length::Shrink
            } else {
                Length::Fill
            },
            Length::Shrink,
        )
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let (axis, width) = if self.is_row {
            (flex::Axis::Horizontal, Length::Shrink)
        } else {
            (flex::Axis::Vertical, Length::Fill)
        };
        flex::resolve(
            axis,
            renderer,
            limits,
            width,
            Length::Shrink,
            Padding::ZERO,
            self.spacing,
            Alignment::Start,
            &mut self.entries,
            &mut tree.children,
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let entries = self.entries.iter_mut().zip(&mut tree.children);
        for ((entry, tree), layout) in entries.zip(layout.children()) {
            let entry = entry.as_widget_mut();
            entry.operate(tree, layout, renderer, operation);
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
        let entries = self.entries.iter_mut().zip(&mut tree.children);
        for ((entry, tree), layout) in entries.zip(layout.children()) {
            entry.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return;
        };
        let state = tree.state.downcast_mut::<State>();
        state.now = *now;
        let start = layout.bounds().position();
        state.entries.retain(|key, _| self.keys.contains(key));
        for (key, layout) in self.keys.iter().zip(layout.children()) {
            let at = Point::ORIGIN + (layout.bounds().position() - start);
            let entry = state.entries.entry(*key).or_insert_with(|| {
                let mut shown = Motion::new(1.0, FADE);
                if state.is_shown {
                    shown.restart(0.0, 1.0, *now);
                }
                Entry {
                    at,
                    away: (Spring::new(0.0, GLIDE), Spring::new(0.0, GLIDE)),
                    shown,
                }
            });
            entry.go(at, *now);
        }
        state.is_shown = true;
        if state.entries.values().any(|entry| entry.is_moving(*now)) {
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
        let now = state.now;
        let entries = self.keys.iter().zip(&self.entries).zip(&tree.children);
        let entries = entries.zip(layout.children());
        let mut entries: Vec<_> = entries
            .map(|(((key, content), tree), layout)| {
                let entry = state.entries.get(key);
                let entry = entry.filter(|entry| entry.is_moving(now));
                let away = entry.map_or(Vector::ZERO, |entry| entry.away(now));
                (away, entry, content, tree, layout)
            })
            .collect();
        // What goes the farthest lies on top, since that is what somebody moved
        let far = |away: Vector| away.x.abs() + away.y.abs();
        entries.sort_by(|one, other| far(one.0).total_cmp(&far(other.0)));
        for (away, entry, content, tree, layout) in entries {
            // It thinks that it is in its place already
            let visible = *viewport - away;
            let Some(area) = layout.bounds().intersection(&visible) else {
                continue;
            };
            let draw = |renderer: &mut Renderer| {
                let content = content.as_widget();
                content.draw(tree, renderer, theme, style, layout, cursor, &visible);
            };
            let Some(entry) = entry else {
                draw(renderer);
                continue;
            };
            // What moves can lie over others for a moment
            renderer.with_translation(away, |renderer| {
                renderer.with_layer(area, draw);
                let veil = 1.0 - part(entry.shown.at(now), WAITS, 1.0);
                if veil > 0.0 {
                    renderer.with_layer(area, |renderer| {
                        let quad = Quad {
                            bounds: area,
                            ..Quad::default()
                        };
                        renderer.fill_quad(quad, self.surface.scale_alpha(veil));
                    });
                }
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
        let entries = self.entries.iter().zip(&tree.children);
        let interactions = entries
            .zip(layout.children())
            .map(|((entry, tree), layout)| {
                let entry = entry.as_widget();
                entry.mouse_interaction(tree, layout, cursor, viewport, renderer)
            });
        interactions.max().unwrap_or_default()
    }
}

impl<'a, M: 'a> From<Flow<'a, M>> for Element<'a, M> {
    fn from(flow: Flow<'a, M>) -> Self {
        Element::new(flow)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn an_entry_sets_off_from_where_it_is() {
        let now = Instant::now();
        let mut entry = Entry {
            at: Point::new(0.0, 32.0),
            away: (Spring::new(0.0, GLIDE), Spring::new(0.0, GLIDE)),
            shown: Motion::new(1.0, FADE),
        };
        entry.go(Point::new(0.0, 64.0), now);
        assert_eq!(entry.away(now), Vector::new(0.0, -32.0));
        let later = now + Duration::from_millis(80);
        let before = entry.at + entry.away(later);
        entry.go(Point::new(0.0, 0.0), later);
        let after = entry.at + entry.away(later);
        assert!(before.distance(after) < 0.01);
        assert!(!entry.is_moving(later + Duration::from_secs(2)));
    }
}
