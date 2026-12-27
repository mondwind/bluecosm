//! Movement: values that glide from one number to another, and content that slides open.

use std::time::{Duration, Instant};

use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay,
        renderer::{Quad, Renderer as _, Style},
        widget::{Operation, Tree},
    },
};

/// A number on its way from one value to another
#[derive(Debug, Clone, Copy)]
pub struct Motion {
    from: f32,
    to: f32,
    start: Instant,
    length: Duration,
}

impl Motion {
    pub fn new(value: f32, milliseconds: u64) -> Self {
        Self {
            from: value,
            to: value,
            start: Instant::now(),
            length: Duration::from_millis(milliseconds),
        }
    }

    /// Heads for a new value from wherever it is now.
    pub fn go(&mut self, to: f32, now: Instant) {
        if to != self.to {
            self.from = self.at(now);
            self.to = to;
            self.start = now;
        }
    }

    /// Is at a value at once.
    pub fn jump(&mut self, to: f32) {
        (self.from, self.to) = (to, to);
    }

    /// Starts over from another value.
    pub fn restart(&mut self, from: f32, to: f32, now: Instant) {
        (self.from, self.to, self.start) = (from, to, now);
    }

    pub fn at(self, now: Instant) -> f32 {
        let passed = now.saturating_duration_since(self.start).as_secs_f32();
        mix(self.from, self.to, ease(passed / self.length.as_secs_f32()))
    }

    pub fn is_moving(self, now: Instant) -> bool {
        self.from != self.to && now.saturating_duration_since(self.start) < self.length
    }
}

/// One thing at a time that shows more than the others, such as the row under the pointer or the
/// list that is open. The one before it glides back meanwhile.
#[derive(Debug, Clone)]
pub struct Shown<T> {
    now: Option<(T, Motion)>,
    before: Option<(T, Motion)>,
    length: u64,
}

impl<T: PartialEq> Shown<T> {
    pub fn new(milliseconds: u64) -> Self {
        Self {
            now: None,
            before: None,
            length: milliseconds,
        }
    }

    pub fn show(&mut self, thing: Option<T>, now: Instant) {
        if thing.as_ref() == self.current() {
            return;
        }
        // It may come back while it is still on its way out
        let (thing, start) = match (thing, self.before.take()) {
            (Some(thing), Some((before, motion))) if thing == before => {
                (Some(thing), motion.at(now))
            }
            (thing, _) => (thing, 0.0),
        };
        self.before = self.now.take().map(|(thing, mut motion)| {
            motion.go(0.0, now);
            (thing, motion)
        });
        self.now = thing.map(|thing| {
            let mut motion = Motion::new(start, self.length);
            motion.restart(start, 1.0, now);
            (thing, motion)
        });
    }

    pub fn current(&self) -> Option<&T> {
        self.now.as_ref().map(|(thing, _)| thing)
    }

    /// How much something shows, from 0 to 1
    pub fn at(&self, thing: &T, now: Instant) -> f32 {
        let both = self.now.iter().chain(&self.before);
        let mut found = both.filter(|(shown, _)| shown == thing);
        found.next().map_or(0.0, |(_, motion)| motion.at(now))
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let mut both = self.now.iter().chain(&self.before);
        both.any(|(_, motion)| motion.is_moving(now))
    }
}

pub fn mix(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress
}

/// Starts fast and settles softly: the curve cubic-bezier(.3, .7, .2, 1) of the design
fn ease(time: f32) -> f32 {
    if time <= 0.0 {
        return 0.0;
    } else if time >= 1.0 {
        return 1.0;
    }
    let bezier = |a: f32, b: f32, t: f32| {
        let rest = 1.0 - t;
        3.0 * rest * rest * t * a + 3.0 * rest * t * t * b + t * t * t
    };
    // The curve gives time and progress for t, so look for the t that belongs to this time
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let middle = f32::midpoint(low, high);
        if bezier(0.3, 0.2, middle) < time {
            low = middle;
        } else {
            high = middle;
        }
    }
    bezier(0.7, 1.0, low)
}

/// Content that slides open and fades in. At 0 it is closed, at 1 open.
pub struct Slide<'a, M> {
    content: Element<'a, M>,
    progress: f32,
    surface: Color,
    /// How far beside its place it starts, if it comes from there and not out of a line
    aside: Option<f32>,
}

impl<'a, M> Slide<'a, M> {
    pub fn new(content: impl Into<Element<'a, M>>, progress: f32, surface: Color) -> Self {
        Self {
            content: content.into(),
            progress,
            surface,
            aside: None,
        }
    }

    /// Lets it come from this far beside its place. It has its whole height from the start.
    pub fn aside(mut self, from: f32) -> Self {
        self.aside = Some(from);
        self
    }
}

impl<M> Widget<M, Theme, Renderer> for Slide<'_, M> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.content.as_widget().size().width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = content.size();
        if let Some(aside) = self.aside {
            let content = content.move_to(Point::new(aside * (1.0 - self.progress), 0.0));
            return layout::Node::with_children(size, vec![content]);
        }
        let height = (size.height * self.progress).round();
        layout::Node::with_children(Size::new(size.width, height), vec![content])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(content) = layout.children().next() {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                content,
                renderer,
                operation,
            );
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
        // What is still hidden can't be clicked
        let cursor = if cursor.is_over(layout.bounds()) {
            cursor
        } else {
            mouse::Cursor::Unavailable
        };
        // A stack stops listening once something before it has taken a click. A field in it would then
        // keep the cursor when another field is clicked, so what is in here isn't told.
        let mut messages = Vec::new();
        let mut inside = Shell::new(&mut messages);
        if let Some(content) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                content,
                cursor,
                renderer,
                clipboard,
                &mut inside,
                viewport,
            );
        }
        shell.merge(inside, |message| message);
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
        let (Some(visible), Some(content)) = (
            layout.bounds().intersection(viewport),
            layout.children().next(),
        ) else {
            return;
        };
        let draw = |renderer: &mut Renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                content,
                cursor,
                &visible,
            );
        };
        if self.progress >= 1.0 {
            draw(renderer);
            return;
        }
        renderer.with_layer(visible, draw);
        // A veil in the colour of the surface makes the content fade in
        renderer.with_layer(visible, |renderer| {
            // What comes from beside is in the hub, whose corners are round
            let radius = if self.aside.is_some() { 24.0 } else { 0.0 };
            let veil = Quad {
                bounds: visible,
                border: iced::border::rounded(radius),
                ..Quad::default()
            };
            renderer.fill_quad(veil, self.surface.scale_alpha(1.0 - self.progress));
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
        match layout.children().next() {
            Some(content) if cursor.is_over(layout.bounds()) => self
                .content
                .as_widget()
                .mouse_interaction(&tree.children[0], content, cursor, viewport, renderer),
            _ => mouse::Interaction::None,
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
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next()?,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, M: 'a> From<Slide<'a, M>> for Element<'a, M> {
    fn from(slide: Slide<'a, M>) -> Self {
        Element::new(slide)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eases_from_start_to_end() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        let steps: Vec<f32> = (0..=10).map(|step| ease(step as f32 / 10.0)).collect();
        assert!(steps.is_sorted());
        assert!(steps[3] > 0.5, "it starts fast");
    }

    #[test]
    fn turns_around_from_where_it_is() {
        let mut motion = Motion::new(0.0, 100);
        let start = Instant::now();
        assert!(!motion.is_moving(start));
        motion.go(1.0, start);
        let half = start + Duration::from_millis(50);
        assert!(motion.is_moving(half));
        let there = motion.at(half);
        motion.go(0.0, half);
        assert_eq!(motion.at(half), there);
        assert_eq!(motion.at(half + Duration::from_millis(100)), 0.0);
    }

    #[test]
    fn shows_one_thing_and_lets_the_last_one_go() {
        let start = Instant::now();
        let later = |milliseconds| start + Duration::from_millis(milliseconds);
        let mut shown = Shown::new(100);
        shown.show(Some("a"), start);
        assert_eq!(shown.at(&"a", later(100)), 1.0);
        shown.show(Some("b"), later(100));
        let half = shown.at(&"a", later(120));
        assert!(half > 0.0 && half < 1.0);
        shown.show(Some("a"), later(120));
        assert_eq!(shown.at(&"a", later(120)), half, "it turns around");
        assert_eq!(shown.at(&"a", later(220)), 1.0);
        assert_eq!(shown.at(&"b", later(220)), 0.0);
        assert!(!shown.is_moving(later(220)));
    }
}
