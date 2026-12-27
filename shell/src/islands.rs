//! The islands of the panel. Each holds a row of applets and grows for the menu of one of them. Then
//! more applets slide in next to its row, into the space that the menu makes.

use std::time::{Duration, Instant};

use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Shadow, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay,
        renderer::{Quad, Renderer as _, Style},
        widget::{Operation, Tree, tree},
    },
    border::Radius,
    touch, window,
};
use iced_exwlshell::{
    BlurRegions, InputRegionActions, IntoRegionAction as _, reexport::BlurRegion,
};

use crate::{
    kit::Colors,
    motion::{Motion, mix},
    panel::{Applet, Edge, Menus, Place},
};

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
/// How long an island takes to fit another menu, in milliseconds
const REFIT: u64 = 280;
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
/// The corners of an island with its menu, which are those of a leaf like in a tile that is on: two
/// opposite each other are round, and the other two sharp
const LEAF: f32 = 28.0;
const SHARP: f32 = 6.0;
/// The corner inside, where the row stands on its menu
const INSIDE: f32 = 16.0;
/// How far the shadow of an open menu reaches, downwards.
const SHADOW: f32 = 48.0;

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
    /// How wide the row gets if the menu has something in it as well, beside the applets. The menu then
    /// starts with the row.
    pub shared: Option<f32>,
    /// How far it is open
    pub open: f32,
    pub paint: Paint,
}

/// The colours of an island
#[derive(Debug, Clone, Copy)]
pub struct Paint {
    pub surface: Color,
    pub line: Color,
    /// How much of the surface covers what is behind it while the island is closed
    pub cover: f32,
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
    from: Size,
    /// The size at the last layout
    last: Size,
    progress: Motion,
    /// How far it was at the last layout
    laid: f32,
    /// How wide the row was at the last layout, with what slides in
    row: f32,
}

/// How an island and its menu belong together
#[derive(Debug, Clone, Copy, PartialEq)]
enum Form {
    /// The row is as wide as the menu
    Whole,
    /// The row keeps its width and stands on the menu
    Tab,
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

/// The corners of something at the edge of the screen. Near are those at that edge, and outer are
/// those at the side that the row is at.
struct Corners {
    near_outer: f32,
    near_inner: f32,
    far_outer: f32,
    far_inner: f32,
}

impl Corners {
    fn placed(self, edge: Edge, from_right: bool) -> Radius {
        let [near_left, near_right, far_left, far_right] = if from_right {
            [
                self.near_inner,
                self.near_outer,
                self.far_inner,
                self.far_outer,
            ]
        } else {
            [
                self.near_outer,
                self.near_inner,
                self.far_outer,
                self.far_inner,
            ]
        };
        match edge {
            Edge::Top => Radius {
                top_left: near_left,
                top_right: near_right,
                bottom_right: far_right,
                bottom_left: far_left,
            },
            Edge::Bottom => Radius {
                top_left: far_left,
                top_right: far_right,
                bottom_right: near_right,
                bottom_left: near_left,
            },
        }
    }
}

/// Whether the row stays at the right side while the island grows
fn is_from_right(place: Place) -> bool {
    matches!(place, Place::FarRight | Place::LeftOfCentre)
}

/// Where the round corners of a leaf are. The middle has them like a tile.
fn is_leaf_from_right(place: Place) -> bool {
    place == Place::Middle || is_from_right(place)
}

/// The corner inside and the one beside it, for a menu that is this much wider than its row. In the
/// middle, half of that is at each side.
fn shoulder(place: Place, room: f32) -> (f32, f32) {
    let room = if place == Place::Middle {
        room / 2.0
    } else {
        room
    };
    let inside = (room * 0.4).min(INSIDE);
    (inside, (room - inside).clamp(0.0, LEAF))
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
            // On the line there is nothing beside the row to leave open
            Menus::Tab if self.setting.strip > 0.5 => Form::Whole,
            Menus::Tab => Form::Tab,
        }
    }

    /// Where the parts of an island are. None if it is in one part.
    fn outline(&self, island: &Island<'_, M>, area: Rectangle, row: f32) -> Option<Outline> {
        let form = self.form();
        if form == Form::Whole || island.open <= 0.0 || island.menu.is_none() {
            return None;
        }
        let gap = match form {
            Form::Pieces => APART * island.open,
            _ => 0.0,
        };
        let width = row.min(area.width);
        let x = match island.place {
            Place::Middle => area.x + (area.width - width) / 2.0,
            place if is_from_right(place) => area.x + area.width - width,
            _ => area.x,
        };
        let height = (area.height - HEIGHT - gap).max(0.0);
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
                y: menu_y,
                height,
                ..area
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
            open(*other).total_cmp(&open(*one))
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

impl<M: Clone> Widget<M, Theme, Renderer> for Islands<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        let refit = || Refit {
            menu: None,
            from: Size::ZERO,
            last: Size::ZERO,
            progress: Motion::new(1.0, REFIT),
            laid: 1.0,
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
                full = Size::new(width, node.size().height - shared);
                menu = Some(node);
                if refit.menu != Some(*id) {
                    // Another menu in the same island: go on from the size of the one before
                    if refit.menu.is_some() && island.open >= 1.0 {
                        refit.from = refit.last;
                        refit.progress.restart(0.0, 1.0, Instant::now());
                    }
                    refit.menu = Some(*id);
                }
                let progress = refit.progress.at(state.now);
                refit.laid = progress;
                full = Size::new(
                    mix(refit.from.width, full.width, progress),
                    mix(refit.from.height, full.height, progress),
                );
            } else {
                refit.menu = None;
                refit.progress.jump(1.0);
                refit.laid = 1.0;
            }
            refit.last = full;
            let size = Size::new(
                mix(row_width, full.width, island.open),
                HEIGHT + (apart_by + full.height) * island.open,
            );
            refit.row = match island.shared.filter(|_| island.menu.is_some()) {
                Some(shared) => mix(row_width, shared, island.open),
                None => row_width + extra_width * island.open,
            };
            let from_right = is_from_right(island.place);
            parts.push((
                size,
                HEIGHT + apart_by * island.open,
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
        for (island, (size, head, row_width, starts, from_right, items, extras, menu)) in
            self.islands.iter().zip(parts)
        {
            let x = match island.place {
                Place::FarLeft => setting.gap,
                Place::FarRight => screen.width - setting.gap - size.width,
                Place::LeftOfCentre => center - middle / 2.0 - GAP - size.width,
                Place::RightOfCentre => center + middle / 2.0 + GAP,
                Place::Middle | Place::WithMenu => center - size.width / 2.0,
            };
            // Whole points keep text sharp
            let x = x.round();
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
                children.push(node.move_to(Point::new((row_x + start).round(), y)));
            }
            // They start next to the row and come from under it
            let mut edge = if from_right {
                row_x + INSET - SPACING
            } else {
                row_x + row_width - INSET + SPACING
            };
            for node in extras {
                let width = node.size().width;
                let y = row_y + (HEIGHT - node.size().height) / 2.0;
                let late = SLIDE * (1.0 - island.open);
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
                children.push(node.move_to(Point::new(x, y)));
            }
            if let Some(node) = menu {
                let x = match island.place {
                    Place::Middle => (size.width - node.size().width) / 2.0,
                    _ if from_right => size.width - node.size().width,
                    _ => 0.0,
                };
                let y = match setting.edge {
                    Edge::Top if island.shared.is_some() => 0.0,
                    Edge::Top => head,
                    // It comes up from behind the row
                    Edge::Bottom if island.shared.is_some() => size.height - node.size().height,
                    Edge::Bottom => size.height - head - node.size().height,
                };
                children.push(node.move_to(Point::new(x, y)));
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
                    None if island.open > 0.0 => hit.push(layout.bounds()),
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
        for (island, layout) in self.islands.iter().zip(layout.children()) {
            if island.paint.cover < 1.0 && island.open == 0.0 && !island.items.is_empty() {
                blurred.push(round_region(scaled(layout.bounds()), HEIGHT * scale / 2.0));
            }
        }
        let hit = hit
            .into_iter()
            .filter_map(|area| scaled(area).to_add().ok());
        operation.custom(None, bounds, &mut InputRegionActions(hit.collect()));
        let mut blurred: Vec<BlurRegion> = blurred.into_iter().flatten().collect();
        if blurred.is_empty() {
            // An empty list would leave the last one in place
            blurred.push(BlurRegion::default());
        }
        operation.custom(None, bounds, &mut BlurRegions(blurred));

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
            state.now = *now;
            if state.menus.iter().any(|menu| menu.laid < 1.0) {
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
            let is_there = !island.items.is_empty() || island.open > 0.0;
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
            let is_whole = island.open >= 1.0;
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
        self.draw_strip(renderer, bounds);

        let cursor = self.pulled_in(layout, cursor);
        let mut order = self.order();
        order.reverse();
        let mut starts = Vec::new();
        let mut start = 0;
        for island in &self.islands {
            starts.push(start);
            start += island.items.len() + island.extras.len() + usize::from(island.menu.is_some());
        }
        let layouts: Vec<Layout<'_>> = layout.children().collect();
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
            // drivers lose a back whose layer is as large as the window.
            let outline = self.outline(island, area, state.menus[index].row);
            renderer.with_layer(area.expand(SHADOW), |renderer| match outline {
                Some(outline) => self.draw_parts(renderer, island, outline),
                None => self.draw_back(renderer, island, area),
            });
            if let Some(outline) = outline {
                self.draw_inside(renderer, island, outline);
            }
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
        let is_open = found.is_some_and(|(island, _)| island.open > 0.0);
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

    /// Draws the line behind all islands.
    fn draw_strip(&self, renderer: &mut Renderer, bounds: Rectangle) {
        let setting = self.setting;
        if setting.strip <= 0.0 {
            return;
        }
        let Some(island) = self.islands.iter().find(|it| it.place != Place::Middle) else {
            return;
        };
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
        let surface = island.paint.surface.scale_alpha(island.paint.cover);
        fill(
            renderer,
            Rectangle {
                y,
                height,
                ..bounds
            },
            surface,
        );
        let line = Rectangle {
            y: line_y,
            height: 1.0,
            ..bounds
        };
        fill(renderer, line, island.paint.line);
    }

    fn draw_back(&self, renderer: &mut Renderer, island: &Island<'_, M>, area: Rectangle) {
        let paint = island.paint;
        let closed = HEIGHT / 2.0;
        let radius = mix(closed, paint.radius, island.open);
        // On the line, islands have no background of their own until they open
        let own = if island.place == Place::Middle {
            1.0
        } else {
            (1.0 - self.setting.strip).max(island.open)
        };
        let cover = mix(paint.cover, 1.0, island.open) * own;
        let quad = Quad {
            bounds: area,
            border: iced::Border {
                color: paint.line.scale_alpha(own),
                width: 1.0,
                radius: self.corners(island.place, radius),
            },
            shadow: Shadow {
                color: self.colors.shadow_color().scale_alpha(island.open),
                offset: Vector::new(0.0, 12.0),
                blur_radius: 32.0,
            },
            ..Quad::default()
        };
        renderer.fill_quad(quad, paint.surface.scale_alpha(cover));
        self.draw_joint(renderer, area, paint.surface.scale_alpha(cover));
    }

    /// Notches have no line where they join the edge of the screen.
    fn draw_joint(&self, renderer: &mut Renderer, area: Rectangle, surface: Color) {
        if self.setting.square <= 0.0 {
            return;
        }
        let y = match self.setting.edge {
            Edge::Top => area.y,
            Edge::Bottom => area.y + area.height - 1.0,
        };
        let edge = Rectangle {
            y,
            height: 1.0,
            x: area.x + 1.0,
            width: area.width - 2.0,
        };
        fill(renderer, edge, surface.scale_alpha(self.setting.square));
    }

    /// The corners of a menu that is in a part of its own
    fn menu_corners(&self, island: &Island<'_, M>, outline: Outline) -> Radius {
        let most = outline.menu.height / 2.0;
        let corners = if self.form() == Form::Pieces {
            let round = PIECE.min(most);
            Corners {
                near_outer: round,
                near_inner: round,
                far_outer: round,
                far_inner: round,
            }
        } else {
            let (_, beside) = shoulder(island.place, outline.menu.width - outline.row.width);
            Corners {
                // In the middle there is a corner beside the row here too
                near_outer: if island.place == Place::Middle {
                    beside.min(SHARP).min(most)
                } else {
                    0.0
                },
                near_inner: beside.min(most),
                far_outer: LEAF.min(most),
                far_inner: SHARP.min(most),
            }
        };
        let mut corners = corners;
        // Notches and the line are square at the sides of the screen
        if matches!(island.place, Place::FarLeft | Place::FarRight) {
            let away = 1.0 - self.setting.square;
            corners.near_outer *= away;
            corners.far_outer *= away;
        }
        corners.placed(self.setting.edge, is_leaf_from_right(island.place))
    }

    /// Draws the back of an open island whose row and menu are two parts.
    fn draw_parts(&self, renderer: &mut Renderer, island: &Island<'_, M>, outline: Outline) {
        let paint = island.paint;
        let from_right = is_from_right(island.place);
        let is_tab = self.form() == Form::Tab;
        let is_top = self.setting.edge == Edge::Top;
        let Outline { row, menu } = outline;
        let closed = HEIGHT / 2.0;
        let room = menu.width - row.width;

        // A row on the line has no background of its own
        let own = if is_tab || island.place == Place::Middle {
            1.0
        } else {
            1.0 - self.setting.strip
        };
        let cover = mix(paint.cover, 1.0, island.open);
        let surface = paint.surface.scale_alpha(cover);
        let shadow = Shadow {
            color: self.colors.shadow_color().scale_alpha(island.open),
            offset: Vector::new(0.0, 12.0),
            blur_radius: 32.0,
        };
        let part = |bounds, radius, own: f32, shadow| Quad {
            bounds,
            border: iced::Border {
                color: paint.line.scale_alpha(own),
                width: 1.0,
                radius,
            },
            shadow,
            ..Quad::default()
        };

        // While it opens, the round end of the row is still behind the menu
        let behind = if is_tab { menu.height.min(closed) } else { 0.0 };
        let whole_row = Rectangle {
            y: if is_top { row.y } else { row.y - behind },
            height: row.height + behind,
            ..row
        };
        let away = 1.0 - self.setting.square;
        let row_corners = if is_tab {
            // Without room beside the row, its corner is the round one of the leaf
            let beside = (room / (LEAF + INSIDE)).clamp(0.0, 1.0);
            let outer = if island.place == Place::Middle {
                closed
            } else {
                mix(closed, SHARP, island.open)
            };
            Corners {
                near_outer: outer * away,
                near_inner: mix(LEAF, closed, beside) * away,
                far_outer: closed,
                far_inner: closed,
            }
            .placed(self.setting.edge, from_right)
        } else {
            self.corners(island.place, closed)
        };
        let menu_corners = self.menu_corners(island, outline);
        if menu.height > 0.0 {
            renderer.fill_quad(part(menu, menu_corners, 1.0, shadow), surface);
        }
        let row_shadow = Shadow {
            color: shadow.color.scale_alpha(own),
            ..shadow
        };
        let row_quad = part(whole_row, row_corners, own, row_shadow);
        renderer.fill_quad(row_quad, surface.scale_alpha(own));
        self.draw_joint(renderer, row, surface.scale_alpha(own));
        if !is_tab || menu.height <= 0.0 {
            return;
        }

        // Once more, over the shadow and the end of the row
        renderer.fill_quad(part(menu, menu_corners, 1.0, Shadow::default()), surface);
        let seam = if is_top { menu.y } else { row.y };
        let joint = Rectangle {
            x: row.x + 1.0,
            y: seam - 1.0,
            width: row.width - 2.0,
            height: 2.0,
        };
        fill(renderer, joint, paint.surface);
    }

    /// Draws the corners inside, where the row stands on its menu. Each is what a ring leaves out,
    /// seen through a square.
    fn draw_inside(&self, renderer: &mut Renderer, island: &Island<'_, M>, outline: Outline) {
        let Outline { row, menu } = outline;
        let (inside, _) = shoulder(island.place, menu.width - row.width);
        if self.form() != Form::Tab || inside < 1.0 || menu.height <= 0.0 {
            return;
        }
        // Whether the menu goes on to the left of the row, or to the right
        let sides: &[bool] = match island.place {
            Place::Middle => &[true, false],
            place if is_from_right(place) => &[true],
            _ => &[false],
        };
        for goes_left in sides {
            self.draw_inside_at(renderer, island.paint, outline, inside, *goes_left);
        }
    }

    fn draw_inside_at(
        &self,
        renderer: &mut Renderer,
        paint: Paint,
        Outline { row, menu }: Outline,
        inside: f32,
        from_right: bool,
    ) {
        let is_top = self.setting.edge == Edge::Top;
        let seam = if is_top { menu.y } else { row.y };
        let side = if from_right { row.x } else { row.x + row.width };
        let center = Point::new(
            if from_right {
                side - inside
            } else {
                side + inside
            },
            if is_top { seam - inside } else { seam + inside },
        );
        // With the lines of the row and the menu, which end where this starts
        let window = Rectangle {
            x: if from_right { center.x } else { side - 1.0 },
            y: if is_top { center.y } else { seam - 1.0 },
            width: inside + 1.0,
            height: inside + 1.0,
        };
        let ring = |width: f32, color| {
            let radius = inside + width;
            Quad {
                bounds: Rectangle {
                    x: center.x - radius,
                    y: center.y - radius,
                    width: 2.0 * radius,
                    height: 2.0 * radius,
                },
                border: iced::Border {
                    color,
                    width,
                    radius: radius.into(),
                },
                ..Quad::default()
            }
        };
        renderer.with_layer(window, |renderer| {
            let filling = ring(inside * 0.5 + 2.0, paint.surface);
            renderer.fill_quad(filling, Color::TRANSPARENT);
            renderer.fill_quad(ring(1.0, paint.line), Color::TRANSPARENT);
        });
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
        let mut row_area: Option<Rectangle> = None;
        for (index, ((item, tree), layout)) in items.zip(trees).zip(layout.children()).enumerate() {
            let bounds = layout.bounds();
            let content = item.content.as_widget();
            content.draw(tree, renderer, theme, style, layout, cursor, &area);
            if index >= count {
                row_area = Some(row_area.map_or(bounds, |all| all.union(&bounds)));
            } else if item.is_apart && index > 0 {
                let line = Rectangle {
                    x: bounds.x - LINE_ROOM / 2.0 - LINE.width / 2.0,
                    y: row_y + (HEIGHT - LINE.height) / 2.0,
                    width: LINE.width,
                    height: LINE.height,
                };
                fill(renderer, line, island.paint.line);
            }
            if dragged.is_some_and(|drag| drag.applet == item.applet) {
                let veil = island.paint.surface.scale_alpha(0.7);
                renderer.with_layer(area, |renderer| fill(renderer, bounds, veil));
            }
        }
        let surface = island.paint.surface;
        let veil = surface.scale_alpha(1.0 - island.open);
        if let Some(extras) = row_area.filter(|_| island.open < 1.0) {
            renderer.with_layer(extras, |renderer| fill(renderer, extras, veil));
        }
        self.draw_menu(
            trees,
            renderer,
            (theme, style),
            (island, layout, outline),
            cursor,
            state,
        );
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
        let surface = island.paint.surface;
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
        let shown = state.menus.iter().zip(&self.islands);
        let mut shown = shown.filter(|(_, other)| other.place == island.place);
        let shown = shown
            .next()
            .map_or(1.0, |(menu, _)| menu.progress.at(state.now));
        renderer.with_layer(below, |renderer| {
            let menu = menu.as_widget();
            let tree = &trees[rest];
            menu.draw(tree, renderer, theme, style, menu_layout, cursor, &below);
        });
        let shown = shown * island.open;
        if shown < 1.0 {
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
            let veil = Quad {
                bounds: inner,
                border: iced::border::rounded(radius),
                ..Quad::default()
            };
            renderer.with_layer(inner, |renderer| {
                renderer.fill_quad(veil, surface.scale_alpha(1.0 - shown));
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
                renderer.fill_quad(quad, island.paint.surface);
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

/// An area with round ends, in rows
fn round_region(area: Rectangle, radius: f32) -> Vec<BlurRegion> {
    let radius = radius.round() as i32;
    let [x, y, width, height] = [area.x, area.y, area.width, area.height].map(|it| it as i32);
    let mut region = vec![BlurRegion {
        x,
        y: y + radius,
        width,
        height: (height - 2 * radius).max(0),
    }];
    for row in 0..radius {
        let up = radius as f32 - row as f32 - 0.5;
        let radius = radius as f32;
        let inset = (radius - (radius * radius - up * up).sqrt()).round() as i32;
        for y in [y + row, y + height - 1 - row] {
            region.push(BlurRegion {
                x: x + inset,
                y,
                width: width - 2 * inset,
                height: 1,
            });
        }
    }
    region
}

impl<'a, M: Clone + 'a> From<Islands<'a, M>> for Element<'a, M> {
    fn from(islands: Islands<'a, M>) -> Self {
        Element::new(islands)
    }
}

/// How long an island takes to open
pub const OPENING: Duration = Duration::from_millis(300);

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
    fn a_row_stands_on_its_menu() {
        // Wide enough for both corners, too narrow for them, and no room at all
        assert_eq!(shoulder(Place::FarRight, 200.0), (INSIDE, LEAF));
        let (inside, beside) = shoulder(Place::FarRight, 20.0);
        assert_eq!((inside, beside), (8.0, 12.0));
        assert_eq!(shoulder(Place::FarRight, 0.0), (0.0, 0.0));
        // Half of the room is at each side of the clock
        assert_eq!(shoulder(Place::Middle, 40.0), (8.0, 12.0));
    }

    #[test]
    fn beside_the_row_is_outside() {
        let area = |x, y, width, height| Rectangle::new(Point::new(x, y), Size::new(width, height));
        let tab = Outline {
            row: area(300.0, 0.0, 100.0, HEIGHT),
            menu: area(0.0, HEIGHT, 400.0, 200.0),
        };
        assert!(tab.holds(Point::new(350.0, 10.0)));
        assert!(tab.holds(Point::new(50.0, 100.0)));
        assert!(!tab.holds(Point::new(50.0, 10.0)));
        // A menu above its row, with room between them
        let pieces = Outline {
            row: area(0.0, 206.0, 100.0, HEIGHT),
            menu: area(0.0, 0.0, 400.0, 200.0),
        };
        assert!(pieces.holds(Point::new(50.0, 203.0)));
        assert!(!pieces.holds(Point::new(200.0, 203.0)));
    }

    #[test]
    fn corners_follow_the_side() {
        let leaf = || Corners {
            near_outer: 1.0,
            near_inner: 2.0,
            far_outer: 3.0,
            far_inner: 4.0,
        };
        let of = |edge, from_right| <[f32; 4]>::from(leaf().placed(edge, from_right));
        assert_eq!(of(Edge::Top, true), [2.0, 1.0, 3.0, 4.0]);
        assert_eq!(of(Edge::Top, false), [1.0, 2.0, 4.0, 3.0]);
        assert_eq!(of(Edge::Bottom, true), [4.0, 3.0, 1.0, 2.0]);
    }

    #[test]
    fn a_blurred_area_has_round_ends() {
        let area = Rectangle::new(Point::new(8.0, 8.0), Size::new(100.0, 34.0));
        let region = round_region(area, 17.0);
        let first = region.iter().find(|part| part.y == 8).unwrap();
        assert!(first.x > 14 && first.width < 90);
        assert!(region.iter().all(|part| part.y >= 8 && part.y < 42));
    }
}
