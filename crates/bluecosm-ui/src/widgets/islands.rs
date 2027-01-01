//! The islands of the panel. Each holds a row of applets and grows for the menu of one of them. Then
//! more applets slide in next to its row, into the space that the menu makes.

use std::time::Instant;

use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Shadow, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Text, Widget, layout, mouse, overlay,
        renderer::{Quad, Renderer as _, Style},
        text::{Alignment, LineHeight, Renderer as _, Shaping, Wrapping},
        widget::{Operation, Tree, tree},
    },
    alignment::Vertical,
    border::Radius,
    touch, window,
};
use iced_exwlshell::{InputRegionActions, IntoRegionAction as _};

use crate::kit::{Colors, over};
use crate::motion::{Pull, Side, Spring, mix, part, veil};
use crate::widgets::blur::{rounded_region, scale_radius, scale_rect, submit as submit_blur};
use crate::widgets::switch::between;
use bluecosm_core::desktop::panel::{Applet, Edge, Menus, Place};

/// The height of the islands
pub const HEIGHT: f32 = 34.0;
/// Between two islands that are next to each other
const GAP: f32 = 8.0;
/// At both ends of a row
const INSET: f32 = 4.0;
/// Between two applets
const SPACING: f32 = 1.0;
/// The line between groups of applets, with the room around it
const LINE: Size = Size::new(1.0, 16.0);
const LINE_ROOM: f32 = 9.0;
/// How far an applet that slides in comes from
const SLIDE: f32 = 26.0;
/// How an island takes the size of another menu, or of the same one when something in it comes or goes
const REFIT: Pull = Pull::firm(0.32);
/// How the content of another menu comes in
const COMES: Pull = Pull::firm(0.26);
/// How far the content of a menu moves while it comes in
const RISE: f32 = 14.0;
/// How far the pointer moves before it drags something
const DRAG: f32 = 5.0;
/// How wide a place is that has nothing in it yet, while applets are arranged
const SPARE: f32 = 64.0;
/// What stays of a panel that is hidden, for the pointer to find
const EDGE: f32 = 2.0;

/// Between the row and a menu that is a piece of its own
pub const APART: f32 = 6.0;
/// The corners of a menu that is a piece of its own
const PIECE: f32 = 20.0;
/// How far what comes in stays clear of the round corners on its way
const CLEAR: f32 = 28.0;
/// The name of the open menu, in what is free of the row
const NAME: f32 = 12.5;
const NAME_INSET: f32 = 14.0;
/// How far the shadow of an open menu reaches, downwards.
const SHADOW: f32 = 48.0;

/// How far an island is open. It opens like a drop that falls out of the panel: it falls first, then it
/// spreads, and what is in it comes last. It closes the other way round, and faster.
#[derive(Debug, Clone, Copy)]
pub struct Unfold {
    wide: Spring,
    tall: Spring,
    shown: Spring,
}

impl Default for Unfold {
    fn default() -> Self {
        let spring = Spring::new(0.0, Pull::firm(0.3));
        Self {
            wide: spring,
            tall: spring,
            shown: spring,
        }
    }
}

impl Unfold {
    pub fn go(&mut self, opens: bool, now: Instant) {
        // It falls a little too far and swings back, as only something soft does
        let falls = Pull {
            time: 0.31,
            hold: 0.82,
        };
        let [wide, tall, shown] = if opens {
            [Pull::firm(0.31), falls, Pull::firm(0.38)]
        } else {
            [Pull::firm(0.24), Pull::firm(0.28), Pull::firm(0.14)]
        };
        let to = f32::from(u8::from(opens));
        self.wide.pull_to(to, wide, now);
        self.tall.pull_to(to, tall, now);
        self.shown.pull_to(to, shown, now);
    }

    pub fn is_moving(self, now: Instant) -> bool {
        [self.wide, self.tall, self.shown]
            .into_iter()
            .any(|spring| spring.is_moving(now))
    }

    /// Whether it is on its way to be open, or is
    pub fn opens(self) -> bool {
        self.tall.to() > 0.0
    }

    pub fn at(self, now: Instant) -> Open {
        Open {
            wide: self.wide.at(now).clamp(0.0, 1.0),
            tall: self.tall.at(now).max(0.0),
            shown: self.shown.at(now).clamp(0.0, 1.0),
            stays: self.opens(),
        }
    }
}

/// How far an island is open at one moment, from 0 to 1
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Open {
    pub wide: f32,
    /// It may go a little beyond 1.
    pub tall: f32,
    /// How much of what is in the menu shows
    pub shown: f32,
    /// Whether it isn't about to close
    pub stays: bool,
}

impl Open {
    pub fn is_out(self) -> bool {
        self.wide > 0.0 || self.tall > 0.0
    }

    /// Whether what is in the menu can be seen well enough to be clicked
    fn takes_clicks(self) -> bool {
        self.stays && self.shown > 0.6
    }

    /// How far it has taken the shape that it has at rest. Until then its corners are rounder.
    fn settled(self) -> f32 {
        part(self.tall, 0.6, 1.0)
    }
}

/// Tells menus apart. One applet can have several.
pub type MenuId = (Applet, usize);

pub struct Item<'a, M> {
    pub applet: Applet,
    pub content: Element<'a, M>,
    /// Whether a line sets it apart from the one before it
    pub is_apart: bool,
}

pub struct Island<'a, M> {
    pub place: Place,
    pub items: Vec<Item<'a, M>>,
    /// Those that slide in with the menu
    pub extras: Vec<Item<'a, M>>,
    /// The menu, which one it is, and how wide it wants to be
    pub menu: Option<(Element<'a, M>, MenuId, f32)>,
    /// What the menu is called. It shows beside the row if both are one box.
    pub name: String,
    /// How wide the row gets if the menu has something in it as well, beside the applets. The menu then
    /// starts with the row.
    pub shared: Option<f32>,
    pub open: Open,
    /// Whether something in the menu slides open or shut now, so that the island goes along with it.
    /// Otherwise it glides to a new size.
    pub follows: bool,
    pub paint: Paint,
}

/// The colours of an island
#[derive(Debug, Clone, Copy)]
pub struct Paint {
    pub surface: Color,
    /// Border colour for the closed bar / strip (already translucent when `on_glass`)
    pub line: Color,
    /// Border colour for an open applet menu (already translucent when `frosted_applets`)
    pub menu_line: Color,
    /// Panel background opacity slider (`0.0..=1.0`), used to fade panel borders at 0%
    pub panel_opacity: f32,
    /// How much of the surface covers what is behind it while the island is closed
    pub cover: f32,
    /// Whether the compositor blurs behind the closed bar / strip
    pub blur: bool,
    /// How much of the surface covers what is behind an open applet menu
    pub menu_cover: f32,
    /// Whether the compositor blurs behind an open applet menu
    pub menu_blur: bool,
    /// The corners while it is open
    pub radius: f32,
}

/// How the islands sit on the screen
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    pub edge: Edge,
    pub menus: Menus,
    /// Between the islands and the edges of the screen
    pub gap: f32,
    /// How far the corners at the edge of the screen are square, from 0 to 1
    pub square: f32,
    /// How much of the line behind all islands shows, from 0 to 1
    pub strip: f32,
    /// How far everything has moved out of the screen, from 0 to 1
    pub hidden: f32,
    /// How high the screen is
    pub height: f32,
    /// How much larger than drawn everything is on screen
    pub scale: f32,
    /// Whether applets can be dragged
    pub arranges: bool,
    /// Whether the whole surface takes clicks, to close what is open. Otherwise only the islands do.
    pub is_open: bool,
}

/// Says what was dropped, and where
type OnDrop<'a, M> = Box<dyn Fn(Applet, Option<(Place, usize)>) -> M + 'a>;

/// What the pointer does
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pointed {
    /// It is on an island, and on an applet of it if there is one
    At(Place, Option<Applet>),
    Away,
    /// It presses something in an open menu, and not in the row
    Press,
}

pub struct Islands<'a, M> {
    islands: Vec<Island<'a, M>>,
    colors: Colors,
    setting: Setting,
    outside: Option<M>,
    right: Option<M>,
    drop: Option<OnDrop<'a, M>>,
    point: Option<Box<dyn Fn(Pointed) -> M + 'a>>,
}

struct State {
    /// The menu that each island had, and how high and wide it was before
    menus: Vec<Refit>,
    now: Instant,
    drag: Option<Drag>,
    pointed: Pointed,
}

struct Refit {
    menu: Option<MenuId>,
    wide: Spring,
    high: Spring,
    /// How much the content shows of the menu that came last
    fresh: Spring,
    /// How wide the row was at the last layout, with what slides in
    row: f32,
}

impl Refit {
    fn is_moving(&self, now: Instant) -> bool {
        [self.wide, self.high, self.fresh]
            .into_iter()
            .any(|spring| spring.is_moving(now))
    }

    /// Takes the size of a menu, at once or by and by.
    fn fit(&mut self, id: MenuId, size: Size, open: Open, follows: bool, now: Instant) {
        let is_other = self.menu != Some(id);
        let is_new = self.menu.is_none();
        self.menu = Some(id);
        if is_other && !is_new {
            // It goes on from the size of the one before
            self.fresh.jump(0.0);
            self.fresh.pull_to(1.0, COMES, now);
        } else if is_new {
            self.fresh.jump(1.0);
        }
        let jumps = is_new || !open.stays || follows && !is_other && !self.high.is_moving(now);
        for (spring, to) in [(&mut self.wide, size.width), (&mut self.high, size.height)] {
            if jumps {
                spring.jump(to);
            } else {
                spring.pull_to(to, REFIT, now);
            }
        }
    }
}

/// How an island and its menu belong together
#[derive(Debug, Clone, Copy, PartialEq)]
enum Form {
    /// The row is as wide as the menu, and both are one box
    Whole,
    /// The menu has room around it
    Pieces,
}

/// Where the row and the menu of an open island are
#[derive(Debug, Clone, Copy, PartialEq)]
struct Outline {
    row: Rectangle,
    menu: Rectangle,
}

impl Outline {
    /// The row with the room between the two, which belongs to both
    fn gap(&self) -> Rectangle {
        let (top, bottom) = if self.row.y < self.menu.y {
            (self.row.y, self.menu.y)
        } else {
            (self.menu.y + self.menu.height, self.row.y + self.row.height)
        };
        Rectangle {
            y: top,
            height: bottom - top,
            ..self.row
        }
    }

    fn holds(&self, at: Point) -> bool {
        self.gap().contains(at) || self.menu.contains(at)
    }
}

/// Whether the row stays at the right side while the island grows
fn is_from_right(place: Place) -> bool {
    matches!(place, Place::FarRight | Place::LeftOfCentre)
}

struct Drag {
    applet: Applet,
    start: Point,
    at: Point,
    moves: bool,
}

impl<'a, M> Islands<'a, M> {
    pub fn new(islands: Vec<Island<'a, M>>, colors: Colors, setting: Setting) -> Self {
        Self {
            islands,
            colors,
            setting,
            outside: None,
            right: None,
            drop: None,
            point: None,
        }
    }

    /// What a click beside the islands does
    pub fn on_outside(mut self, message: M) -> Self {
        self.outside = Some(message);
        self
    }

    /// What a right click on an island does
    pub fn on_right(mut self, message: M) -> Self {
        self.right = Some(message);
        self
    }

    /// Says where something was dropped. None is anywhere but in the panel.
    pub fn on_drop(mut self, message: impl Fn(Applet, Option<(Place, usize)>) -> M + 'a) -> Self {
        self.drop = Some(Box::new(message));
        self
    }

    /// Says what the pointer does.
    pub fn on_point(mut self, message: impl Fn(Pointed) -> M + 'a) -> Self {
        self.point = Some(Box::new(message));
        self
    }

    fn content(&self) -> Vec<&Element<'a, M>> {
        let mut content = Vec::new();
        for island in &self.islands {
            content.extend(island.items.iter().map(|item| &item.content));
            content.extend(island.extras.iter().map(|item| &item.content));
            content.extend(island.menu.iter().map(|(menu, ..)| menu));
        }
        content
    }

    /// How far everything has moved out of the screen, in points
    fn away(&self) -> f32 {
        let away = (self.setting.gap + HEIGHT + 2.0) * self.setting.hidden;
        match self.setting.edge {
            Edge::Top => -away,
            Edge::Bottom => away,
        }
    }

    /// The corners: those of an island, for the side it is on
    fn corners(&self, place: Place, radius: f32) -> Radius {
        let edge = radius * (1.0 - self.setting.square);
        let left = if place == Place::FarLeft {
            edge
        } else {
            radius
        };
        let right = if place == Place::FarRight {
            edge
        } else {
            radius
        };
        match self.setting.edge {
            Edge::Top => Radius {
                top_left: edge,
                top_right: edge,
                bottom_right: right,
                bottom_left: left,
            },
            Edge::Bottom => Radius {
                top_left: left,
                top_right: right,
                bottom_right: edge,
                bottom_left: edge,
            },
        }
    }

    fn form(&self) -> Form {
        match self.setting.menus {
            Menus::Pieces => Form::Pieces,
            Menus::Whole => Form::Whole,
        }
    }

    /// Where the parts of an island are. None if it is in one part.
    fn outline(&self, island: &Island<'_, M>, area: Rectangle, row: f32) -> Option<Outline> {
        if self.form() == Form::Whole || !island.open.is_out() || island.menu.is_none() {
            return None;
        }
        let gap = APART * island.open.tall.min(1.0);
        let width = row.min(area.width);
        let x = match island.place {
            Place::Middle => area.x + (area.width - width) / 2.0,
            place if is_from_right(place) => area.x + area.width - width,
            _ => area.x,
        };
        let height = (area.height - HEIGHT - gap).max(0.0);
        // A menu that is only a little high is no wider than a drop would be. At first it is the round
        // end of the row that gets longer.
        let round = HEIGHT / 2.0;
        let early = (round - height).max(0.0);
        let spread = part(island.open.tall, 0.0, 0.5);
        let menu_width = mix(width - 2.0 * early, area.width - early, spread).max(0.0);
        let menu_x = match island.place {
            Place::Middle => area.x + (area.width - menu_width) / 2.0,
            place if is_from_right(place) => area.x + area.width - early - menu_width,
            _ => area.x + early,
        };
        let (row_y, menu_y) = match self.setting.edge {
            Edge::Top => (area.y, area.y + HEIGHT + gap),
            Edge::Bottom => (area.y + area.height - HEIGHT, area.y),
        };
        Some(Outline {
            row: Rectangle {
                x,
                y: row_y,
                width,
                height: HEIGHT,
            },
            menu: Rectangle {
                x: menu_x,
                y: menu_y,
                width: menu_width,
                height,
            },
        })
    }

    /// Whether the pointer is on an island, and not only beside its row
    fn is_over(
        &self,
        island: &Island<'_, M>,
        area: Rectangle,
        row: f32,
        cursor: mouse::Cursor,
    ) -> bool {
        match self.outline(island, area, row) {
            Some(outline) => cursor.position().is_some_and(|at| outline.holds(at)),
            None => cursor.is_over(area),
        }
    }

    /// The one on top comes first
    fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.islands.len()).collect();
        order.sort_by(|one, other| {
            let open = |index: usize| self.islands[index].open;
            let (one, other) = (open(*one), open(*other));
            other
                .stays
                .cmp(&one.stays)
                .then(other.tall.total_cmp(&one.tall))
        });
        order
    }

    /// Where something would go if it was dropped here
    fn target(&self, layout: Layout<'_>, at: Point) -> Option<(Place, usize)> {
        let bounds = layout.bounds();
        let distance = match self.setting.edge {
            Edge::Top => at.y - bounds.y,
            Edge::Bottom => bounds.y + bounds.height - at.y,
        };
        if distance > self.setting.gap + HEIGHT + 20.0 {
            return None;
        }
        let places = self.islands.iter().zip(layout.children());
        let (island, layout) = places
            .filter(|(island, _)| island.place != Place::Middle)
            .min_by(|(_, one), (_, other)| {
                let away = |area: Rectangle| (area.x - at.x).max(at.x - area.x - area.width);
                away(one.bounds()).total_cmp(&away(other.bounds()))
            })?;
        let mut items = layout.children().take(island.items.len());
        let index = items.position(|item| at.x < item.bounds().center_x());
        Some((island.place, index.unwrap_or(island.items.len())))
    }
}

/// How wide a row is, and where in it each thing starts
fn row(widths: &[f32], apart: &[bool]) -> (f32, Vec<f32>) {
    let mut x = INSET;
    let mut starts = Vec::with_capacity(widths.len());
    for (index, (width, is_apart)) in widths.iter().zip(apart).enumerate() {
        if index > 0 {
            x += if *is_apart { LINE_ROOM } else { SPACING };
        }
        starts.push(x);
        x += width;
    }
    (x + INSET, starts)
}

/// How wide all that slides in is, with the room before it
fn extras_width(widths: &[f32]) -> f32 {
    widths.iter().map(|width| width + SPACING).sum()
}

/// How far one of the things is that slide in one after another, while the island gets wider
fn in_turn(wide: f32, index: usize, count: usize) -> f32 {
    let from = 0.45 * index as f32 / count.max(1) as f32;
    part(wide, from, from + 0.55)
}

impl<M: Clone> Widget<M, Theme, Renderer> for Islands<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        let refit = || Refit {
            menu: None,
            wide: Spring::new(0.0, REFIT),
            high: Spring::new(0.0, REFIT),
            fresh: Spring::new(1.0, COMES),
            row: 0.0,
        };
        tree::State::new(State {
            menus: self.islands.iter().map(|_| refit()).collect(),
            now: Instant::now(),
            drag: None,
            pointed: Pointed::Away,
        })
    }

    fn children(&self) -> Vec<Tree> {
        self.content().into_iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.content());
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let screen = limits.max();
        let away = self.away();
        let state = tree.state.downcast_mut::<State>();
        let mut trees = tree.children.iter_mut();
        let setting = self.setting;
        let limits = layout::Limits::new(Size::ZERO, Size::new(screen.width, HEIGHT));
        let form = self.form();
        let apart_by = if form == Form::Pieces { APART } else { 0.0 };

        // First how large each island is, then where they go, since the middle decides that
        let mut parts = Vec::with_capacity(self.islands.len());
        for (island, refit) in self.islands.iter_mut().zip(&mut state.menus) {
            let mut lay = |items: &mut Vec<Item<'_, M>>| -> Vec<layout::Node> {
                let items = items.iter_mut().zip(&mut trees);
                let nodes = items.map(|(item, tree)| {
                    let content = item.content.as_widget_mut();
                    content.layout(tree, renderer, &limits)
                });
                nodes.collect()
            };
            let mut items = lay(&mut island.items);
            let mut extras = lay(&mut island.extras);
            let widths = |nodes: &[layout::Node]| -> Vec<f32> {
                nodes.iter().map(|node| node.size().width).collect()
            };
            let apart: Vec<bool> = island.items.iter().map(|item| item.is_apart).collect();
            let (mut row_width, starts) = row(&widths(&items), &apart);
            if items.is_empty() && setting.arranges {
                row_width = SPARE;
            }
            let extra_width = extras_width(&widths(&extras));

            let mut full = Size::new(row_width, 0.0);
            let mut menu = None;
            let menu_tree = if island.menu.is_some() {
                trees.next()
            } else {
                None
            };
            if let Some(((content, id, width), tree)) = island.menu.as_mut().zip(menu_tree) {
                let width = width.max(row_width + extra_width);
                let shared = island.shared.map_or(0.0, |_| HEIGHT + apart_by);
                let room = screen.height - setting.gap - HEIGHT - apart_by - GAP + shared;
                let limits =
                    layout::Limits::new(Size::new(width, 0.0), Size::new(width, room.max(0.0)));
                let node = content.as_widget_mut().layout(tree, renderer, &limits);
                let size = Size::new(width, node.size().height - shared);
                refit.fit(*id, size, island.open, island.follows, Instant::now());
                full = Size::new(refit.wide.at(state.now), refit.high.at(state.now));
                menu = Some(node);
            } else {
                refit.menu = None;
            }
            let open = island.open;
            let size = Size::new(
                mix(row_width, full.width, open.wide),
                HEIGHT + apart_by * open.tall.min(1.0) + full.height * open.tall,
            );
            refit.row = match island.shared.filter(|_| island.menu.is_some()) {
                Some(shared) => mix(row_width, shared, open.wide),
                None => row_width + extra_width * open.wide,
            };
            let from_right = is_from_right(island.place);
            parts.push((
                size,
                full.height,
                row_width,
                starts,
                from_right,
                items.split_off(0),
                extras.split_off(0),
                menu,
            ));
        }

        let resting = |place: Place| {
            let index = self.islands.iter().position(|island| island.place == place);
            index.map_or(0.0, |index| parts[index].2)
        };
        let middle = resting(Place::Middle);
        let center = screen.width / 2.0;
        let mut nodes = Vec::with_capacity(parts.len());
        for (island, (size, high, row_width, starts, from_right, items, extras, menu)) in
            self.islands.iter().zip(parts)
        {
            let x = match island.place {
                Place::FarLeft => setting.gap,
                Place::FarRight => screen.width - setting.gap - size.width,
                Place::LeftOfCentre => center - middle / 2.0 - GAP - size.width,
                Place::RightOfCentre => center + middle / 2.0 + GAP,
                Place::Middle | Place::WithMenu => center - size.width / 2.0,
            };
            // Whole points on screen keep text sharp, and let it stand still while the island grows
            let whole = |inside: f32| (x + inside + 0.01).round() - x;
            let (y, row_y) = match setting.edge {
                Edge::Top => (setting.gap + away, 0.0),
                Edge::Bottom => (
                    screen.height - setting.gap - size.height + away,
                    size.height - HEIGHT,
                ),
            };
            let row_x = match island.place {
                Place::Middle => (size.width - row_width) / 2.0,
                _ if from_right => size.width - row_width,
                _ => 0.0,
            };
            let mut children = Vec::new();
            for (node, start) in items.into_iter().zip(starts) {
                let y = row_y + (HEIGHT - node.size().height) / 2.0;
                children.push(node.move_to(Point::new(whole(row_x + start), y)));
            }
            // They start next to the row and come from under it
            let mut edge = if from_right {
                row_x + INSET - SPACING
            } else {
                row_x + row_width - INSET + SPACING
            };
            let count = extras.len();
            for (index, node) in extras.into_iter().enumerate() {
                let width = node.size().width;
                let y = row_y + (HEIGHT - node.size().height) / 2.0;
                let late = SLIDE * (1.0 - in_turn(island.open.wide, index, count));
                let x = if from_right {
                    edge -= width;
                    let x = edge + late;
                    edge -= SPACING;
                    x
                } else {
                    let x = edge - late;
                    edge += width + SPACING;
                    x
                };
                children.push(node.move_to(Point::new(whole(x), y)));
            }
            if let Some(node) = menu {
                let x = match island.place {
                    Place::Middle => (size.width - node.size().width) / 2.0,
                    _ if from_right => size.width - node.size().width,
                    _ => 0.0,
                };
                let y = match setting.edge {
                    Edge::Top if island.shared.is_some() => 0.0,
                    Edge::Top => size.height - high * island.open.tall,
                    // It comes up from behind the row. While it takes another size, its upper end goes
                    // along with the island.
                    Edge::Bottom if island.shared.is_some() => size.height - node.size().height,
                    Edge::Bottom => high * (island.open.tall - 1.0),
                };
                children.push(node.move_to(Point::new(whole(x), y)));
            }
            nodes.push(layout::Node::with_children(size, children).move_to(Point::new(x, y)));
        }
        layout::Node::with_children(screen, nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let setting = self.setting;
        let bounds = layout.bounds();
        let scale = setting.scale;
        let scaled = |area: Rectangle| Rectangle {
            x: area.x * scale,
            y: area.y * scale,
            width: area.width * scale,
            height: area.height * scale,
        };
        let mut hit: Vec<Rectangle> = Vec::new();
        let mut blurred = Vec::new();
        if setting.is_open || self.setting.arranges {
            hit.push(bounds);
        } else if setting.hidden > 0.5 {
            let y = match setting.edge {
                Edge::Top => 0.0,
                Edge::Bottom => bounds.height - EDGE,
            };
            hit.push(Rectangle {
                y,
                height: EDGE,
                ..bounds
            });
        } else {
            // Up to the edge of the screen, so that nobody has to aim
            let height = setting.gap + HEIGHT;
            let y = match setting.edge {
                Edge::Top => 0.0,
                Edge::Bottom => bounds.height - height,
            };
            if setting.strip > 0.0 {
                hit.push(Rectangle {
                    y,
                    height,
                    ..bounds
                });
            }
            hit.extend(layout.children().map(|island| {
                let area = island.bounds();
                let edge_gap = if area.x <= setting.gap { area.x } else { 0.0 };
                let end = area.x + area.width;
                let end_gap = bounds.width - end;
                Rectangle {
                    x: area.x - edge_gap,
                    y,
                    width: area.width
                        + edge_gap
                        + if end_gap <= setting.gap { end_gap } else { 0.0 },
                    height,
                }
            }));
            // A menu that is open only while it is pointed at
            let state = tree.state.downcast_ref::<State>();
            let islands = self.islands.iter().zip(&state.menus);
            for ((island, refit), layout) in islands.zip(layout.children()) {
                match self.outline(island, layout.bounds(), refit.row) {
                    Some(outline) => hit.extend([outline.gap(), outline.menu]),
                    None if island.open.is_out() => hit.push(layout.bounds()),
                    None => {}
                }
            }
        }
        if setting.edge == Edge::Bottom && setting.height > bounds.height {
            // Where they will be once the surface has grown for a menu. Otherwise the pointer is
            // outside for a moment, and COSMIC tells that it is back only when it moves again.
            let lower = Vector::new(0.0, setting.height - bounds.height);
            let grown: Vec<Rectangle> = hit.iter().map(|area| *area + lower).collect();
            hit.extend(grown);
        }
        let state = tree.state.downcast_ref::<State>();
        let mut add_blur = |area: Rectangle, radius: Radius| {
            let Some(visible) = area.intersection(&bounds) else {
                return;
            };
            blurred.extend(rounded_region(
                scale_rect(visible, scale),
                scale_radius(radius, scale),
            ));
        };
        if setting.strip > 0.0
            && let Some((strip_area, _)) = self.strip_rect(bounds)
            && self
                .islands
                .iter()
                .find(|it| it.place != Place::Middle)
                .is_some_and(|it| it.paint.blur)
        {
            add_blur(strip_area, Radius::default());
        }
        let islands = self.islands.iter().zip(&state.menus);
        for ((island, refit), layout) in islands.zip(layout.children()) {
            let area = layout.bounds();
            let paint = island.paint;
            match self.outline(island, area, refit.row) {
                Some(outline) => {
                    if paint.blur && setting.strip < 1.0 && !island.items.is_empty() {
                        add_blur(outline.row, self.corners(island.place, HEIGHT / 2.0));
                    }
                    if paint.menu_blur && outline.menu.width > 0.0 && outline.menu.height > 0.0 {
                        add_blur(outline.menu, self.menu_corners(island, outline));
                    }
                }
                None if !island.open.is_out() => {
                    if paint.blur && setting.strip < 1.0 && !island.items.is_empty() {
                        add_blur(area, self.corners(island.place, HEIGHT / 2.0));
                    }
                }
                None => {
                    let open = island.open.tall.min(1.0);
                    let cover = mix(paint.cover, paint.menu_cover, open);
                    let blurs = (paint.menu_blur || (paint.blur && open < 0.99)) && cover < 1.0;
                    if blurs {
                        let radius = mix(HEIGHT / 2.0, paint.radius, open);
                        add_blur(area, self.corners(island.place, radius));
                    }
                }
            }
        }
        let hit = hit
            .into_iter()
            .filter_map(|area| scaled(area).to_add().ok());
        operation.custom(None, bounds, &mut InputRegionActions(hit.collect()));
        submit_blur(operation, bounds, blurred);

        let mut trees = tree.children.iter_mut();
        for (island, layout) in self.islands.iter_mut().zip(layout.children()) {
            let menu = island.menu.as_mut().map(|(menu, ..)| menu);
            let items = island.items.iter_mut().chain(&mut island.extras);
            let content = items.map(|item| &mut item.content).chain(menu);
            for ((content, tree), layout) in content.zip(&mut trees).zip(layout.children()) {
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
        let state = tree.state.downcast_mut::<State>();
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            // Asks about the moment on screen, so the end of a movement gets drawn too
            let is_moving = state.menus.iter().any(|menu| menu.is_moving(state.now));
            state.now = *now;
            if is_moving {
                shell.invalidate_layout();
                shell.request_redraw();
            }
        }
        if self.setting.arranges && self.drag(state, event, layout, cursor, shell) {
            return;
        }

        // Next to the edge of the screen, the pointer counts as being on the row
        let cursor = self.pulled_in(layout, cursor);
        let order = self.order();
        let over = order.into_iter().find(|index| {
            let mut layouts = layout.children();
            let island = &self.islands[*index];
            let is_there = !island.items.is_empty() || island.open.is_out();
            let row = state.menus[*index].row;
            is_there
                && layouts
                    .nth(*index)
                    .is_some_and(|it| self.is_over(island, it.bounds(), row, cursor))
        });

        self.point(state, event, layout, over, cursor, shell);

        let mut trees = tree.children.iter_mut();
        for (index, (island, layout)) in self.islands.iter_mut().zip(layout.children()).enumerate()
        {
            let is_over = over == Some(index);
            let area = layout.bounds();
            let inner = if is_over {
                cursor
            } else {
                mouse::Cursor::Unavailable
            };
            // What an open menu covers can't be seen, so it can't be clicked either
            let is_whole = island.open.takes_clicks();
            let count = island.items.len();
            let menu = island.menu.as_mut().map(|(menu, ..)| menu);
            let items = island.items.iter_mut().chain(&mut island.extras);
            let content = items.map(|item| &mut item.content).chain(menu);
            let content = content.zip(&mut trees).zip(layout.children());
            for (place, ((content, tree), layout)) in content.enumerate() {
                let cursor = if place < count || is_whole {
                    inner
                } else {
                    mouse::Cursor::Unavailable
                };
                content.as_widget_mut().update(
                    tree,
                    event,
                    layout,
                    cursor,
                    renderer,
                    clipboard,
                    shell,
                    &area.intersection(viewport).unwrap_or(area),
                );
            }
        }
        if shell.is_event_captured() {
            return;
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(_)) if over.is_none() => {
                if let Some(message) = &self.outside {
                    shell.publish(message.clone());
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if let Some(message) = &self.right {
                    shell.publish(message.clone());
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
        theme: &Theme,
        style: &Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let layouts: Vec<Layout<'_>> = layout.children().collect();
        self.draw_strip(renderer, bounds, &layouts, state);

        let cursor = self.pulled_in(layout, cursor);
        let mut order = self.order();
        order.reverse();
        let mut starts = Vec::new();
        let mut start = 0;
        for island in &self.islands {
            starts.push(start);
            start += island.items.len() + island.extras.len() + usize::from(island.menu.is_some());
        }
        for index in order {
            let island = &self.islands[index];
            if island.items.is_empty() && !self.setting.arranges {
                continue;
            }
            let layout = layouts[index];
            let area = layout.bounds();
            if island.items.is_empty() {
                let quad = Quad {
                    bounds: area,
                    border: iced::border::rounded(HEIGHT / 2.0)
                        .color(self.colors.dots_color().scale_alpha(0.5))
                        .width(1.0),
                    ..Quad::default()
                };
                renderer.fill_quad(quad, Color::TRANSPARENT);
                continue;
            }
            // Its shadow reaches outside. The layer ends with the shadow, because Mesa's software
            // drivers lose a back whose layer is as large as the window. When `square > 0`, clip
            // at the screen edge so the shifted 1 px edge border stays cleanly outside the layer.
            let outline = self.outline(island, area, state.menus[index].row);
            let mut layer = area.expand(SHADOW);
            if self.setting.square > 0.0 {
                match self.setting.edge {
                    Edge::Top => {
                        let cut = area.y - layer.y;
                        if cut > 0.0 {
                            layer.y = area.y;
                            layer.height = (layer.height - cut).max(0.0);
                        }
                    }
                    Edge::Bottom => {
                        let end = area.y + area.height;
                        let cut = layer.y + layer.height - end;
                        if cut > 0.0 {
                            layer.height = (layer.height - cut).max(0.0);
                        }
                    }
                }
            }
            renderer.with_layer(layer, |renderer| match outline {
                Some(outline) => self.draw_parts(renderer, island, outline),
                None => self.draw_back(renderer, island, area),
            });
            renderer.with_layer(area, |renderer| {
                self.draw_content(
                    &tree.children[starts[index]..],
                    renderer,
                    (theme, style),
                    (island, layout, outline),
                    cursor,
                    state,
                );
            });
        }
        if let Some(drag) = state.drag.as_ref().filter(|drag| drag.moves) {
            renderer.with_layer(*viewport, |renderer| {
                self.draw_drag(tree, renderer, (theme, style), layout, drag, viewport);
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
        let state = tree.state.downcast_ref::<State>();
        if state.drag.as_ref().is_some_and(|drag| drag.moves) {
            return mouse::Interaction::Grabbing;
        }
        let cursor = self.pulled_in(layout, cursor);
        let mut starts = Vec::new();
        let mut start = 0;
        for island in &self.islands {
            starts.push(start);
            start += island.items.len() + island.extras.len() + usize::from(island.menu.is_some());
        }
        let layouts: Vec<Layout<'_>> = layout.children().collect();
        let found = self.order().into_iter().find(|index| {
            let row = state.menus[*index].row;
            self.is_over(&self.islands[*index], layouts[*index].bounds(), row, cursor)
        });
        let Some(index) = found else {
            return mouse::Interaction::None;
        };
        let island = &self.islands[index];
        let items = island.items.iter().chain(&island.extras);
        let menu = island.menu.iter().map(|(menu, ..)| menu);
        let content = items.map(|item| &item.content).chain(menu);
        let content = content.zip(&tree.children[starts[index]..]);
        content
            .zip(layouts[index].children())
            .filter(|(_, layout)| cursor.is_over(layout.bounds()))
            .map(|((content, tree), layout)| {
                let content = content.as_widget();
                content.mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let mut trees = tree.children.iter_mut();
        let mut found = Vec::new();
        for (island, layout) in self.islands.iter_mut().zip(layout.children()) {
            let menu = island.menu.as_mut().map(|(menu, ..)| menu);
            let items = island.items.iter_mut().chain(&mut island.extras);
            let content = items.map(|item| &mut item.content).chain(menu);
            for ((content, tree), layout) in content.zip(&mut trees).zip(layout.children()) {
                let content = content.as_widget_mut();
                found.extend(content.overlay(tree, layout, renderer, viewport, translation));
            }
        }
        (!found.is_empty()).then(|| overlay::Group::with_children(found).overlay())
    }
}

impl<M: Clone> Islands<'_, M> {
    /// Moves the pointer onto the row if it is between that and the edge of the screen.
    fn pulled_in(&self, layout: Layout<'_>, cursor: mouse::Cursor) -> mouse::Cursor {
        let mouse::Cursor::Available(at) = cursor else {
            return cursor;
        };
        let bounds = layout.bounds();
        let gap = self.setting.gap + 1.0;
        let y = match self.setting.edge {
            Edge::Top => at.y.max(bounds.y + gap),
            Edge::Bottom => at.y.min(bounds.y + bounds.height - gap),
        };
        let x = at.x.clamp(bounds.x + gap, bounds.x + bounds.width - gap);
        mouse::Cursor::Available(Point::new(x, y))
    }

    /// Tells when the pointer has moved to something else. What moves under a pointer that rests doesn't
    /// count, so nothing opens because something closed.
    fn point(
        &self,
        state: &mut State,
        event: &Event,
        layout: Layout<'_>,
        over: Option<usize>,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, M>,
    ) {
        let Some(point) = &self.point else {
            return;
        };
        let found =
            over.and_then(|index| Some((&self.islands[index], layout.children().nth(index)?)));
        let pointed = found.map_or(Pointed::Away, |(island, layout)| {
            let items = island.items.iter().chain(&island.extras);
            let mut items = items.zip(layout.children());
            let item = items.find(|(_, layout)| cursor.is_over(layout.bounds()));
            Pointed::At(island.place, item.map(|(item, _)| item.applet))
        });
        if matches!(event, Event::Mouse(_)) && state.pointed != pointed {
            state.pointed = pointed;
            shell.publish(point(pointed));
        }
        let is_press = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                | Event::Touch(touch::Event::FingerPressed { .. })
        );
        let is_open = found.is_some_and(|(island, _)| island.open.is_out());
        if is_press && is_open && matches!(pointed, Pointed::At(_, None)) {
            shell.publish(point(Pointed::Press));
        }
    }

    /// Follows something that is dragged. True if nothing else is to hear of the event.
    fn drag(
        &self,
        state: &mut State,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, M>,
    ) -> bool {
        let Some(at) = cursor.position() else {
            return false;
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let cursor = self.pulled_in(layout, cursor);
                let mut found = None;
                for (island, layout) in self.islands.iter().zip(layout.children()) {
                    for (item, layout) in island.items.iter().zip(layout.children()) {
                        if !item.applet.is_fixed() && cursor.is_over(layout.bounds()) {
                            found = Some(item.applet);
                        }
                    }
                }
                state.drag = found.map(|applet| Drag {
                    applet,
                    start: at,
                    at,
                    moves: false,
                });
                false
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let Some(drag) = &mut state.drag else {
                    return false;
                };
                drag.at = at;
                drag.moves |= at.distance(drag.start) > DRAG;
                shell.request_redraw();
                drag.moves
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let Some(drag) = state.drag.take().filter(|drag| drag.moves) else {
                    return false;
                };
                if let Some(drop) = &self.drop {
                    shell.publish(drop(drag.applet, self.target(layout, drag.at)));
                }
                shell.request_redraw();
                true
            }
            _ => false,
        }
    }

    /// Where the full-width strip sits when `setting.strip > 0`, and the y of its inner hairline.
    fn strip_rect(&self, bounds: Rectangle) -> Option<(Rectangle, f32)> {
        let setting = self.setting;
        if setting.strip <= 0.0 {
            return None;
        }
        let away = self.away();
        let height = HEIGHT + setting.gap;
        // It comes in from the edge of the screen
        let late = height * (1.0 - setting.strip);
        let (y, line_y) = match setting.edge {
            Edge::Top => (away - late, away - late + height - 1.0),
            Edge::Bottom => {
                let y = bounds.height - height + away + late;
                (y, y)
            }
        };
        Some((
            Rectangle {
                y,
                height,
                ..bounds
            },
            line_y,
        ))
    }

    /// Draws the line behind all islands, fading out under open `Menus::Whole` islands so
    /// translucent panels never double-blend or draw a seam across the top of an open menu.
    fn draw_strip(
        &self,
        renderer: &mut Renderer,
        bounds: Rectangle,
        layouts: &[Layout<'_>],
        state: &State,
    ) {
        let Some((strip, line_y)) = self.strip_rect(bounds) else {
            return;
        };
        let Some(island) = self.islands.iter().find(|it| it.place != Place::Middle) else {
            return;
        };
        let surface = island.paint.surface.scale_alpha(island.paint.cover);
        let border = island.paint.line.scale_alpha(island.paint.panel_opacity);

        // Open `Menus::Whole` islands draw their own full background over the strip row.
        let mut cutouts: Vec<(f32, f32, f32)> = self
            .islands
            .iter()
            .zip(&state.menus)
            .zip(layouts)
            .filter_map(|((island, refit), layout)| {
                let area = layout.bounds();
                if island.open.is_out() && self.outline(island, area, refit.row).is_none() {
                    let open = island.open.tall.min(1.0);
                    Some((
                        area.x.max(bounds.x),
                        (area.x + area.width).min(bounds.x + bounds.width),
                        open,
                    ))
                } else {
                    None
                }
            })
            .collect();
        cutouts.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut draw_span = |x0: f32, x1: f32, share: f32| {
            let width = x1 - x0;
            if width <= 0.0 || share <= 0.0 {
                return;
            }
            fill(
                renderer,
                Rectangle {
                    x: x0,
                    width,
                    ..strip
                },
                surface.scale_alpha(share),
            );
            fill(
                renderer,
                Rectangle {
                    x: x0,
                    y: line_y,
                    width,
                    height: 1.0,
                },
                border.scale_alpha(share),
            );
        };

        let mut cursor = bounds.x;
        let end = bounds.x + bounds.width;
        for (x0, x1, open) in cutouts {
            if x0 > cursor {
                draw_span(cursor, x0, 1.0);
            }
            let span_start = x0.max(cursor);
            if x1 > span_start {
                draw_span(span_start, x1, (1.0 - open).clamp(0.0, 1.0));
                cursor = x1;
            }
        }
        if cursor < end {
            draw_span(cursor, end, 1.0);
        }
    }

    /// Extends the screen-edge side of `area` outward by `self.setting.square` so the 1 px
    /// screen-edge border sits outside the clipped layer instead of needing a double-alpha patch.
    fn joined_bounds(&self, area: Rectangle) -> Rectangle {
        let shift = self.setting.square;
        if shift <= 0.0 {
            return area;
        }
        match self.setting.edge {
            Edge::Top => Rectangle {
                y: area.y - shift,
                height: area.height + shift,
                ..area
            },
            Edge::Bottom => Rectangle {
                height: area.height + shift,
                ..area
            },
        }
    }

    fn draw_back(&self, renderer: &mut Renderer, island: &Island<'_, M>, area: Rectangle) {
        let paint = island.paint;
        let closed = HEIGHT / 2.0;
        let open = island.open.tall.min(1.0);
        let radius = mix(closed, paint.radius, open);
        // On the line, islands have no background of their own until they open
        let own = (1.0 - self.setting.strip).max(open);
        if own <= 0.0 {
            return;
        }
        let cover = mix(paint.cover, paint.menu_cover, open) * own;
        let fill_color = paint.surface.scale_alpha(cover);
        let closed_line = paint.line.scale_alpha(paint.panel_opacity);
        let raw_line = between(closed_line, paint.menu_line, open).scale_alpha(own);
        let border_color = over(raw_line, fill_color);
        let quad = Quad {
            bounds: self.joined_bounds(area),
            border: iced::Border {
                color: border_color,
                width: 1.0,
                radius: self.corners(island.place, radius),
            },
            shadow: Shadow {
                color: self.colors.shadow_color().scale_alpha(open),
                offset: Vector::new(0.0, 12.0),
                blur_radius: 32.0,
            },
            ..Quad::default()
        };
        renderer.fill_quad(quad, fill_color);
    }

    /// The corners of a menu that is a piece of its own
    fn menu_corners(&self, island: &Island<'_, M>, outline: Outline) -> Radius {
        let round = PIECE.min(outline.menu.height / 2.0);
        // Notches and the line are square at the sides of the screen
        let at_side = round * (1.0 - self.setting.square);
        let left = if island.place == Place::FarLeft {
            at_side
        } else {
            round
        };
        let right = if island.place == Place::FarRight {
            at_side
        } else {
            round
        };
        Radius {
            top_left: left,
            top_right: right,
            bottom_right: right,
            bottom_left: left,
        }
    }

    /// Draws the back of an open island whose row and menu are two parts.
    fn draw_parts(&self, renderer: &mut Renderer, island: &Island<'_, M>, outline: Outline) {
        let paint = island.paint;
        let Outline { row, menu } = outline;
        let closed = HEIGHT / 2.0;
        let open = island.open.tall.min(1.0);

        // A row on the line has no background of its own
        let own = 1.0 - self.setting.strip;
        let shadow = Shadow {
            color: self.colors.shadow_color().scale_alpha(open),
            offset: Vector::new(0.0, 12.0),
            blur_radius: 32.0,
        };

        let menu_corners = self.menu_corners(island, outline);
        if menu.height > 0.0 {
            let menu_fill = paint.surface.scale_alpha(paint.menu_cover);
            let menu_quad = Quad {
                bounds: menu,
                border: iced::Border {
                    color: over(paint.menu_line, menu_fill),
                    width: 1.0,
                    radius: menu_corners,
                },
                shadow,
                ..Quad::default()
            };
            renderer.fill_quad(menu_quad, menu_fill);
        }
        if own > 0.0 {
            let row_fill = paint.surface.scale_alpha(paint.cover * own);
            let row_border = over(paint.line.scale_alpha(paint.panel_opacity * own), row_fill);
            let row_shadow = Shadow {
                color: shadow.color.scale_alpha(own * paint.panel_opacity),
                ..shadow
            };
            let row_quad = Quad {
                bounds: self.joined_bounds(row),
                border: iced::Border {
                    color: row_border,
                    width: 1.0,
                    radius: self.corners(island.place, closed),
                },
                shadow: row_shadow,
                ..Quad::default()
            };
            renderer.fill_quad(row_quad, row_fill);
        }
    }

    fn draw_content(
        &self,
        trees: &[Tree],
        renderer: &mut Renderer,
        (theme, style): (&Theme, &Style),
        (island, layout, outline): (&Island<'_, M>, Layout<'_>, Option<Outline>),
        cursor: mouse::Cursor,
        state: &State,
    ) {
        let area = layout.bounds();
        let row_y = match self.setting.edge {
            Edge::Top => area.y,
            Edge::Bottom => area.y + area.height - HEIGHT,
        };
        if island.shared.is_some() {
            let row = Rectangle {
                y: row_y,
                height: HEIGHT,
                ..outline.map_or(area, |outline| outline.row)
            };
            self.draw_menu(
                trees,
                renderer,
                (theme, style),
                (island, layout, outline),
                cursor,
                state,
            );
            let rest = island.items.len() + island.extras.len();
            let menu = island.menu.as_ref().zip(layout.children().nth(rest));
            // The row is drawn on its own, since what is beside it isn't part of the island
            renderer.with_layer(row, |renderer| {
                if let Some(((menu, ..), layout)) = menu {
                    let menu = menu.as_widget();
                    menu.draw(&trees[rest], renderer, theme, style, layout, cursor, &row);
                }
            });
            // On top of that, which would otherwise be drawn after it
            renderer.with_layer(row, |renderer| {
                let items = island.items.iter().zip(trees).zip(layout.children());
                for ((item, tree), layout) in items {
                    let content = item.content.as_widget();
                    content.draw(tree, renderer, theme, style, layout, cursor, &row);
                }
            });
            return;
        }
        let dragged = state.drag.as_ref().filter(|drag| drag.moves);
        let items = island.items.iter().chain(&island.extras);
        let count = island.items.len();
        let extras = island.extras.len();
        // What slides in comes from under the row, and stays clear of the round end of it
        let round = HEIGHT / 2.0 * (1.0 - island.open.wide);
        let own = layout.children().take(count).map(|item| item.bounds());
        let own = own.reduce(|all, item| all.union(&item)).unwrap_or(area);
        let row = outline.map_or(area, |outline| outline.row);
        let (left, right) = if is_from_right(island.place) {
            (row.x + round, own.x)
        } else {
            (own.x + own.width, row.x + row.width - round)
        };
        let extras_area = Rectangle {
            x: left,
            y: row_y,
            width: (right - left).max(0.0),
            height: HEIGHT,
        };
        for (index, ((item, tree), layout)) in items.zip(trees).zip(layout.children()).enumerate() {
            let bounds = layout.bounds();
            let content = item.content.as_widget();
            if index >= count {
                let shown = in_turn(island.open.wide, index - count, extras);
                let Some(visible) = extras_area.intersection(&bounds) else {
                    continue;
                };
                let row_alpha = match outline {
                    Some(_) => island.paint.cover,
                    None => mix(
                        island.paint.cover,
                        island.paint.menu_cover,
                        island.open.tall.min(1.0),
                    ),
                };
                let cover = island.paint.surface.scale_alpha(row_alpha * (1.0 - shown));
                renderer.with_layer(visible, |renderer| {
                    content.draw(tree, renderer, theme, style, layout, cursor, &visible);
                });
                if shown < 1.0 && row_alpha > 0.0 {
                    renderer.with_layer(visible, |renderer| fill(renderer, visible, cover));
                }
                continue;
            }
            content.draw(tree, renderer, theme, style, layout, cursor, &area);
            if item.is_apart && index > 0 {
                let line = Rectangle {
                    x: bounds.x - LINE_ROOM / 2.0 - LINE.width / 2.0,
                    y: row_y + (HEIGHT - LINE.height) / 2.0,
                    width: LINE.width,
                    height: LINE.height,
                };
                fill(renderer, line, island.paint.line);
            }
            if dragged.is_some_and(|drag| drag.applet == item.applet) {
                let veil = island.paint.surface.scale_alpha(island.paint.cover * 0.7);
                renderer.with_layer(area, |renderer| fill(renderer, bounds, veil));
            }
        }
        self.draw_name(renderer, island, layout, row_y);
        self.draw_menu(
            trees,
            renderer,
            (theme, style),
            (island, layout, outline),
            cursor,
            state,
        );
    }

    /// Draws the name of the open menu into what is free of the row, if it fits there.
    fn draw_name(
        &self,
        renderer: &mut Renderer,
        island: &Island<'_, M>,
        layout: Layout<'_>,
        row_y: f32,
    ) {
        let shown = part(island.open.shown, 0.3, 1.0);
        if self.form() != Form::Whole || island.menu.is_none() || shown <= 0.0 {
            return;
        }
        let area = layout.bounds();
        let count = island.items.len() + island.extras.len();
        let row = layout.children().take(count).map(|item| item.bounds());
        let Some(row) = row.reduce(|all, item| all.union(&item)) else {
            return;
        };
        let from_right = is_from_right(island.place);
        let free = if from_right {
            row.x - area.x
        } else {
            area.x + area.width - row.x - row.width
        };
        let font = self.colors.strong();
        let width = self.colors.width_in(&island.name, NAME, font).ceil() + 1.0;
        if width + NAME_INSET + INSET > free {
            return;
        }
        let x = if from_right {
            area.x + NAME_INSET
        } else {
            area.x + area.width - NAME_INSET - width
        };
        let name = Text {
            content: island.name.clone(),
            bounds: Size::new(width, HEIGHT),
            size: NAME.into(),
            line_height: LineHeight::default(),
            font,
            align_x: Alignment::Left,
            align_y: Vertical::Center,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::None,
        };
        let at = Point::new(x, row_y + HEIGHT / 2.0);
        renderer.fill_text(name, at, self.colors.text().scale_alpha(shown), area);
    }

    fn draw_menu(
        &self,
        trees: &[Tree],
        renderer: &mut Renderer,
        (theme, style): (&Theme, &Style),
        (island, layout, outline): (&Island<'_, M>, Layout<'_>, Option<Outline>),
        cursor: mouse::Cursor,
        state: &State,
    ) {
        let area = layout.bounds();
        let surface = island.paint.surface.scale_alpha(island.paint.menu_cover);
        let rest = island.items.len() + island.extras.len();
        let Some(((menu, ..), menu_layout)) = island.menu.as_ref().zip(layout.children().nth(rest))
        else {
            return;
        };
        let below = match (self.setting.edge, outline) {
            (_, Some(Outline { menu, .. })) => Rectangle {
                y: menu.y + 1.0,
                height: menu.height - 2.0,
                ..menu
            },
            (Edge::Top, None) => Rectangle {
                y: area.y + HEIGHT,
                height: area.height - HEIGHT - 1.0,
                ..area
            },
            (Edge::Bottom, None) => Rectangle {
                y: area.y + 1.0,
                height: area.height - HEIGHT - 1.0,
                ..area
            },
        };
        if below.height <= 0.0 {
            return;
        }
        let refits = state.menus.iter().zip(&self.islands);
        let mut refits = refits.filter(|(_, other)| other.place == island.place);
        let refit = refits.next().map(|(refit, _)| refit);
        let fresh = refit.map_or(1.0, |refit| refit.fresh.at(state.now));
        let is_moving = refit.is_some_and(|refit| refit.is_moving(state.now));
        let open = island.open;
        let shown = part(open.shown, 0.2, 0.95) * fresh;
        let settled = open.settled();
        let is_top = self.setting.edge == Edge::Top;
        // The sides that move
        let sides: &[Side] = match island.place {
            Place::Middle => &[Side::Left, Side::Right],
            place if is_from_right(place) => &[Side::Left],
            _ => &[Side::Right],
        };
        // Content can't be cut off along round corners, so it stays clear of them on its way
        let clear = CLEAR / 3.0 * (1.0 - settled);
        let beside = 1.0 - part(open.wide, 0.8, 1.0);
        let at_side = |side| {
            if sides.contains(&side) {
                CLEAR / 2.0 * beside
            } else {
                0.0
            }
        };
        let near = CLEAR / 6.0 * beside;
        let inside = below.shrink(iced::Padding {
            top: if is_top { near } else { clear },
            right: at_side(Side::Right),
            bottom: if is_top { clear } else { near },
            left: at_side(Side::Left),
        });
        // It follows the edge that moves
        let late = RISE * (1.0 - open.shown * fresh);
        let late = Vector::new(0.0, if is_top { -late } else { late });
        if shown <= 0.0 {
            return;
        }
        renderer.with_layer(inside, |renderer| {
            let menu = menu.as_widget();
            let tree = &trees[rest];
            renderer.with_translation(late, |renderer| {
                let seen = inside + late * -1.0;
                menu.draw(tree, renderer, theme, style, menu_layout, cursor, &seen);
            });
        });
        if shown < 1.0 || settled < 1.0 || is_moving {
            let inner = Rectangle {
                x: below.x + 1.0,
                width: below.width - 2.0,
                ..below
            };
            let radius = match outline {
                Some(outline) => self.menu_corners(island, outline),
                // Its upper end is under the row
                None => {
                    let all = self.corners(island.place, island.paint.radius);
                    match self.setting.edge {
                        Edge::Top => all.top(0.0),
                        Edge::Bottom => all.bottom(0.0),
                    }
                }
            };
            renderer.with_layer(inner, |renderer| {
                let cover = (1.0 - shown, 1.0 - part(open.tall, 0.85, 1.0));
                let far = if is_top { Side::Bottom } else { Side::Top };
                veil(renderer, inner, radius, surface, cover, far);
                for side in sides {
                    veil(renderer, inside, 0.0.into(), surface, (0.0, beside), *side);
                }
            });
        }
    }

    /// Draws what is dragged at the pointer, and a line where it would go.
    fn draw_drag(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        (theme, style): (&Theme, &Style),
        layout: Layout<'_>,
        drag: &Drag,
        viewport: &Rectangle,
    ) {
        let accent = self.colors.accent_color();
        if let Some((place, index)) = self.target(layout, drag.at) {
            let mut places = self.islands.iter().zip(layout.children());
            if let Some((island, layout)) = places.find(|(island, _)| island.place == place) {
                let area = layout.bounds();
                let items: Vec<Rectangle> = layout
                    .children()
                    .take(island.items.len())
                    .map(|item| item.bounds())
                    .collect();
                let x = match (items.get(index), items.last()) {
                    (Some(item), _) => item.x - 1.5,
                    (None, Some(item)) => item.x + item.width,
                    (None, None) => area.center_x(),
                };
                let mark = Rectangle {
                    x: x - 0.5,
                    y: area.center_y() - 11.0,
                    width: 2.0,
                    height: 22.0,
                };
                fill(renderer, mark, accent);
            }
        }
        let mut index = 0;
        for (island, layout) in self.islands.iter().zip(layout.children()) {
            for (place, (item, layout)) in island.items.iter().zip(layout.children()).enumerate() {
                if item.applet != drag.applet {
                    continue;
                }
                let bounds = layout.bounds();
                let back = Rectangle {
                    x: drag.at.x - bounds.width / 2.0 - 4.0,
                    y: drag.at.y - 16.0,
                    width: bounds.width + 8.0,
                    height: 32.0,
                };
                let quad = Quad {
                    bounds: back,
                    border: iced::border::rounded(16.0).color(accent).width(1.0),
                    shadow: Shadow {
                        color: self.colors.shadow_color(),
                        offset: Vector::new(0.0, 6.0),
                        blur_radius: 18.0,
                    },
                    ..Quad::default()
                };
                renderer.fill_quad(
                    quad,
                    island
                        .paint
                        .surface
                        .scale_alpha(island.paint.cover.max(0.85)),
                );
                let way = drag.at - bounds.center();
                let tree = &tree.children[index + place];
                renderer.with_layer(back, |renderer| {
                    renderer.with_translation(way, |renderer| {
                        let content = item.content.as_widget();
                        let nowhere = mouse::Cursor::Unavailable;
                        content.draw(tree, renderer, theme, style, layout, nowhere, viewport);
                    });
                });
            }
            index += island.items.len() + island.extras.len() + usize::from(island.menu.is_some());
        }
    }
}

fn fill(renderer: &mut Renderer, bounds: Rectangle, color: Color) {
    let quad = Quad {
        bounds,
        ..Quad::default()
    };
    renderer.fill_quad(quad, color);
}

impl<'a, M: Clone + 'a> From<Islands<'a, M>> for Element<'a, M> {
    fn from(islands: Islands<'a, M>) -> Self {
        Element::new(islands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_has_room_for_lines() {
        assert_eq!(row(&[], &[]).0, 2.0 * INSET);
        let (width, starts) = row(&[20.0, 30.0, 10.0], &[false, false, true]);
        assert_eq!(starts, [4.0, 25.0, 64.0]);
        assert_eq!(width, 78.0);
        assert_eq!(extras_width(&[30.0, 30.0]), 62.0);
    }

    #[test]
    fn a_menu_falls_before_it_shows_what_is_in_it() {
        let start = Instant::now();
        let later = |milliseconds| start + std::time::Duration::from_millis(milliseconds);
        let mut unfold = Unfold::default();
        assert!(!unfold.at(start).is_out());
        unfold.go(true, start);
        let early = unfold.at(later(70));
        assert!(early.tall > early.wide && early.wide > early.shown);
        assert!(!early.takes_clicks());
        assert!(!unfold.is_moving(later(600)));
        assert!(unfold.at(later(600)).takes_clicks());

        // It turns around on its way, and what is in it goes first
        unfold.go(false, later(600));
        let early = unfold.at(later(660));
        assert!(early.shown < early.wide && early.shown < early.tall);
        assert!(!early.takes_clicks());
        unfold.go(true, later(660));
        assert_eq!(unfold.at(later(660)).tall, early.tall);
        unfold.go(false, later(660));
        assert!(!unfold.at(later(1300)).is_out());
    }

    #[test]
    fn beside_the_row_is_outside() {
        let area = |x, y, width, height| Rectangle::new(Point::new(x, y), Size::new(width, height));
        let below = Outline {
            row: area(300.0, 0.0, 100.0, HEIGHT),
            menu: area(0.0, HEIGHT + APART, 400.0, 200.0),
        };
        assert!(below.holds(Point::new(350.0, 10.0)));
        assert!(below.holds(Point::new(50.0, 100.0)));
        assert!(!below.holds(Point::new(50.0, 10.0)));
        // A menu above its row, with room between them
        let pieces = Outline {
            row: area(0.0, 206.0, 100.0, HEIGHT),
            menu: area(0.0, 0.0, 400.0, 200.0),
        };
        assert!(pieces.holds(Point::new(50.0, 203.0)));
        assert!(!pieces.holds(Point::new(200.0, 203.0)));
    }

    #[test]
    fn a_blurred_area_has_round_ends() {
        let area = Rectangle::new(Point::new(8.0, 8.0), Size::new(100.0, 34.0));
        let region = rounded_region(area, Radius::from(17.0));
        let first = region.iter().find(|part| part.y == 8).unwrap();
        assert!(first.x > 14 && first.width < 90);
        assert!(region.iter().all(|part| part.y >= 8 && part.y < 42));
    }
}
