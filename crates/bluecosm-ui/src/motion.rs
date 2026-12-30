//! Movement: values that glide from one number to another, and content that slides open.

use std::time::{Duration, Instant};

use iced::{
    Background, Color, Element, Event, Length, Point, Radians, Rectangle, Renderer, Shadow, Size,
    Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay,
        renderer::{Quad, Renderer as _, Style},
        widget::{Operation, Tree},
    },
    border::Radius,
    gradient::Linear,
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

/// A number that a spring pulls to where it belongs. It sets off softly, and if it is sent somewhere else
/// on its way, it keeps its speed and turns around like something with weight.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    from: f32,
    to: f32,
    /// How fast it was at the start, per second
    speed: f32,
    start: Instant,
    /// When it is so close to its place that nobody sees the rest
    length: Duration,
    pull: Pull,
}

/// How a spring pulls
#[derive(Debug, Clone, Copy)]
pub struct Pull {
    /// How long it would take to swing once, in seconds. It is almost there after half of that.
    pub time: f32,
    /// How much it is held back. Below 0.9 it goes a little too far and comes back.
    pub hold: f32,
}

impl Pull {
    /// What opens inside a menu. Everything below moves along, so it never goes too far.
    pub const FOLD: Self = Self::firm(0.34);

    pub const fn firm(time: f32) -> Self {
        Self { time, hold: 0.95 }
    }

    /// How fast it swings, and how fast that dies down
    fn swing(self) -> (f32, f32) {
        let all = std::f32::consts::TAU / self.time;
        (all * (1.0 - self.hold * self.hold).sqrt(), all * self.hold)
    }
}

impl Spring {
    /// What is left of the way when it stops. This is for shares; sizes in points are larger.
    const REST: f32 = 0.002;

    pub fn new(value: f32, pull: Pull) -> Self {
        Self {
            from: value,
            to: value,
            speed: 0.0,
            start: Instant::now(),
            length: Duration::ZERO,
            pull,
        }
    }

    pub fn fold(value: f32) -> Self {
        Self::new(value, Pull::FOLD)
    }

    /// Heads for a new value from wherever it is now, and as fast as it is now.
    pub fn go(&mut self, to: f32, now: Instant) {
        self.pull_to(to, self.pull, now);
    }

    /// The same with another spring
    pub fn pull_to(&mut self, to: f32, pull: Pull, now: Instant) {
        if to == self.to {
            return;
        }
        let (from, speed) = self.state(now);
        let rest = Self::REST * (from - to).abs().max(1.0);
        let (swing, fall) = pull.swing();
        let first = (from - to).abs();
        let most = first + (speed + fall * (from - to)).abs() / swing;
        let length = ((most / rest).ln() / fall).max(0.0);
        *self = Self {
            from,
            to,
            speed,
            start: now,
            length: Duration::from_secs_f32(length),
            pull,
        };
    }

    /// Is at a value at once.
    pub fn jump(&mut self, to: f32) {
        (self.from, self.to, self.speed) = (to, to, 0.0);
        self.length = Duration::ZERO;
    }

    pub fn to(self) -> f32 {
        self.to
    }

    pub fn at(self, now: Instant) -> f32 {
        self.state(now).0
    }

    /// Where it is, and how fast
    fn state(self, now: Instant) -> (f32, f32) {
        if !self.is_moving(now) {
            return (self.to, 0.0);
        }
        let passed = now.saturating_duration_since(self.start).as_secs_f32();
        let (swing, fall) = self.pull.swing();
        let away = self.from - self.to;
        let other = (self.speed + fall * away) / swing;
        let (sin, cos) = (swing * passed).sin_cos();
        let left = (-fall * passed).exp();
        let place = left * (away * cos + other * sin);
        let speed = left * swing * (other * cos - away * sin) - fall * place;
        (self.to + place, speed)
    }

    pub fn is_moving(self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) < self.length
    }
}

/// How far something is that happens only while something else goes from one share to another. It starts
/// and ends softly.
pub fn part(progress: f32, from: f32, to: f32) -> f32 {
    let part = ((progress - from) / (to - from)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// How far the soft edge reaches into something that opens
const SOFT: f32 = 44.0;

/// The edge that moves of something that opens
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

/// Covers content that is on its way in or out: all of it by `cover`, and more towards the edge that
/// moves, so that nothing is cut off there. `edge` is how strong that is.
pub fn veil(
    renderer: &mut Renderer,
    bounds: Rectangle,
    radius: Radius,
    surface: Color,
    (cover, edge): (f32, f32),
    side: Side,
) {
    let cover = cover.clamp(0.0, 1.0);
    let edge = mix(cover, 1.0, edge.clamp(0.0, 1.0));
    let (angle, length) = match side {
        Side::Top => (0.0, bounds.height),
        Side::Right => (0.5, bounds.width),
        Side::Bottom => (1.0, bounds.height),
        Side::Left => (1.5, bounds.width),
    };
    if edge <= 0.0 || length <= 0.0 {
        return;
    }
    let soft = SOFT.min(length * 0.9);
    // Where nothing else is covered, only the soft edge is drawn
    let (bounds, soft) = if cover > 0.0 {
        (bounds, soft / length)
    } else {
        let mut strip = bounds;
        match side {
            Side::Top | Side::Bottom => strip.height = soft,
            Side::Left | Side::Right => strip.width = soft,
        }
        match side {
            Side::Bottom => strip.y += bounds.height - soft,
            Side::Right => strip.x += bounds.width - soft,
            Side::Top | Side::Left => {}
        }
        (strip, 1.0)
    };
    let shade = Linear::new(Radians(angle * std::f32::consts::PI))
        .add_stop(0.0, surface.scale_alpha(cover))
        .add_stop(1.0 - soft, surface.scale_alpha(cover))
        .add_stop(1.0, surface.scale_alpha(edge));
    let quad = Quad {
        bounds,
        border: iced::border::rounded(radius),
        ..Quad::default()
    };
    renderer.fill_quad(quad, Background::from(shade));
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
    /// The corners of what it is in then
    corners: f32,
    back: Option<Back>,
    /// How far from the sides its veil stays
    clear: f32,
}

/// What content that slides open lies on. It grows with it, so its corners stay round.
#[derive(Debug, Clone, Copy)]
pub struct Back {
    pub color: Color,
    pub line: Color,
    pub shadow: Shadow,
    pub radius: f32,
    /// The room above it
    pub gap: f32,
    /// Whether it also gets wider, from its right end
    pub spreads: bool,
}

/// This with more room at both sides
fn bounds_with(bounds: Rectangle, more: f32) -> Rectangle {
    Rectangle {
        x: bounds.x - more,
        width: bounds.width + 2.0 * more,
        ..bounds
    }
}

impl<'a, M> Slide<'a, M> {
    pub fn new(content: impl Into<Element<'a, M>>, progress: f32, surface: Color) -> Self {
        Self {
            content: content.into(),
            progress,
            surface,
            aside: None,
            corners: 0.0,
            back: None,
            clear: 0.0,
        }
    }

    /// Keeps its veil out of the round corners of the menu that it is in.
    pub fn in_menu(mut self) -> Self {
        self.clear = 11.0;
        self
    }

    pub fn back(mut self, back: Back) -> Self {
        self.back = Some(back);
        self
    }

    /// Lets it come from this far beside its place. It has its whole height from the start, and stays in
    /// something with these corners.
    pub fn aside(mut self, from: f32, corners: f32) -> Self {
        self.aside = Some(from);
        self.corners = corners;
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
        let gap = self.back.map_or(0.0, |back| back.gap);
        let height = ((gap + size.height) * self.progress).round();
        let content = content.move_to(Point::new(0.0, gap));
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
        if let Some(aside) = self.aside {
            if self.progress >= 1.0 {
                draw(renderer);
                return;
            }
            // What has no corners to stay in may reach out to the side that it comes from
            let away = if self.corners > 0.0 { 0.0 } else { aside.abs() };
            let visible = bounds_with(layout.bounds(), away)
                .intersection(viewport)
                .unwrap_or(visible);
            renderer.with_layer(visible, |renderer| {
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    content,
                    cursor,
                    &visible,
                );
            });
            // A veil in the colour of the surface makes the content fade in
            renderer.with_layer(visible, |renderer| {
                let cover = (1.0 - self.progress, 0.0);
                veil(
                    renderer,
                    visible,
                    self.corners.into(),
                    self.surface,
                    cover,
                    Side::Bottom,
                );
            });
            return;
        }
        let bounds = layout.bounds();
        let gap = self.back.map_or(0.0, |back| back.gap.min(bounds.height));
        let width = match self.back {
            Some(back) if back.spreads => bounds.width * part(self.progress, 0.0, 0.7),
            _ => bounds.width,
        };
        let area = Rectangle {
            x: bounds.x + bounds.width - width,
            y: bounds.y + gap,
            width,
            height: bounds.height - gap,
        };
        if let Some(back) = self.back.filter(|_| area.height > 0.0) {
            let quad = Quad {
                bounds: area,
                border: iced::Border {
                    color: back.line,
                    width: if back.line.a > 0.0 { 1.0 } else { 0.0 },
                    radius: back.radius.min(area.height.min(width) / 2.0).into(),
                },
                shadow: Shadow {
                    color: back.shadow.color.scale_alpha(self.progress),
                    ..back.shadow
                },
                ..Quad::default()
            };
            renderer.fill_quad(quad, back.color);
        }
        if self.progress >= 1.0 {
            draw(renderer);
            return;
        }
        // The round corners are left out, since content can't be cut off along them
        let inside = match self.back {
            Some(back) => area.shrink(iced::padding::all(1).bottom(back.radius / 3.0)),
            None => area,
        };
        let Some(inside) = inside.intersection(&visible) else {
            return;
        };
        renderer.with_layer(inside, draw);
        renderer.with_layer(inside, |renderer| {
            let color = self.back.map_or(self.surface, |back| back.color);
            let cover = 1.0 - part(self.progress, 0.1, 0.8);
            let edge = 1.0 - part(self.progress, 0.7, 1.0);
            veil(
                renderer,
                inside.shrink([0.0, self.clear]),
                0.0.into(),
                color,
                (cover, edge),
                Side::Bottom,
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
    fn a_spring_keeps_its_speed_when_it_turns_around() {
        let start = Instant::now();
        let later = |milliseconds| start + Duration::from_millis(milliseconds);
        let mut spring = Spring::new(0.0, Pull::firm(0.3));
        assert!(!spring.is_moving(start));
        spring.go(1.0, start);
        assert!(spring.at(later(8)) < 0.05, "it sets off softly");
        let (place, speed) = spring.state(later(60));
        assert!(place > 0.1 && speed > 0.0);
        spring.go(0.0, later(60));
        assert!((spring.at(later(60)) - place).abs() < 1e-4);
        assert!(spring.at(later(64)) > place, "it can't stop at once");
        assert!(!spring.is_moving(later(1000)));
        assert_eq!(spring.at(later(1000)), 0.0);
    }

    #[test]
    fn only_a_loose_spring_goes_too_far() {
        let start = Instant::now();
        let most = |hold| {
            let mut spring = Spring::new(0.0, Pull { time: 0.3, hold });
            spring.go(1.0, start);
            let steps = (0..600).map(|step| spring.at(start + Duration::from_millis(step)));
            steps.fold(0.0, f32::max)
        };
        assert!(most(0.95) < 1.001);
        assert!(most(0.8) > 1.005 && most(0.8) < 1.03);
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
