//! The places of the panel under each other, with the applets that are in them. An applet can be
//! dragged to another place, or moved there with the arrow keys.

use std::{borrow::Cow, collections::HashMap, hash::Hash, time::Instant};

use iced::{
    Alignment, Background, Border, Color, Element, Event, Length, Point, Rectangle, Renderer,
    Shadow, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        widget::{Operation, Tree, operation::Focusable, tree},
    },
    border, keyboard,
    keyboard::key::Named,
    touch,
    widget::{Space, column, container, row, text},
    window,
};

use crate::apps::Picture;
use crate::kit::{Colors, Icon};
use crate::motion::Motion;
use crate::widgets::applets::shown;
use crate::widgets::dotted;
use crate::widgets::drawing::Drawing;
use crate::widgets::page::{EDGE, MEDIUM, SMALL, START, TEXT};
use crate::widgets::switch::between;
use bluecosm_core::desktop::panel::{Applet, Edge, Place, Shape};

/// The height of an applet, and the room between two of them
const CHIP: f32 = 32.0;
const GAP: f32 = 8.0;
/// Around the applets of a place, where it lights up while one is over it
const PAD: Vector = Vector::new(8.0, 6.0);
/// The names of the places in front of the applets, or above them where there is little room
const NAME: f32 = 140.0;
const ABOVE: f32 = 30.0;
/// The line that shows where an applet goes
const MARK: Size = Size::new(2.0, 22.0);
/// How far the pointer moves before it drags something
pub(crate) const DRAG: f32 = 5.0;

/// Something in a place, such as an applet
pub struct Chip<T> {
    pub it: T,
    pub name: String,
    pub sign: Sign,
    /// Whether it stays where it is
    pub is_fixed: bool,
}

/// What is in front of a name
#[derive(Debug, Clone)]
pub enum Sign {
    Icon(Icon),
    /// The app's own, and whether it takes the colour of the words
    App(Option<Picture>, bool),
}

/// A place, with what is in it
pub struct Lane<'a, M, P = Place, T = Applet> {
    pub place: P,
    pub name: Cow<'a, str>,
    pub chips: Vec<Chip<T>>,
    /// What it says if there is nothing in it
    pub empty: Cow<'a, str>,
    /// How many at the start stay there. None if nothing can be put here.
    pub takes_after: Option<usize>,
    /// What opens under it, for one of them
    pub more: Option<Element<'a, M>>,
}

/// What somebody does with an applet
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act<P = Place> {
    Press,
    /// Goes to this place, in front of what is at the index now
    Drop(P, usize),
    /// Goes one step on, or back
    Shift(bool),
    Remove,
}

type OnAct<'a, M, P, T> = Box<dyn Fn(T, Act<P>) -> M + 'a>;

pub struct Lanes<'a, M, P, T> {
    lanes: Vec<Row<'a, M, P, T>>,
    chosen: Option<T>,
    kit: Colors,
    on_act: OnAct<'a, M, P, T>,
}

struct Row<'a, M, P, T> {
    place: P,
    takes_after: Option<usize>,
    /// What is in it, and whether that stays
    applets: Vec<(T, bool)>,
    /// The name, the applets or a word that there are none, and what is open
    content: Vec<Element<'a, M>>,
    has_more: bool,
}

struct State<P, T> {
    /// Where the applets of each place can be dropped, from the top left of all
    areas: Vec<Rectangle>,
    /// What was where at the last layout
    order: Vec<(P, T)>,
    spots: HashMap<T, Spot>,
    moved: Option<Motion>,
    now: Option<Instant>,
    focus: HashMap<T, Focus>,
    held: Option<Held<T>>,
    pointed: Option<T>,
}

impl<P, T> Default for State<P, T> {
    fn default() -> Self {
        Self {
            areas: Vec::new(),
            order: Vec::new(),
            spots: HashMap::new(),
            moved: None,
            now: None,
            focus: HashMap::new(),
            held: None,
            pointed: None,
        }
    }
}

#[derive(Default)]
struct Spot {
    at: Point,
    /// The way back to where it was before
    from: Vector,
}

/// Whether the keyboard is on something that a widget draws itself
#[derive(Default)]
pub(crate) struct Focus {
    pub is_focused: bool,
    /// Only the keyboard needs to show it
    pub shows: bool,
}

impl Focusable for Focus {
    fn is_focused(&self) -> bool {
        self.is_focused
    }

    fn focus(&mut self) {
        *self = Self {
            is_focused: true,
            shows: true,
        };
    }

    fn unfocus(&mut self) {
        *self = Self::default();
    }
}

struct Held<T> {
    applet: T,
    is_fixed: bool,
    start: Point,
    at: Point,
    /// The pointer on the applet
    grip: Vector,
    is_dragged: bool,
}

/// What can be a place, or be in one
pub trait Known: Clone + Eq + Hash + 'static {}
impl<T: Clone + Eq + Hash + 'static> Known for T {}

impl<P: Copy + PartialEq, T: Known> State<P, T> {
    /// How far an applet still is from its place
    fn offset(&self, applet: &T) -> Vector {
        let left = match (self.moved, self.now) {
            (Some(moved), Some(now)) => 1.0 - moved.at(now),
            _ => 0.0,
        };
        self.spots
            .get(applet)
            .map_or(Vector::ZERO, |spot| spot.from * left)
    }

    fn is_moving(&self) -> bool {
        let both = self.moved.zip(self.now);
        both.is_some_and(|(moved, now)| moved.is_moving(now))
    }

    /// Notes where the applets are now. If something else is where, they are on their way.
    fn settle(&mut self, places: Vec<(P, T, Point)>) {
        let order: Vec<_> = places
            .iter()
            .map(|(lane, it, _)| (*lane, it.clone()))
            .collect();
        let changes = !self.order.is_empty() && order != self.order;
        let mut spots = HashMap::new();
        for (_, applet, at) in places {
            let shown = self
                .spots
                .get(&applet)
                .map(|spot| spot.at + self.offset(&applet));
            let from = match (changes, shown) {
                (true, Some(shown)) => shown - at,
                (true, None) => Vector::ZERO,
                (false, _) => self.spots.get(&applet).map_or(Vector::ZERO, |it| it.from),
            };
            spots.insert(applet, Spot { at, from });
        }
        self.spots = spots;
        self.order = order;
        if changes {
            self.go();
        }
    }

    fn go(&mut self) {
        let now = Instant::now();
        let mut moved = Motion::new(0.0, 220);
        moved.go(1.0, now);
        self.moved = Some(moved);
        self.now = Some(now);
    }
}

/// Where things of these widths go in lines that are this wide: how far along, and in which line
fn flow(widths: &[f32], room: f32) -> Vec<(f32, usize)> {
    let (mut x, mut line) = (0.0, 0);
    let place = |width: &f32| {
        if x > 0.0 && x + width > room {
            x = 0.0;
            line += 1;
        }
        let at = (x, line);
        x += width + GAP;
        at
    };
    widths.iter().map(place).collect()
}

/// In front of which of these something goes that is dropped here
fn index_at(chips: &[Rectangle], at: Point) -> usize {
    let before = |chip: &Rectangle| {
        let is_above = at.y < chip.y - GAP / 2.0;
        let is_in_line = at.y < chip.y + chip.height + GAP / 2.0;
        is_above || (is_in_line && at.x < chip.center_x())
    };
    chips.iter().position(before).unwrap_or(chips.len())
}

impl<M, P: Copy + PartialEq, T: Known> Row<'_, M, P, T> {
    fn chips<'b>(
        &'b self,
        layout: Layout<'b>,
    ) -> impl Iterator<Item = (&'b (T, bool), Rectangle)> + 'b {
        let areas = layout.children().skip(1).map(|chip| chip.bounds());
        self.applets.iter().zip(areas)
    }
}

impl<M, P: Copy + PartialEq, T: Known> Lanes<'_, M, P, T> {
    fn chips<'b>(
        &'b self,
        layout: Layout<'b>,
    ) -> impl Iterator<Item = (&'b (T, bool), Rectangle)> + 'b {
        let lanes = self.lanes.iter().zip(layout.children());
        lanes.flat_map(|(lane, layout)| lane.chips(layout))
    }

    fn chip_at<'b>(
        &'b self,
        layout: Layout<'b>,
        cursor: mouse::Cursor,
    ) -> Option<(&'b (T, bool), Rectangle)> {
        self.chips(layout).find(|(_, area)| cursor.is_over(*area))
    }

    /// Where an applet goes that is dropped here
    fn target(&self, state: &State<P, T>, layout: Layout<'_>, at: Point) -> Option<(P, usize)> {
        let bounds = layout.bounds();
        let lanes = self.lanes.iter().zip(layout.children()).zip(&state.areas);
        // All of the row counts, with the name of the place
        let ((lane, layout), _) = lanes
            .filter(|((lane, _), _)| lane.takes_after.is_some())
            .find(|((_, layout), area)| {
                let top = layout.bounds().y;
                let bottom = bounds.y + area.y + area.height;
                at.x > bounds.x && at.x < bounds.x + bounds.width && at.y > top && at.y < bottom
            })?;
        let chips: Vec<_> = lane.chips(layout).map(|(_, area)| area).collect();
        let index = index_at(&chips, at);
        Some((lane.place, index.max(lane.takes_after?)))
    }

    fn draw_chip(
        &self,
        renderer: &mut Renderer,
        area: Rectangle,
        (applet, is_fixed): &(T, bool),
        state: &State<P, T>,
    ) {
        let kit = self.kit;
        let is_chosen = self.chosen.as_ref() == Some(applet);
        let is_marked = state.focus.get(applet).is_some_and(|focus| focus.shows);
        let background = if is_chosen {
            Some(kit.tint)
        } else if *is_fixed || state.pointed.as_ref() == Some(applet) {
            Some(kit.hover)
        } else {
            None
        };
        let line = if is_chosen || is_marked {
            kit.accent
        } else {
            Color::TRANSPARENT
        };
        let quad = Quad {
            bounds: area,
            border: Border {
                color: line,
                width: if is_marked { 2.0 } else { 1.0 },
                radius: (CHIP / 2.0).into(),
            },
            ..Quad::default()
        };
        renderer.fill_quad(
            quad,
            background.map_or(Background::Color(Color::TRANSPARENT), Background::Color),
        );
        if !is_chosen && !is_marked && !is_fixed {
            dotted::draw(renderer, area, f32::INFINITY, kit.dots);
        }
    }
}

impl<M, P: Copy + PartialEq + 'static, T: Known> Widget<M, Theme, Renderer> for Lanes<'_, M, P, T> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State<P, T>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::<P, T>::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.lanes
            .iter()
            .map(|lane| Tree {
                children: lane.content.iter().map(Tree::new).collect(),
                ..Tree::empty()
            })
            .collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.children.resize_with(self.lanes.len(), Tree::empty);
        for (lane, tree) in self.lanes.iter().zip(&mut tree.children) {
            tree.diff_children(&lane.content);
        }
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
        let width = limits.max().width;
        let is_narrow = self.kit.is_narrow;
        let (left, above) = if is_narrow {
            (START - PAD.x, ABOVE)
        } else {
            (START + NAME - PAD.x, 0.0)
        };
        let room = width - EDGE - left - PAD.x;
        let small = layout::Limits::new(Size::ZERO, Size::new(room, f32::INFINITY));
        let whole = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));

        let mut nodes = Vec::with_capacity(self.lanes.len());
        let mut areas = Vec::with_capacity(self.lanes.len());
        let mut places = Vec::new();
        let mut top = 0.0;
        for (lane, tree) in self.lanes.iter_mut().zip(&mut tree.children) {
            let last = lane.content.len() - 1;
            let mut children: Vec<_> = lane
                .content
                .iter_mut()
                .zip(&mut tree.children)
                .enumerate()
                .map(|(index, (content, tree))| {
                    let is_more = lane.has_more && index == last;
                    let limits = if is_more { &whole } else { &small };
                    content.as_widget_mut().layout(tree, renderer, limits)
                })
                .collect();
            let more = if lane.has_more { children.pop() } else { None };
            let widths: Vec<_> = children[1..].iter().map(|it| it.size().width).collect();
            let spots = flow(&widths, room);
            let lines = spots.last().map_or(0, |(_, line)| line + 1) as f32;
            let height = lines * (CHIP + GAP) - GAP + 2.0 * PAD.y;
            areas.push(Rectangle {
                x: left,
                y: top + above,
                width: width - EDGE - left,
                height,
            });

            let mut children = children.into_iter();
            let name = children.next().expect("a place has a name");
            let line = if is_narrow {
                ABOVE
            } else {
                height.min(CHIP + 2.0 * PAD.y)
            };
            let shift = if is_narrow { 3.0 } else { 0.0 };
            let at = Point::new(START, ((line - name.size().height) / 2.0 + shift).round());
            let mut all = vec![name.move_to(at)];
            for (index, (chip, (x, line))) in children.zip(spots).enumerate() {
                let y = above + PAD.y + line as f32 * (CHIP + GAP);
                let at = Point::new(left + PAD.x + x, y);
                if let Some((applet, _)) = lane.applets.get(index) {
                    places.push((lane.place, applet.clone(), at + Vector::new(0.0, top)));
                }
                all.push(chip.move_to(at));
            }
            let mut full = above + height;
            if let Some(more) = more {
                let more = more.move_to(Point::new(0.0, full));
                full += more.size().height;
                all.push(more);
            }
            let node = layout::Node::with_children(Size::new(width, full), all);
            nodes.push(node.move_to(Point::new(0.0, top)));
            top += full;
        }
        let state = tree.state.downcast_mut::<State<P, T>>();
        state.areas = areas;
        state.settle(places);
        layout::Node::with_children(Size::new(width, top), nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_mut::<State<P, T>>();
        let lanes = self.lanes.iter_mut().zip(&mut tree.children);
        for ((lane, tree), layout) in lanes.zip(layout.children()) {
            for ((applet, _), area) in lane.chips(layout) {
                let focus = state.focus.entry(applet.clone()).or_default();
                operation.focusable(None, area, focus);
            }
            if lane.has_more
                && let Some(content) = lane.content.last_mut()
                && let Some(tree) = tree.children.last_mut()
                && let Some(layout) = layout.children().last()
            {
                content
                    .as_widget_mut()
                    .operate(tree, layout, renderer, operation);
            }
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
        let lanes = self.lanes.iter_mut().zip(&mut tree.children);
        for ((lane, tree), layout) in lanes.zip(layout.children()) {
            if lane.has_more
                && let Some(content) = lane.content.last_mut()
                && let Some(tree) = tree.children.last_mut()
                && let Some(layout) = layout.children().last()
            {
                content.as_widget_mut().update(
                    tree, event, layout, cursor, renderer, clipboard, shell, viewport,
                );
            }
        }

        let state = tree.state.downcast_mut::<State<P, T>>();
        // Nothing outside of what shows of the page can be taken
        let cursor_here = if cursor.is_over(*viewport) {
            cursor
        } else {
            mouse::Cursor::Unavailable
        };
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = Some(*now);
                if state.is_moving() {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                let pressed = self.chip_at(layout, cursor_here);
                state.focus.clear();
                if let (Some(((applet, is_fixed), area)), Some(at)) = (pressed, cursor.position())
                    && !shell.is_event_captured()
                {
                    let focus = Focus {
                        is_focused: true,
                        shows: false,
                    };
                    state.focus.insert(applet.clone(), focus);
                    state.held = Some(Held {
                        applet: applet.clone(),
                        is_fixed: *is_fixed,
                        start: at,
                        at,
                        grip: at - area.position(),
                        is_dragged: false,
                    });
                    shell.capture_event();
                }
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                let Some(held) = state.held.take() else {
                    return;
                };
                if held.is_dragged {
                    // It goes on from the pointer, to its new place or back to the old one
                    let origin = layout.position() - Point::ORIGIN;
                    for (applet, spot) in &mut state.spots {
                        spot.from = if *applet == held.applet {
                            held.at - held.grip - origin - spot.at
                        } else {
                            Vector::ZERO
                        };
                    }
                    state.go();
                    if let Some((place, index)) = self.target(state, layout, held.at) {
                        shell.publish((self.on_act)(held.applet, Act::Drop(place, index)));
                    }
                } else if self
                    .chip_at(layout, cursor_here)
                    .is_some_and(|((applet, _), _)| *applet == held.applet)
                {
                    shell.publish((self.on_act)(held.applet, Act::Press));
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => {
                if let (Some(held), Some(at)) = (&mut state.held, cursor.position()) {
                    held.at = at;
                    held.is_dragged |= !held.is_fixed && held.start.distance(held.at) >= DRAG;
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) => {
                let mut focused = state.focus.iter().filter(|(_, focus)| focus.is_focused);
                let Some(applet) = focused.next().map(|(applet, _)| applet.clone()) else {
                    return;
                };
                if shell.is_event_captured() || state.held.is_some() {
                    return;
                }
                let mut all = self.lanes.iter().flat_map(|lane| &lane.applets);
                let is_fixed = all.any(|(it, is_fixed)| *it == applet && *is_fixed);
                let act = match key {
                    keyboard::Key::Named(Named::Enter | Named::Space) => Act::Press,
                    _ if is_fixed => return,
                    keyboard::Key::Named(Named::ArrowLeft) => Act::Shift(false),
                    keyboard::Key::Named(Named::ArrowRight) => Act::Shift(true),
                    keyboard::Key::Named(Named::Delete) => Act::Remove,
                    _ => return,
                };
                shell.publish((self.on_act)(applet, act));
                shell.capture_event();
            }
            _ => {}
        }
        let pointed = self.chip_at(layout, cursor_here);
        let pointed = pointed.map(|((applet, _), _)| applet.clone());
        if pointed != state.pointed {
            state.pointed = pointed;
            shell.request_redraw();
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
        let state = tree.state.downcast_ref::<State<P, T>>();
        if state.held.as_ref().is_some_and(|held| held.is_dragged) {
            return mouse::Interaction::Grabbing;
        }
        if let Some(((_, is_fixed), _)) = self.chip_at(layout, cursor) {
            return if *is_fixed {
                mouse::Interaction::Pointer
            } else {
                mouse::Interaction::Grab
            };
        }
        let lanes = self.lanes.iter().zip(&tree.children).zip(layout.children());
        lanes
            .filter(|((lane, _), _)| lane.has_more)
            .filter_map(|((lane, tree), layout)| {
                let content = lane.content.last()?.as_widget();
                let (tree, layout) = (tree.children.last()?, layout.children().last()?);
                Some(content.mouse_interaction(tree, layout, cursor, viewport, renderer))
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
        let state = tree.state.downcast_ref::<State<P, T>>();
        let kit = self.kit;
        let origin = layout.position() - Point::ORIGIN;
        let held = state.held.as_ref().filter(|held| held.is_dragged);
        let target = held.and_then(|held| self.target(state, layout, held.at));
        let mut flying = None;

        let lanes = self.lanes.iter().zip(&tree.children).zip(&state.areas);
        for (((lane, tree), area), layout) in lanes.zip(layout.children()) {
            let index = target.and_then(|(place, index)| (place == lane.place).then_some(index));
            if index.is_some() {
                let quad = Quad {
                    bounds: *area + origin,
                    border: border::rounded(10),
                    ..Quad::default()
                };
                renderer.fill_quad(quad, kit.tint);
            }
            let content = lane.content.iter().zip(&tree.children);
            for (at, ((content, tree), layout)) in content.zip(layout.children()).enumerate() {
                let area = layout.bounds();
                let applet = at.checked_sub(1).and_then(|at| lane.applets.get(at));
                let draw = |renderer: &mut Renderer| {
                    let content = content.as_widget();
                    content.draw(tree, renderer, theme, style, layout, cursor, viewport);
                };
                let Some(applet) = applet else {
                    draw(renderer);
                    continue;
                };
                if let Some(held) = held.filter(|held| held.applet == applet.0) {
                    // Its place stays, and it is under the pointer itself
                    dotted::draw(renderer, area, f32::INFINITY, kit.dots.scale_alpha(0.4));
                    flying = Some((
                        held.at - held.grip - area.position(),
                        area,
                        content,
                        tree,
                        layout,
                    ));
                    continue;
                }
                renderer.with_translation(state.offset(&applet.0), |renderer| {
                    self.draw_chip(renderer, area, applet, state);
                    draw(renderer);
                });
            }
            if let Some(index) = index {
                let chips: Vec<_> = lane.chips(layout).map(|(_, area)| area).collect();
                let at = match (chips.get(index), chips.last()) {
                    (Some(next), _) => Some(Point::new(next.x - GAP / 2.0, next.center_y())),
                    (None, Some(last)) => {
                        Some(Point::new(last.x + last.width + GAP / 2.0, last.center_y()))
                    }
                    _ => None,
                };
                if let Some(at) = at {
                    let corner = at - Vector::new(MARK.width / 2.0, MARK.height / 2.0);
                    let quad = Quad {
                        bounds: Rectangle::new(corner, MARK),
                        border: border::rounded(MARK.width / 2.0),
                        ..Quad::default()
                    };
                    renderer.fill_quad(quad, kit.accent);
                }
            }
        }

        let Some((offset, area, content, tree, layout)) = flying else {
            return;
        };
        renderer.with_layer(*viewport, |renderer| {
            renderer.with_translation(offset, |renderer| {
                let quad = Quad {
                    bounds: area,
                    border: Border {
                        color: kit.accent,
                        width: 1.0,
                        radius: (CHIP / 2.0).into(),
                    },
                    shadow: Shadow {
                        color: kit.shadow,
                        offset: Vector::new(0.0, 4.0),
                        blur_radius: 12.0,
                    },
                    ..Quad::default()
                };
                renderer.fill_quad(
                    quad,
                    Color {
                        a: 1.0,
                        ..kit.surface
                    },
                );
                let content = content.as_widget();
                content.draw(tree, renderer, theme, style, layout, cursor, viewport);
            });
        });
    }
}

impl<'a, M: 'a, P: Copy + PartialEq + 'static, T: Known> From<Lanes<'a, M, P, T>>
    for Element<'a, M>
{
    fn from(lanes: Lanes<'a, M, P, T>) -> Self {
        Element::new(lanes)
    }
}

impl Colors {
    pub fn lanes<'a, M: 'a, P: Copy + PartialEq + 'static, T: Known>(
        self,
        lanes: Vec<Lane<'a, M, P, T>>,
        chosen: Option<T>,
        on_act: impl Fn(T, Act<P>) -> M + 'a,
    ) -> Element<'a, M> {
        let lanes = lanes.into_iter().map(|lane| {
            let mut content = vec![self.words(lane.name, TEXT, self.text)];
            let mut applets = Vec::new();
            for chip in lane.chips {
                let words = row![
                    self.sign(&chip.sign, 15.0),
                    self.words(chip.name, SMALL, self.text)
                ]
                .spacing(7)
                .align_y(Alignment::Center);
                let words = container(words)
                    .center_y(CHIP)
                    .padding(iced::padding::left(10).right(12));
                content.push(words.into());
                applets.push((chip.it, chip.is_fixed));
            }
            if applets.is_empty() {
                let width = (self.width(&lane.empty, SMALL) + 28.0).ceil();
                let word = self.words(lane.empty, SMALL, self.quiet);
                let word = container(word).center(Length::Fill);
                let word = container(word).width(width).height(CHIP);
                content.push(iced::widget::stack![word, self.dashes(width, CHIP)].into());
            }
            let has_more = lane.more.is_some();
            content.extend(lane.more);
            Row {
                place: lane.place,
                takes_after: lane.takes_after,
                applets,
                content,
                has_more,
            }
        });
        Lanes {
            lanes: lanes.collect(),
            chosen,
            kit: self,
            on_act: Box::new(on_act),
        }
        .into()
    }

    pub(crate) fn sign<'a, M: 'a>(self, sign: &Sign, size: f32) -> Element<'a, M> {
        match sign {
            Sign::Icon(icon) => self.sized(*icon, self.quiet, size),
            Sign::App(Some(picture), is_plain) => {
                shown(picture, size, is_plain.then_some(self.quiet))
            }
            Sign::App(None, _) => self.sized(Icon::Apps, self.quiet, size),
        }
    }

    /// The panel on a small screen
    pub fn panel_picture(self, shape: Shape, edge: Edge) -> Drawing {
        const SCREEN: Size = Size::new(132.0, 77.0);
        let black = iced::color!(0x0c0c0e);
        let is_top = edge == Edge::Top;
        let place = |[x, y, width, height]: [f32; 4]| {
            let y = if is_top {
                y
            } else {
                SCREEN.height - y - height
            };
            [x, y, width, height]
        };
        // Only the corners that aren't at the edge of the screen are round
        let hanging = |left: f32, right: f32| {
            if is_top {
                border::Radius::default()
                    .bottom_left(left)
                    .bottom_right(right)
            } else {
                border::Radius::default().top_left(left).top_right(right)
            }
        };
        let back = between(self.surface, self.accent, 0.16);
        let screen = Drawing::new(SCREEN.width, SCREEN.height)
            .shape([0.0, 0.0, SCREEN.width, SCREEN.height], 9.0, back)
            .outlined(self.line, 1.0)
            .shape(
                place([7.0, 19.0, 118.0, 52.0]),
                4.0,
                Color {
                    a: 0.55,
                    ..self.surface
                },
            );
        let bar = self.dots;
        match shape {
            Shape::Islands => screen
                .shape(place([7.0, 5.0, 33.0, 8.0]), 4.0, bar)
                .shape(place([51.5, 5.0, 29.0, 8.0]), 4.0, black)
                .shape(place([92.0, 5.0, 33.0, 8.0]), 4.0, bar),
            Shape::Notches => screen
                .shape(
                    place([0.0, 0.0, 33.0, 10.0]),
                    self.corner(is_top, true, 6.0),
                    bar,
                )
                .shape(place([51.5, 0.0, 29.0, 10.0]), hanging(6.0, 6.0), black)
                .shape(
                    place([99.0, 0.0, 33.0, 10.0]),
                    self.corner(is_top, false, 6.0),
                    bar,
                ),
            Shape::OneLine => screen
                .shape(
                    place([0.0, 0.0, SCREEN.width, 10.0]),
                    if is_top {
                        border::Radius::default().top(9.0)
                    } else {
                        border::Radius::default().bottom(9.0)
                    },
                    bar,
                )
                .shape(place([51.5, 0.0, 29.0, 10.0]), hanging(6.0, 6.0), black),
        }
    }

    /// The corners of a notch in the corner of the picture, which has round ones itself
    fn corner(self, is_top: bool, is_left: bool, radius: f32) -> border::Radius {
        let all = border::Radius::default();
        match (is_top, is_left) {
            (true, true) => all.top_left(9.0).bottom_right(radius),
            (true, false) => all.top_right(9.0).bottom_left(radius),
            (false, true) => all.bottom_left(9.0).top_right(radius),
            (false, false) => all.bottom_right(9.0).top_left(radius),
        }
    }

    /// Where an applet is, to choose another place
    pub fn places<'a, M: Clone + 'a>(
        self,
        choices: impl IntoIterator<Item = (impl text::IntoFragment<'a>, bool, M)>,
    ) -> Element<'a, M> {
        // Five names don't fit next to each other in a small window
        if self.is_narrow {
            return self.picks(None, choices);
        }
        let choices = choices
            .into_iter()
            .map(|(name, on, message)| self.step(name, on, message));
        container(row(choices).spacing(4))
            .padding(iced::padding::vertical(2).left(START).right(EDGE))
            .into()
    }

    /// The end of what opens under an applet: a way to more, and the one to take it away
    pub fn applet_end<'a, M: Clone + 'a>(
        self,
        more: Option<(Cow<'a, str>, M)>,
        remove: Option<(Cow<'a, str>, M)>,
    ) -> Element<'a, M> {
        let more = more.map(|(words, message)| self.ink_button(words, self.accent, message));
        let remove = remove.map(|(words, message)| self.danger_button(words, message));
        let start = iced::padding::left(START - EDGE).top(2).bottom(8);
        let content: Element<'a, M> = if self.is_narrow {
            column![].push(more).push(remove).into()
        } else {
            row![]
                .push(more)
                .push(Space::new().width(Length::Fill))
                .push(remove)
                .into()
        };
        container(content).padding(start).into()
    }

    /// Something with a name in what opens under an applet, and the way to take it away
    pub fn named_end<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        (words, remove): (impl text::IntoFragment<'a>, M),
    ) -> Element<'a, M> {
        let name = container(self.words(name, TEXT, self.text)).width(Length::Fill);
        row![name.clip(true), self.danger_button(words, remove)]
            .spacing(GAP)
            .align_y(Alignment::Center)
            .padding(iced::padding::left(START))
            .into()
    }

    /// Something to know, in what opens under a row
    pub fn under_note<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        container(self.explain(words))
            .padding(iced::padding::vertical(4).left(START).right(EDGE))
            .into()
    }

    /// Applets to add, with a field to search them
    pub fn new_applets<'a, M: Clone + 'a>(
        self,
        field: impl Into<Element<'a, M>>,
        (word, none): (impl text::IntoFragment<'a>, impl text::IntoFragment<'a>),
        applets: impl Iterator<Item = (Sign, String, M)>,
    ) -> Element<'a, M> {
        let word = word.into_fragment();
        let rows: Vec<_> = applets
            .map(|(sign, name, add)| {
                let name = row![self.sign(&sign, 16.0), self.words(name, 13.0, self.text)]
                    .spacing(10)
                    .align_y(Alignment::Center);
                let end = self.words(word.clone(), SMALL, self.accent);
                self.small_row(name, Some(end), Some(add))
            })
            .collect();
        let none = rows.is_empty().then(|| {
            let words = text(none).size(MEDIUM).font(self.font);
            container(words.color(self.quiet)).padding([6.0, EDGE])
        });
        let field = container(field).padding(iced::padding::horizontal(EDGE).bottom(4));
        container(column![field].extend(rows).push(none))
            .padding(iced::padding::vertical(4).bottom(10).left(START - EDGE))
            .into()
    }

    /// The way back to how everything was at first
    pub fn reset_row<'a, M: Clone + 'a>(
        self,
        words: impl text::IntoFragment<'a>,
        message: M,
    ) -> Element<'a, M> {
        let words = self.words(words, TEXT, self.accent);
        self.page_row(words, Space::new(), self.row, message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applets_go_to_the_next_line_when_one_is_full() {
        let places = flow(&[100.0, 100.0, 100.0, 300.0], 220.0);
        assert_eq!(places, [(0.0, 0), (108.0, 0), (0.0, 1), (0.0, 2)]);
    }

    #[test]
    fn the_pointer_says_what_comes_after() {
        let chip = |x, y| Rectangle::new(Point::new(x, y), Size::new(100.0, CHIP));
        let chips = [chip(0.0, 0.0), chip(108.0, 0.0), chip(0.0, 40.0)];
        assert_eq!(index_at(&chips, Point::new(20.0, 10.0)), 0);
        assert_eq!(index_at(&chips, Point::new(120.0, 10.0)), 1);
        // After the last one of the first line is before the first one of the second
        assert_eq!(index_at(&chips, Point::new(300.0, 10.0)), 2);
        assert_eq!(index_at(&chips, Point::new(300.0, 50.0)), 3);
    }
}
