//! The dotted line. As a slider it is a solid bar for what is on, and dots for the rest.
//! As a mark it is a piece of a line that is solid when it is chosen and dotted when it isn't.

use crate::kit::IconExt as _;
use std::time::{Duration, Instant};

use iced::{
    Background, Color, Degrees, Element, Event, Length, Rectangle, Renderer, Shadow, Size, Theme,
    Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        svg::{self, Renderer as _, Svg},
        widget::{Tree, tree},
    },
    border,
    gradient::Linear,
    touch, window,
};

use crate::kit::Icon;
use crate::motion::{Motion, mix};
use crate::services::listen::Side;
use bluecosm_core::attempt::Line;

pub(crate) const HEIGHT: f32 = 32.0;
pub(crate) const BAR: f32 = 5.0;
/// While the pointer is on it
const BAR_ACTIVE: f32 = 8.0;
pub(crate) const DOT: f32 = 2.0;
/// From the middle of one dot to the middle of the next
pub(crate) const STEP: f32 = 6.0;
/// Between the end of the bar and the first dot
pub(crate) const GAP: f32 = 4.0;
/// The handle, which shows only while dragging
const HANDLE: Size = Size::new(3.0, 18.0);
/// The round knob of a line of hues, or of a day
const KNOB: f32 = 18.0;
/// How long the bar takes to another value, in milliseconds
const GLIDE: u64 = 450;
/// How long each ring grows, and how many there are
const RING: Duration = Duration::from_millis(550);
const RINGS: u32 = 2;

pub struct Dots<'a, M> {
    value: u32,
    max: u32,
    look: Look,
    bar: Color,
    dots: Color,
    handle: Color,
    /// A place on the line to know about, and the colour of the bar past it
    mark: Option<(u32, Color)>,
    /// Rings at one end of the line, since this moment
    ring: Option<(Side, Instant)>,
    /// Whether the wheel changes it. On a page, that scrolls the page instead.
    wheel: bool,
    on_change: Box<dyn Fn(u32) -> M + 'a>,
    /// When it is let go
    on_release: Option<M>,
}

/// What the line looks like
enum Look {
    Bar,
    /// A bar from the middle to either side
    Balance,
    /// All hues in a row, with a knob in the colour that is chosen
    Hues(Color),
    /// A day that is solid while the sun is up. The knob shows the sun or the moon.
    Day {
        light: (u32, u32),
        surface: Color,
        line: Color,
    },
}

struct State {
    dragging: bool,
    hovered: bool,
    /// Parts of a scroll step, which touchpads send
    scrolled: f32,
    /// How much of the line is on. It glides when something else changes the value.
    shown: Motion,
    now: Instant,
}

impl<'a, M> Dots<'a, M> {
    pub fn new(
        value: u32,
        max: u32,
        bar: Color,
        dots: Color,
        handle: Color,
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Self {
        Self {
            value: value.min(max),
            max: max.max(1),
            look: Look::Bar,
            bar,
            dots,
            handle,
            mark: None,
            ring: None,
            wheel: true,
            on_change: Box::new(on_change),
            on_release: None,
        }
    }

    pub fn released(self, on_release: Option<M>) -> Self {
        Self { on_release, ..self }
    }

    /// For a page that scrolls
    pub fn on_page(mut self) -> Self {
        self.wheel = false;
        self
    }

    /// Marks a place on the line. The bar has another colour past it.
    pub fn marked(mut self, value: u32, past: Color) -> Self {
        self.mark = Some((value, past));
        self
    }

    /// A line from one side to the other, with a mark in the middle
    pub fn balance(self) -> Self {
        Self {
            look: Look::Balance,
            ..self
        }
    }

    /// Shows that something comes from this end of the line.
    pub fn ringing(mut self, ring: Option<(Side, Instant)>) -> Self {
        self.ring = ring;
        self
    }

    fn share(&self) -> f32 {
        self.value as f32 / self.max as f32
    }

    /// A line to choose a hue in degrees. The knob has the colour of the hue.
    pub fn hues(hue: u32, knob: Color, on_change: impl Fn(u32) -> M + 'a) -> Self {
        Self {
            look: Look::Hues(knob),
            ..Self::new(hue, 359, knob, knob, knob, on_change).on_page()
        }
    }

    /// A day in minutes, with the times when it gets light and dark
    pub fn day(
        minute: u32,
        light: (u32, u32),
        [bar, dots, surface, line]: [Color; 4],
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Self {
        Self {
            look: Look::Day {
                light,
                surface,
                line,
            },
            ..Self::new(minute, 24 * 60 - 1, bar, dots, bar, on_change).on_page()
        }
    }

    /// Draws the hues and their knob.
    fn draw_hues(&self, renderer: &mut Renderer, bounds: Rectangle, knob: Color) {
        const LINE: f32 = 8.0;
        let steps = (0..=6u8).fold(Linear::new(Degrees(90.0)), |line, step| {
            let share = f32::from(step) / 6.0;
            line.add_stop(share, hsl(share * 360.0, 0.7, 0.56))
        });
        let area = Rectangle {
            y: bounds.center_y() - LINE / 2.0,
            height: LINE,
            ..bounds
        };
        let quad = Quad {
            bounds: area,
            border: border::rounded(LINE / 2.0),
            snap: false,
            ..Quad::default()
        };
        renderer.fill_quad(quad, Background::Gradient(steps.into()));
        self.draw_knob(renderer, bounds, knob, (Color::WHITE, 3.0));
    }

    fn draw_day(
        &self,
        renderer: &mut Renderer,
        bounds: Rectangle,
        light: (u32, u32),
        colors: (Color, Color),
    ) {
        let at = |minute: u32| bounds.width * minute as f32 / self.max as f32;
        let (rise, set) = (at(light.0), at(light.1));
        let count = (bounds.width / STEP) as u32;
        for index in 0..=count {
            let x = index as f32 * STEP;
            if x < rise - GAP || x > set + GAP {
                pill(renderer, bounds, x, Size::new(DOT, DOT), self.dots);
            }
        }
        pill(renderer, bounds, rise, Size::new(set - rise, BAR), self.bar);
        let knob = self.draw_knob(renderer, bounds, colors.0, (colors.1, 1.0));
        let icon = if (light.0..light.1).contains(&self.value) {
            Icon::Brightness
        } else {
            Icon::Dark
        };
        let icon = Svg::new(svg::Handle::from_memory(icon.bytes())).color(self.bar);
        let area = knob.shrink((KNOB - 12.0) / 2.0);
        // On top of the knob, which would otherwise be drawn after it
        renderer.with_layer(knob, |renderer| renderer.draw_svg(icon, area, area));
    }

    fn draw_knob(
        &self,
        renderer: &mut Renderer,
        bounds: Rectangle,
        fill: Color,
        (line, width): (Color, f32),
    ) -> Rectangle {
        let middle = bounds.width * self.value as f32 / self.max as f32;
        let area = Rectangle {
            x: bounds.x + middle - KNOB / 2.0,
            y: bounds.center_y() - KNOB / 2.0,
            width: KNOB,
            height: KNOB,
        };
        let quad = Quad {
            bounds: area,
            border: border::rounded(KNOB / 2.0).color(line).width(width),
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.3),
                offset: Vector::new(0.0, 1.0),
                blur_radius: 5.0,
            },
            snap: false,
        };
        renderer.fill_quad(quad, fill);
        area
    }

    fn draw_balance(&self, renderer: &mut Renderer, bounds: Rectangle, share: f32) {
        const TICK: Size = Size::new(2.0, 14.0);
        const KNOB: f32 = 12.0;
        for x in centered_dots(bounds.width) {
            let x = x - DOT / 2.0;
            pill(renderer, bounds, x, Size::new(DOT, DOT), self.dots);
        }
        let (middle, x) = (bounds.width / 2.0, bounds.width * share);
        let bar = Size::new((x - middle).abs(), BAR);
        pill(renderer, bounds, middle.min(x), bar, self.bar);
        let tick = middle - TICK.width / 2.0;
        pill(renderer, bounds, tick, TICK, self.dots);
        let knob = Size::new(KNOB, KNOB);
        pill(renderer, bounds, x - KNOB / 2.0, knob, self.handle);
    }

    /// A dot with rings that grow from it
    fn draw_ring(&self, renderer: &mut Renderer, bounds: Rectangle, now: Instant) {
        const DOT: f32 = 10.0;
        let Some((side, start)) = self.ring else {
            return;
        };
        let middle = match side {
            Side::Left => 0.0,
            Side::Right => bounds.width,
        };
        let dot = Size::new(DOT, DOT);
        pill(renderer, bounds, middle - DOT / 2.0, dot, self.bar);
        let passed = now.saturating_duration_since(start).as_secs_f32();
        let rings = passed / RING.as_secs_f32();
        if rings >= RINGS as f32 {
            return;
        }
        let size = DOT * mix(1.0, 3.0, rings.fract());
        let quad = Quad {
            bounds: Rectangle {
                x: bounds.x + middle - size / 2.0,
                y: bounds.center_y() - size / 2.0,
                width: size,
                height: size,
            },
            border: border::rounded(size / 2.0)
                .color(self.bar.scale_alpha(1.0 - rings.fract()))
                .width(2.0),
            snap: false,
            ..Quad::default()
        };
        renderer.fill_quad(quad, Color::TRANSPARENT);
    }

    fn change(&mut self, value: u32, state: &mut State, shell: &mut Shell<'_, M>) {
        if value != self.value {
            self.value = value;
            state.shown.jump(self.share());
            shell.publish((self.on_change)(value));
            shell.request_redraw();
        }
    }
}

/// A colour from its hue in degrees, and how strong and how light it is
pub fn hsl(hue: f32, saturation: f32, lightness: f32) -> Color {
    let strength = saturation * lightness.min(1.0 - lightness);
    let part = |offset: f32| {
        let place = (offset + hue / 30.0) % 12.0;
        lightness - strength * (place - 3.0).min(9.0 - place).clamp(-1.0, 1.0)
    };
    Color::from_rgb(part(0.0), part(8.0), part(4.0))
}

/// The hue of a colour in degrees. A grey has none.
pub fn hue(color: Color) -> Option<f32> {
    let Color { r, g, b, .. } = color;
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let range = high - low;
    if range < 0.004 {
        return None;
    }
    let sixth = if high == r {
        ((g - b) / range).rem_euclid(6.0)
    } else if high == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    Some(sixth * 60.0)
}

/// The value at this distance from the start of the line
pub(crate) fn value_at(x: f32, width: f32, max: u32) -> u32 {
    ((x / width).clamp(0.0, 1.0) * max as f32).round() as u32
}

/// Draws a bar with round ends, or a dot, around the middle of the line.
pub fn pill(renderer: &mut Renderer, line: Rectangle, x: f32, size: Size, color: Color) {
    renderer.fill_quad(
        Quad {
            bounds: Rectangle {
                x: line.x + x,
                y: line.center_y() - size.height / 2.0,
                ..Rectangle::with_size(size)
            },
            border: border::rounded(size.width.min(size.height) / 2.0),
            snap: false,
            ..Quad::default()
        },
        color,
    );
}

/// Where the dots go. They count from the far end, so they stay put while the bar moves.
fn dots(bar: f32, width: f32) -> impl Iterator<Item = f32> {
    let first = if bar > 0.0 { bar + GAP } else { DOT / 2.0 };
    (0..)
        .map(move |index| width - DOT / 2.0 - index as f32 * STEP)
        .take_while(move |x| *x >= first)
}

impl<M> Widget<M, Theme, Renderer> for Dots<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            dragging: false,
            hovered: false,
            scrolled: 0.0,
            shown: Motion::new(self.share(), GLIDE),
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
        let bounds = layout.bounds();
        let over = cursor.is_over(bounds);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = *now;
                if state.dragging {
                    state.shown.jump(self.share());
                } else {
                    state.shown.go(self.share(), *now);
                }
                let rings = self
                    .ring
                    .is_some_and(|(_, start)| now.saturating_duration_since(start) < RING * RINGS);
                if rings || state.shown.is_moving(*now) {
                    shell.request_redraw();
                }
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if over =>
            {
                state.dragging = true;
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. })
                if state.dragging =>
            {
                state.dragging = false;
                if let Some(message) = self.on_release.take() {
                    shell.publish(message);
                }
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. })
                if state.dragging => {}
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if over && self.wheel => {
                state.scrolled += match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 20.0,
                };
                let steps = state.scrolled.trunc();
                state.scrolled -= steps;
                let step = (self.max / 20).max(1) as f32;
                let value = (self.value as f32 + steps * step).clamp(0.0, self.max as f32);
                self.change(value as u32, state, shell);
                shell.capture_event();
                return;
            }
            _ => {
                if state.hovered != over {
                    state.hovered = over;
                    shell.request_redraw();
                }
                return;
            }
        }
        if state.dragging
            && let Some(position) = cursor.land().position()
        {
            let value = value_at(position.x - bounds.x, bounds.width, self.max);
            self.change(value, state, shell);
            shell.capture_event();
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
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let share = state.shown.at(state.now);
        match self.look {
            Look::Bar => {}
            Look::Balance => {
                self.draw_balance(renderer, bounds, share);
                return self.draw_ring(renderer, bounds, state.now);
            }
            Look::Hues(knob) => return self.draw_hues(renderer, bounds, knob),
            Look::Day {
                light,
                surface,
                line,
            } => return self.draw_day(renderer, bounds, light, (surface, line)),
        }
        let height = if state.dragging || state.hovered {
            BAR_ACTIVE
        } else {
            BAR
        };
        let bar = if share == 0.0 {
            0.0
        } else {
            (bounds.width * share).max(height)
        };
        for x in dots(bar, bounds.width) {
            let x = x - DOT / 2.0;
            pill(renderer, bounds, x, Size::new(DOT, DOT), self.dots);
        }
        if bar > 0.0 {
            pill(renderer, bounds, 0.0, Size::new(bar, height), self.bar);
        }
        if let Some((mark, past)) = self.mark {
            const TICK: Size = Size::new(2.0, 16.0);
            let mark = bounds.width * mark as f32 / self.max as f32;
            if bar > mark {
                pill(renderer, bounds, mark, Size::new(bar - mark, height), past);
            }
            pill(renderer, bounds, mark - TICK.width / 2.0, TICK, self.dots);
        }
        if state.dragging {
            let x = (bar - HANDLE.width / 2.0).clamp(0.0, bounds.width - HANDLE.width);
            pill(renderer, bounds, x, HANDLE, self.handle);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if tree.state.downcast_ref::<State>().dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

impl<'a, M: 'a> From<Dots<'a, M>> for Element<'a, M> {
    fn from(dots: Dots<'a, M>) -> Self {
        Element::new(dots)
    }
}

/// A piece of a line: solid when it is chosen, dotted when it isn't.
pub struct Mark {
    pub width: Length,
    pub height: f32,
    pub on: bool,
    pub bar: Color,
    pub dots: Color,
}

/// Dots for a short line, with the same space left at both ends
fn centered_dots(width: f32) -> impl Iterator<Item = f32> {
    let steps = ((width - DOT) / STEP).floor().max(0.0);
    let start = (width - steps * STEP) / 2.0;
    (0..=steps as u32).map(move |index| start + index as f32 * STEP)
}

impl<M> Widget<M, Theme, Renderer> for Mark {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Fixed(self.height))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.width, self.height)
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if self.on {
            pill(renderer, bounds, 0.0, bounds.size(), self.bar);
            return;
        }
        for x in centered_dots(bounds.width) {
            let x = x - DOT / 2.0;
            pill(renderer, bounds, x, Size::new(DOT, DOT), self.dots);
        }
    }
}

impl<'a, M: 'a> From<Mark> for Element<'a, M> {
    fn from(mark: Mark) -> Self {
        Element::new(mark)
    }
}

/// A dashed line for what can only be read, such as how far something has come
pub struct Progress {
    pub line: Line,
    /// The part that is filled, and the rest
    pub full: Color,
    pub empty: Color,
    /// From where on the line has another colour
    pub high: Option<(f32, Color)>,
}

impl Progress {
    /// About how long a dash is. All of them together fill the line.
    const DASH: f32 = 10.0;
    const GAP: f32 = 4.0;
    const HEIGHT: f32 = 3.0;

    /// How many dashes fit, and how long each is
    fn dashes(width: f32) -> (u32, f32) {
        let count = ((width + Self::GAP) / (Self::DASH + Self::GAP))
            .round()
            .max(1.0);
        (count as u32, (width + Self::GAP) / count - Self::GAP)
    }
}

impl<M> Widget<M, Theme, Renderer> for Progress {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(Self::HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Self::HEIGHT)
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let (count, dash) = Self::dashes(bounds.width);
        let filled = self.line.filled * bounds.width;
        for index in 0..count {
            let x = index as f32 * (dash + Self::GAP);
            let full = ((filled - x) / dash).clamp(0.0, 1.0);
            let color = match self.high {
                Some((high, color)) if x >= high * bounds.width => color,
                _ => self.full,
            };
            for (color, width) in [(self.empty, dash), (color, dash * full)] {
                let color = color.scale_alpha(self.line.shown);
                if width > 0.0 && color.a > 0.0 {
                    let size = Size::new(width, Self::HEIGHT);
                    pill(renderer, bounds, x, size, color);
                }
            }
        }
    }
}

/// A solid rounded progress bar for countdowns such as the Undo popup.
pub struct SolidProgress {
    pub filled: f32,
    pub shown: f32,
    pub full: Color,
    pub empty: Color,
}

impl SolidProgress {
    const HEIGHT: f32 = 3.0;
}

impl<M> Widget<M, Theme, Renderer> for SolidProgress {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(Self::HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Self::HEIGHT)
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let empty = self.empty.scale_alpha(self.shown);
        if empty.a > 0.0 {
            pill(renderer, bounds, 0.0, bounds.size(), empty);
        }
        let width = (self.filled.clamp(0.0, 1.0) * bounds.width).max(0.0);
        let full = self.full.scale_alpha(self.shown);
        if width > 0.0 && full.a > 0.0 {
            pill(renderer, bounds, 0.0, Size::new(width, Self::HEIGHT), full);
        }
    }
}

impl<'a, M: 'a> From<SolidProgress> for Element<'a, M> {
    fn from(progress: SolidProgress) -> Self {
        Element::new(progress)
    }
}

/// How full something is that can only be read: a line for what is there, and dashes for the rest. It fills
/// up when it is new.
pub struct Level {
    pub filled: f32,
    pub full: Color,
    pub empty: Color,
}

struct LevelState {
    filled: Motion,
    now: Instant,
}

impl Level {
    /// How long it takes to another level, in milliseconds
    const FILL: u64 = 700;
}

impl<M> Widget<M, Theme, Renderer> for Level {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<LevelState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(LevelState {
            filled: Motion::new(0.0, Self::FILL),
            now: Instant::now(),
        })
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<LevelState>();
            state.now = *now;
            state.filled.go(self.filled, *now);
            if state.filled.is_moving(*now) {
                shell.request_redraw();
            }
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(Progress::HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Progress::HEIGHT)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<LevelState>();
        let filled = state.filled.at(state.now);
        // Something that is almost empty is still there
        let full = (filled * bounds.width).clamp(Progress::HEIGHT, bounds.width);
        let size = Size::new(full, Progress::HEIGHT);
        pill(renderer, bounds, 0.0, size, self.full);
        let (count, dash) = Progress::dashes(bounds.width);
        for index in 0..count {
            let x = index as f32 * (dash + Progress::GAP);
            let start = x.max(full + Progress::GAP);
            let size = Size::new(x + dash - start, Progress::HEIGHT);
            if size.width >= Progress::HEIGHT {
                pill(renderer, bounds, start, size, self.empty);
            }
        }
    }
}

impl<'a, M: 'a> From<Level> for Element<'a, M> {
    fn from(level: Level) -> Self {
        Element::new(level)
    }
}

impl<'a, M: 'a> From<Progress> for Element<'a, M> {
    fn from(progress: Progress) -> Self {
        Element::new(progress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_value_under_the_pointer() {
        assert_eq!(value_at(-5.0, 200.0, 100), 0);
        assert_eq!(value_at(100.0, 200.0, 100), 50);
    }

    #[test]
    fn knows_the_hue_of_a_colour() {
        for degrees in [0.0, 45.0, 120.0, 215.0, 330.0] {
            let found = hue(hsl(degrees, 0.7, 0.55)).unwrap();
            assert!((found - degrees).abs() < 0.5, "{found}");
        }
        assert_eq!(hue(Color::from_rgb(0.5, 0.5, 0.5)), None);
        assert_eq!(hsl(0.0, 1.0, 0.5), Color::from_rgb(1.0, 0.0, 0.0));
    }

    #[test]
    fn dots_fill_only_the_rest_and_stay_put() {
        let short: Vec<f32> = dots(50.0, 200.0).collect();
        let long: Vec<f32> = dots(100.0, 200.0).collect();
        assert!(short.iter().all(|x| *x >= 54.0));
        assert_eq!(long, short[..long.len()]);
        assert_eq!(dots(200.0, 200.0).count(), 0);
    }

    #[test]
    fn dashes_fill_the_line() {
        for width in [5.0, 90.0, 252.0, 509.0] {
            let (count, dash) = Progress::dashes(width);
            let all = count as f32 * (dash + Progress::GAP) - Progress::GAP;
            assert!((all - width).abs() < 0.01, "{width} {all}");
        }
    }

    #[test]
    fn short_lines_have_their_dots_in_the_middle() {
        assert_eq!(
            centered_dots(24.0).collect::<Vec<_>>(),
            [3.0, 9.0, 15.0, 21.0]
        );
    }
}
