//! The dock itself: where everything is, and what draws it. Icons lift under the pointer, lines for
//! windows glide, and a dock that hides shrinks to those lines.

use bluecosm_ui::kit::IconExt as _;
use std::{collections::HashMap, time::Instant};

use bluecosm_core::desktop::dock::Edge;
use bluecosm_ui::apps::Picture;
use bluecosm_ui::kit::{Colors, Icon, over};
use bluecosm_ui::motion::{Motion, mix, part};
use bluecosm_ui::widgets::blur::{rounded_region, submit as submit_blur};
use bluecosm_ui::widgets::switch::between;
use iced::{
    Border, Color, Element, Event, Font, Length, Point, Rectangle, Renderer, Shadow, Size, Theme,
    Vector,
    advanced::{
        Clipboard, Layout, Shell, Text, Widget,
        image::{self, Renderer as _},
        layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        svg::{Renderer as _, Svg},
        text::{self, Renderer as _},
        widget::{Operation, Tree, tree},
    },
    alignment, border, touch, window,
};
use iced_exwlshell::{InputRegionActions, IntoRegionAction as _};

/// The sizes of the design, for icons of 44 points
const ICON: f32 = 44.0;
const CELL: f32 = 53.0;
/// From the edge of the dock to its first cell
const START: f32 = 7.0;
/// The line before the button for all apps, with the room around it
const LINE: f32 = 17.0;
const END: f32 = 11.0;
/// From the side that is at the edge of the screen: to the lines, and to the icons
const LINES: f32 = 7.0;
const ICONS: f32 = 15.0;
const THICK: f32 = 68.0;
/// What is left of a hidden dock: how thick it is, and the room of an app with windows in it
const STRIP: f32 = 14.0;
const STRIP_CELL: f32 = 30.0;
const STRIP_END: f32 = 12.0;
/// How far an icon lifts
const LIFT: f32 = 3.0;
/// The lines for windows
const NARROW: f32 = 7.0;
const WIDE: f32 = 13.0;
const LINE_THICK: f32 = 3.0;
const BETWEEN: f32 = 2.0;
const MOST_LINES: usize = 4;
/// The line that fills while an app starts, or while it does something that takes long
const FULL: f32 = 36.0;

/// How the dock is set up on one display
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Setting {
    pub edge: Edge,
    /// The size of icons, if there is room
    pub icon: f32,
    /// From the edge of the screen
    pub gap: f32,
    pub extends: bool,
    /// How far it is hidden, from 0 to 1
    pub hidden: f32,
}

/// An app in the dock
#[derive(Debug, Clone)]
pub struct Cell {
    pub key: String,
    /// How much of its room it has, from 0 to 1. It grows when it comes.
    pub shown: f32,
    pub picture: Option<Picture>,
    /// For each window, whether it is the one in use
    pub windows: Vec<bool>,
    /// How far something is, from 0 to 1. It has the place of the lines.
    pub progress: Option<f32>,
    pub count: u32,
    /// Whether it can't do anything with what is held over it
    pub is_faded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    App(usize),
    /// The button for all apps
    All,
    /// Somewhere else on the dock
    Back,
    /// What the dock shows next to an app
    Beside,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Point(Option<Target>),
    /// Also says where the middle of it is along the dock
    Press(Target, Button, f32),
}

/// Where everything is, along the edge of the screen
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    setting: Setting,
    /// The size of one point of the design
    unit: f32,
    /// The background
    start: f32,
    length: f32,
    /// The start of each app and of the button, and how long they are
    cells: Vec<(f32, f32)>,
    all: (f32, f32),
}

impl Plan {
    /// `room` is how long the edge of the screen is.
    pub fn new(cells: &[Cell], setting: Setting, room: f32) -> Self {
        let hidden = setting.hidden;
        let lengths = |unit: f32| {
            let cells = cells.iter().map(move |cell| {
                let strip = if cell.windows.is_empty() {
                    0.0
                } else {
                    STRIP_CELL
                };
                cell.shown * mix(CELL * unit, strip, hidden)
            });
            let start = mix(START * unit, STRIP_END, hidden);
            let end = mix(END * unit, STRIP_END, hidden);
            let all = (LINE + ICON) * unit * (1.0 - hidden);
            (cells, start, end, all)
        };
        let whole = |unit| {
            let (cells, start, end, all) = lengths(unit);
            start + cells.sum::<f32>() + all + end
        };
        let most = (room - 2.0 * setting.gap.max(8.0)).max(1.0);
        let wanted = setting.icon / ICON;
        let shown: f32 = cells.iter().map(|cell| cell.shown).sum();
        let full = (START + END + LINE + ICON + CELL * shown) * wanted;
        // With more apps than fit, all get smaller
        let unit = wanted * (most / full).min(1.0);
        let length = whole(unit).max(STRIP_CELL + 2.0 * STRIP_END);
        let start = (room - length) / 2.0;
        let (each, before, _, all) = lengths(unit);
        let mut at = start + before;
        let cells = each.map(|length| {
            let cell = (at, length);
            at += length;
            cell
        });
        let cells = cells.collect();
        Self {
            setting,
            unit,
            start,
            length,
            cells,
            all: (at + all * LINE / (LINE + ICON), all * ICON / (LINE + ICON)),
        }
    }

    /// How thick it is, without its gap
    pub fn thickness(&self) -> f32 {
        mix(THICK * self.unit, STRIP, self.setting.hidden)
    }

    /// The middle of an app, along the edge
    pub fn middle(&self, app: usize) -> Option<f32> {
        let (start, length) = self.cells.get(app)?;
        Some(start + length / 2.0)
    }

    pub fn middle_of_all(&self) -> f32 {
        self.all.0 + self.all.1 / 2.0
    }

    /// Where it is on a screen
    pub fn on_screen(&self, screen: Size, reach: f32) -> Rectangle {
        self.area(screen, (self.start, self.length), (0.0, reach))
    }

    /// The room from the edge of the screen to its inner side
    pub fn reach(&self) -> f32 {
        self.gap() + self.thickness()
    }

    fn gap(&self) -> f32 {
        self.setting.gap * (1.0 - self.setting.hidden)
    }

    /// An area of the surface: along the edge, and how far from it
    fn area(
        &self,
        surface: Size,
        (along, length): (f32, f32),
        (far, thick): (f32, f32),
    ) -> Rectangle {
        let (at, size) = match self.setting.edge {
            Edge::Bottom => (
                Point::new(along, surface.height - far - thick),
                Size::new(length, thick),
            ),
            Edge::Top => (Point::new(along, far), Size::new(length, thick)),
            Edge::Left => (Point::new(far, along), Size::new(thick, length)),
            Edge::Right => (
                Point::new(surface.width - far - thick, along),
                Size::new(thick, length),
            ),
        };
        Rectangle::new(at, size)
    }

    fn whole(&self, surface: Size) -> Rectangle {
        let along = if self.setting.extends && self.setting.hidden < 0.5 {
            (0.0, room(self.setting.edge, surface))
        } else {
            (self.start, self.length)
        };
        self.area(surface, along, (self.gap(), self.thickness()))
    }

    /// The dock and what is between it and the edge, so that the pointer can be thrown there
    fn hit(&self, surface: Size) -> Rectangle {
        let along = if self.setting.extends {
            (0.0, room(self.setting.edge, surface))
        } else {
            (self.start, self.length)
        };
        self.area(surface, along, (0.0, self.reach()))
    }

    fn icon(&self, surface: Size, cell: usize, lift: f32) -> Option<Rectangle> {
        let (start, length) = *self.cells.get(cell)?;
        // A cell that comes or goes takes its icon along
        let size = (ICON * self.unit).min(length.max(0.0) * ICON / CELL);
        let size = mix(size, ICON * self.unit * 0.5, self.setting.hidden);
        let far =
            self.gap() + mix(ICONS * self.unit, -ICON * self.unit, self.setting.hidden) + lift;
        let along = (start + (length - size) / 2.0, size);
        Some(self.area(surface, along, (far, size)))
    }

    fn lines(&self, surface: Size, cell: usize, width: f32, lift: f32) -> Option<Rectangle> {
        let (start, length) = *self.cells.get(cell)?;
        let along = (start + (length - width) / 2.0, width);
        let far = mix(
            LINES * self.unit,
            (STRIP - LINE_THICK) / 2.0,
            self.setting.hidden,
        );
        Some(self.area(surface, along, (self.gap() + far + lift, LINE_THICK)))
    }

    pub fn under(&self, surface: Size, at: Point) -> Option<Target> {
        if !self.hit(surface).contains(at) {
            return None;
        }
        let along = if self.setting.edge.is_side() {
            at.y
        } else {
            at.x
        };
        let is_in = |(start, length): &(f32, f32)| (*start..start + length).contains(&along);
        if let Some(app) = self.cells.iter().position(is_in) {
            return Some(Target::App(app));
        }
        Some(if is_in(&self.all) {
            Target::All
        } else {
            Target::Back
        })
    }
}

/// How long the edge is that the dock is at
fn room(edge: Edge, surface: Size) -> f32 {
    if edge.is_side() {
        surface.height
    } else {
        surface.width
    }
}

pub struct Bar<M> {
    pub cells: Vec<Cell>,
    pub setting: Setting,
    pub kit: Colors,
    /// What it is made of, which can be a colour of its own
    pub color: Color,
    /// How much of what is behind the dock it covers
    pub opacity: f32,
    /// The app that something is held over
    pub held: Option<usize>,
    /// What is shown next to an app. The pointer can go there.
    pub beside: Option<Rectangle>,
    pub on: Box<dyn Fn(Action) -> M>,
}

struct State {
    pointed: Option<Target>,
    apps: HashMap<String, Moving>,
    all: Motion,
    now: Instant,
}

/// What moves about an app
struct Moving {
    lift: Motion,
    /// How wide the line of each window is, also of those that are gone
    lines: Vec<Motion>,
    /// Whether it shows progress in their place
    progress: Motion,
    /// The last progress that it showed
    done: f32,
    fade: Motion,
}

impl Moving {
    fn new(cell: &Cell) -> Self {
        let lines = cell.windows.iter().map(|_| Motion::new(0.0, 260));
        Self {
            lift: Motion::new(0.0, 200),
            lines: lines.take(MOST_LINES).collect(),
            progress: Motion::new(0.0, 240),
            done: 0.0,
            fade: Motion::new(1.0, 200),
        }
    }

    fn all(&self) -> impl Iterator<Item = &Motion> {
        [&self.lift, &self.progress, &self.fade]
            .into_iter()
            .chain(&self.lines)
    }

    fn follow(&mut self, cell: &Cell, is_up: bool, now: Instant) {
        self.lift.go(f32::from(u8::from(is_up)), now);
        self.fade.go(if cell.is_faded { 0.28 } else { 1.0 }, now);
        let shows = cell.progress.is_some();
        self.progress.go(f32::from(u8::from(shows)), now);
        self.done = cell.progress.unwrap_or(self.done);
        let windows = cell.windows.iter().take(MOST_LINES);
        let count = windows.len();
        for _ in self.lines.len()..count {
            self.lines.push(Motion::new(0.0, 260));
        }
        for (line, is_active) in self.lines.iter_mut().zip(windows) {
            line.go(if *is_active { WIDE } else { NARROW }, now);
        }
        for line in self.lines.iter_mut().skip(count) {
            line.go(0.0, now);
        }
        while self.lines.len() > count
            && self
                .lines
                .last()
                .is_some_and(|line| !line.is_moving(now) && line.at(now) <= 0.0)
        {
            self.lines.pop();
        }
    }
}

impl<M> Bar<M> {
    fn plan(&self, surface: Size) -> Plan {
        Plan::new(&self.cells, self.setting, room(self.setting.edge, surface))
    }

    fn under(&self, surface: Size, at: Point) -> Option<Target> {
        let plan = self.plan(surface);
        let dock = plan.under(surface, at);
        dock.or_else(|| self.way(surface).contains(at).then_some(Target::Beside))
    }

    /// What is shown next to an app, and the way there
    fn way(&self, surface: Size) -> Rectangle {
        let Some(beside) = self.beside else {
            return Rectangle::default();
        };
        beside.union(&{
            let dock = self.plan(surface).hit(surface);
            // As wide as what it leads to, and up to the dock
            if self.setting.edge.is_side() {
                Rectangle {
                    y: beside.y,
                    height: beside.height,
                    ..dock
                }
            } else {
                Rectangle {
                    x: beside.x,
                    width: beside.width,
                    ..dock
                }
            }
        })
    }
}

fn is_same_app(one: Option<Target>, other: usize) -> bool {
    one == Some(Target::App(other))
}

impl<M> Widget<M, Theme, Renderer> for Bar<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            pointed: None,
            apps: HashMap::new(),
            all: Motion::new(0.0, 200),
            now: Instant::now(),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn operate(
        &mut self,
        _: &mut Tree,
        layout: Layout<'_>,
        _: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let bounds = layout.bounds();
        let surface = bounds.size();
        let plan = self.plan(surface);
        // Everything else lets clicks through to the windows behind it
        let dock = plan.hit(surface);
        let areas = [dock, self.way(surface)];
        let areas = areas.into_iter().filter(|area| area.width > 0.0);
        let areas = areas.filter_map(|area| area.to_add().ok());
        operation.custom(None, bounds, &mut InputRegionActions(areas.collect()));

        let (_, blurs) = self.kit.panel_glass(self.opacity);
        let regions = if blurs {
            let (area, radius) = self.back_geometry(&plan, surface);
            rounded_region(area, radius)
        } else {
            Vec::new()
        };
        submit_blur(operation, bounds, regions);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let surface = layout.bounds().size();
        let mut point = |state: &mut State, target| {
            if state.pointed != target {
                state.pointed = target;
                shell.publish((self.on)(Action::Point(target)));
                shell.request_redraw();
            }
        };
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let is_moving = |state: &State| {
                    let mut apps = state.apps.values().flat_map(Moving::all);
                    state.all.is_moving(state.now) || apps.any(|motion| motion.is_moving(state.now))
                };
                // Asks about the moment on screen, so the end of a movement gets drawn too
                let was_moving = is_moving(state);
                state.now = *now;
                for (index, cell) in self.cells.iter().enumerate() {
                    let app = state
                        .apps
                        .entry(cell.key.clone())
                        .or_insert_with(|| Moving::new(cell));
                    let is_up = is_same_app(state.pointed, index) || self.held == Some(index);
                    app.follow(cell, is_up && !cell.is_faded, *now);
                }
                if state.apps.len() > self.cells.len() {
                    let is_there = |key: &String| self.cells.iter().any(|cell| cell.key == *key);
                    state.apps.retain(|key, _| is_there(key));
                }
                let is_up = state.pointed == Some(Target::All);
                state.all.go(f32::from(u8::from(is_up)), *now);
                if was_moving || is_moving(state) {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                point(state, self.under(surface, *position));
            }
            Event::Mouse(mouse::Event::CursorLeft) => point(state, None),
            Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                let button = match button {
                    mouse::Button::Left => Button::Left,
                    mouse::Button::Middle => Button::Middle,
                    mouse::Button::Right => Button::Right,
                    _ => return,
                };
                let target = state.pointed.filter(|target| *target != Target::Beside);
                if let Some(target) = target {
                    let plan = self.plan(surface);
                    let at = match target {
                        Target::App(app) => plan.middle(app),
                        _ => Some(plan.middle_of_all()),
                    };
                    let at = at.unwrap_or_default();
                    shell.publish((self.on)(Action::Press(target, button, at)));
                    shell.capture_event();
                }
            }
            Event::Touch(touch::Event::FingerPressed { position, .. }) => {
                let plan = self.plan(surface);
                if let Some(target) = plan.under(surface, *position) {
                    let at = if let Target::App(app) = target {
                        plan.middle(app).unwrap_or_default()
                    } else {
                        0.0
                    };
                    shell.publish((self.on)(Action::Press(target, Button::Left, at)));
                    shell.capture_event();
                }
            }
            _ => {}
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
        let surface = layout.bounds().size();
        let plan = self.plan(surface);
        let hidden = self.setting.hidden;
        self.draw_back(renderer, &plan, surface);
        // Icons go behind the edge when it hides
        let visible = if hidden > 0.0 {
            plan.whole(surface).shrink(1.0)
        } else {
            layout.bounds()
        };
        let shown = 1.0 - part(hidden, 0.0, 0.6);
        renderer.with_layer(visible, |renderer| {
            for (index, cell) in self.cells.iter().enumerate() {
                let moving = state.apps.get(&cell.key);
                let at = |motion: fn(&Moving) -> Motion, usual: f32| {
                    moving.map_or(usual, |moving| motion(moving).at(state.now))
                };
                let lift = LIFT * plan.unit * at(|app| app.lift, 0.0);
                let fade = at(|app| app.fade, 1.0);
                if let Some(area) = plan.icon(surface, index, lift) {
                    self.draw_icon(renderer, cell, area, shown * fade * cell.shown);
                }
                if let Some(moving) = moving {
                    self.draw_lines(renderer, &plan, surface, (index, moving), (lift, state.now));
                }
            }
            if shown > 0.0 {
                self.draw_end(renderer, &plan, surface, shown, state.all.at(state.now));
            }
        });
        // Over the icons, which are drawn after everything else in their layer
        if shown > 0.0 && self.cells.iter().any(|cell| cell.count > 0) {
            renderer.with_layer(layout.bounds(), |renderer| {
                for (index, cell) in self.cells.iter().enumerate() {
                    let moving = state.apps.get(&cell.key);
                    let lift = moving.map_or(0.0, |app| app.lift.at(state.now));
                    let icon = plan.icon(surface, index, LIFT * plan.unit * lift);
                    if let Some(icon) = icon.filter(|_| cell.count > 0) {
                        self.draw_count(renderer, cell.count, icon, shown * cell.shown);
                    }
                }
            });
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        match tree.state.downcast_ref::<State>().pointed {
            Some(Target::App(_) | Target::All) => mouse::Interaction::Pointer,
            _ => mouse::Interaction::None,
        }
    }
}

impl<M> Bar<M> {
    fn back_geometry(&self, plan: &Plan, surface: Size) -> (Rectangle, border::Radius) {
        let kit = self.kit;
        let area = plan.whole(surface);
        let full = if kit.window_radius() >= 14.0 {
            20.0 * plan.unit
        } else {
            kit.window_radius()
        };
        let full = full.min(area.width.min(area.height) / 2.0);
        // At the edge of the screen it has no round corners there
        let at_edge = full * (self.setting.gap / 8.0).min(1.0) * (1.0 - self.setting.hidden);
        let [inner, outer] = if self.setting.extends && self.setting.hidden < 0.5 {
            [if self.setting.gap > 0.0 { full } else { 0.0 }, at_edge]
        } else {
            [full, at_edge]
        };
        let radius = match self.setting.edge {
            Edge::Bottom => border::top(inner).bottom(outer),
            Edge::Top => border::top(outer).bottom(inner),
            Edge::Left => border::left(outer).right(inner),
            Edge::Right => border::left(inner).right(outer),
        };
        (area, radius)
    }

    fn draw_back(&self, renderer: &mut Renderer, plan: &Plan, surface: Size) {
        let kit = self.kit;
        let (area, radius) = self.back_geometry(plan, surface);
        let (cover, _) = kit.panel_glass(self.opacity);
        let fill_color = self.color.scale_alpha(cover);
        let border_color = over(kit.line_color().scale_alpha(self.opacity), fill_color);
        let quad = Quad {
            bounds: area,
            border: Border {
                color: border_color,
                width: 1.0,
                radius,
            },
            shadow: Shadow {
                color: kit.shadow_color().scale_alpha(0.6 * self.opacity),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 16.0,
            },
            ..Quad::default()
        };
        renderer.fill_quad(quad, fill_color);
    }

    fn draw_icon(&self, renderer: &mut Renderer, cell: &Cell, area: Rectangle, shown: f32) {
        if shown <= 0.0 || area.width < 1.0 {
            return;
        }
        match &cell.picture {
            Some(Picture::Svg(handle)) => {
                let picture = Svg::new(handle.clone()).opacity(shown);
                renderer.draw_svg(picture, area, area);
            }
            Some(Picture::Image(handle)) => {
                let picture = image::Image {
                    handle: handle.clone(),
                    filter_method: image::FilterMethod::Linear,
                    rotation: 0.0.into(),
                    border_radius: 0.0.into(),
                    opacity: shown,
                    snap: false,
                };
                renderer.draw_image(picture, area, area);
            }
            None => {
                let quad = Quad {
                    bounds: area,
                    border: border::rounded(area.width * 0.27),
                    ..Quad::default()
                };
                let back = self.kit.control_color();
                renderer.fill_quad(quad, back.scale_alpha(shown));
                let icon = Svg::new(Icon::Window.picture()).color(self.kit.quiet_color());
                let area = area.shrink(area.width * 0.26);
                renderer.draw_svg(icon.opacity(shown), area, area);
            }
        }
    }

    fn draw_lines(
        &self,
        renderer: &mut Renderer,
        plan: &Plan,
        surface: Size,
        (index, moving): (usize, &Moving),
        (lift, now): (f32, Instant),
    ) {
        let kit = self.kit;
        let mut fill = |area: Rectangle, color: Color| {
            let quad = Quad {
                bounds: area,
                border: border::rounded(LINE_THICK / 2.0),
                snap: false,
                ..Quad::default()
            };
            renderer.fill_quad(quad, color);
        };
        let along = |area: Rectangle, from: f32, length: f32| {
            if self.setting.edge.is_side() {
                Rectangle {
                    y: area.y + from,
                    height: length,
                    ..area
                }
            } else {
                Rectangle {
                    x: area.x + from,
                    width: length,
                    ..area
                }
            }
        };
        let progress = moving.progress.at(now);
        let lines: Vec<f32> = moving.lines.iter().map(|line| line.at(now)).collect();
        // The room between lines comes and goes with them
        let gaps = |width: f32| BETWEEN * (width / NARROW).min(1.0);
        let whole: f32 = lines.iter().map(|width| width + gaps(*width)).sum();
        let whole = (whole - BETWEEN).max(0.0);
        if whole > 0.0
            && progress < 1.0
            && let Some(area) = plan.lines(surface, index, whole, lift)
        {
            let mut at = 0.0;
            for width in lines {
                let active = ((width - NARROW) / (WIDE - NARROW)).clamp(0.0, 1.0);
                let color = between(kit.dots_color(), kit.accent_color(), active);
                if width > 0.2 {
                    fill(along(area, at, width), color.scale_alpha(1.0 - progress));
                }
                at += width + gaps(width);
            }
        }
        let full = FULL * plan.unit;
        if progress > 0.0
            && let Some(area) = plan.lines(surface, index, full, lift)
        {
            let done = full * moving.done;
            let step = 5.0;
            let mut at = if done > 0.0 { done + 3.0 } else { 0.0 };
            while at + 1.5 <= full {
                let dot = along(area, at, 1.5);
                let dot = if self.setting.edge.is_side() {
                    Rectangle {
                        x: dot.x + 0.75,
                        width: 1.5,
                        ..dot
                    }
                } else {
                    Rectangle {
                        y: dot.y + 0.75,
                        height: 1.5,
                        ..dot
                    }
                };
                fill(dot, kit.dots_color().scale_alpha(progress));
                at += step;
            }
            if done > 1.0 {
                let color = kit.accent_color().scale_alpha(progress);
                fill(along(area, 0.0, done), color);
            }
        }
    }

    /// The line before the button for all apps, and that button
    fn draw_end(
        &self,
        renderer: &mut Renderer,
        plan: &Plan,
        surface: Size,
        shown: f32,
        pointed: f32,
    ) {
        let (start, length) = plan.all;
        let unit = plan.unit;
        let line = (start - length * 9.0 / ICON, 1.0);
        let middle = plan.gap() + plan.thickness() / 2.0;
        let line = plan.area(surface, line, (middle - 18.0 * unit, 36.0 * unit));
        let quad = Quad {
            bounds: line,
            ..Quad::default()
        };
        renderer.fill_quad(quad, self.kit.line_color().scale_alpha(shown));
        let back = plan.area(surface, (start, length), (middle - length / 2.0, length));
        let quad = Quad {
            bounds: back.shrink(length * 0.05),
            border: border::rounded(12.0 * unit),
            ..Quad::default()
        };
        renderer.fill_quad(quad, self.kit.hover_color().scale_alpha(shown * pointed));
        let size = 22.0 * unit;
        let icon = Rectangle::new(
            back.center() - Vector::new(size / 2.0, size / 2.0),
            Size::new(size, size),
        );
        let picture = Svg::new(Icon::Apps.picture()).color(self.kit.text());
        renderer.draw_svg(picture.opacity(shown), icon, icon);
    }

    fn draw_count(&self, renderer: &mut Renderer, count: u32, icon: Rectangle, shown: f32) {
        let words = if count > 99 {
            "99+".to_owned()
        } else {
            count.to_string()
        };
        let size = 11.0;
        let width = (self.kit.width(&words, size) + 10.0).max(19.0);
        let area = Rectangle {
            x: icon.x + icon.width + 6.0 - width,
            y: icon.y - 5.0,
            width,
            height: 19.0,
        };
        let quad = Quad {
            bounds: area.expand(2.0),
            border: border::rounded(12.0),
            ..Quad::default()
        };
        renderer.fill_quad(quad, self.color.scale_alpha(shown));
        let quad = Quad {
            bounds: area,
            border: border::rounded(9.5),
            ..Quad::default()
        };
        renderer.fill_quad(quad, self.kit.accent_color().scale_alpha(shown));
        let words = Text {
            content: words,
            bounds: Size::new(width, 19.0),
            size: size.into(),
            line_height: text::LineHeight::default(),
            font: Font {
                weight: iced::font::Weight::Semibold,
                ..self.kit.font()
            },
            align_x: text::Alignment::Center,
            align_y: alignment::Vertical::Center,
            shaping: text::Shaping::Basic,
            wrapping: text::Wrapping::None,
        };
        let ink = self.kit.on_accent();
        renderer.fill_text(words, area.center(), ink.scale_alpha(shown), area);
    }
}

impl<'a, M: 'static> From<Bar<M>> for Element<'a, M> {
    fn from(bar: Bar<M>) -> Self {
        Element::new(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SURFACE: Size = Size::new(1440.0, 320.0);

    fn setting(edge: Edge) -> Setting {
        Setting {
            edge,
            icon: 44.0,
            gap: 10.0,
            extends: false,
            hidden: 0.0,
        }
    }

    fn cells(count: usize) -> Vec<Cell> {
        let cell = |index: usize| Cell {
            key: index.to_string(),
            shown: 1.0,
            picture: None,
            windows: if index == 0 { vec![true] } else { Vec::new() },
            progress: None,
            count: 0,
            is_faded: false,
        };
        (0..count).map(cell).collect()
    }

    #[test]
    fn is_in_the_middle_of_its_edge() {
        let plan = Plan::new(&cells(7), setting(Edge::Bottom), 1440.0);
        let dock = plan.whole(SURFACE);
        assert_eq!(dock.center_x(), 720.0);
        assert_eq!((dock.y + dock.height, dock.height), (310.0, 68.0));
        let icon = plan.icon(SURFACE, 0, 0.0).unwrap();
        assert_eq!((icon.width, icon.y - dock.y), (44.0, 9.0));
        let side = Plan::new(&cells(7), setting(Edge::Left), 810.0);
        let area = side.whole(Size::new(320.0, 810.0));
        assert_eq!((area.x, area.width, area.center_y()), (10.0, 68.0, 405.0));
    }

    #[test]
    fn finds_what_is_under_the_pointer() {
        let plan = Plan::new(&cells(7), setting(Edge::Bottom), 1440.0);
        let at = |x, y| plan.under(SURFACE, Point::new(x, y));
        let second = plan.middle(1).unwrap();
        assert_eq!(at(second, 270.0), Some(Target::App(1)));
        // Also at the very edge of the screen
        assert_eq!(at(second, 319.0), Some(Target::App(1)));
        assert_eq!(at(second, 200.0), None);
        assert_eq!(at(plan.start + 1.0, 270.0), Some(Target::Back));
        assert_eq!(at(plan.all.0 + 20.0, 270.0), Some(Target::All));
    }

    #[test]
    fn many_apps_get_smaller() {
        let few = Plan::new(&cells(7), setting(Edge::Bottom), 1440.0);
        let many = Plan::new(&cells(60), setting(Edge::Bottom), 1440.0);
        assert!(many.length <= 1424.1 && many.unit < few.unit);
    }

    #[test]
    fn hides_down_to_the_lines() {
        let hidden = Setting {
            hidden: 1.0,
            ..setting(Edge::Bottom)
        };
        let plan = Plan::new(&cells(7), hidden, 1440.0);
        assert_eq!(plan.reach(), STRIP);
        let line = plan.lines(SURFACE, 0, WIDE, 0.0).unwrap();
        assert!(plan.whole(SURFACE).contains(line.center()));
        // Apps without windows have no room there
        assert_eq!(plan.cells[1].1, 0.0);
    }
}
