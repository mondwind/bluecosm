//! What the dock shows next to an app: its name, or small pictures of its windows. It glides from
//! one app to the next.

use std::{collections::HashMap, time::Instant};

use bluecosm_core::desktop::dock::Edge;
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::motion::{Motion, Pull, Spring};
use bluecosm_ui::services::desk::Window;
use bluecosm_ui::widgets::blur::BlurFrame;
use iced::{
    Border, Color, ContentFit, Element, Length, Point, Rectangle, Shadow, Size, Theme, Vector,
    border,
    widget::{Column, Row, button, column, container, image, text},
};

use crate::Message;

/// The picture of a window
pub const PICTURE: Size = Size::new(212.0, 126.0);
/// Around a picture, and around all of them
const TILE: f32 = 4.0;
const ROOM: f32 = 8.0;
const BETWEEN: f32 = 4.0;
/// Under a picture, for its name
const TITLE: f32 = 30.0;
const NAME: f32 = 32.0;
/// From the sides of the screen
const MARGIN: f32 = 8.0;

/// It moves without swinging, so that nobody has to follow it
const PULL: Pull = Pull::firm(0.3);

pub struct Peek {
    name: String,
    windows: Vec<Window>,
    is_side: bool,
    pub pictures: HashMap<String, image::Handle>,
    /// The start of it along the dock, and its size
    start: Spring,
    width: Spring,
    height: Spring,
    shown: Motion,
}

impl Peek {
    pub fn new(
        kit: Colors,
        name: String,
        mut windows: Vec<Window>,
        is_side: bool,
        long: f32,
    ) -> Self {
        // As many as there is room for
        let tile = tile(is_side);
        let fits = ((long - 2.0 * (MARGIN + ROOM) + BETWEEN) / (tile + BETWEEN)).max(1.0) as usize;
        windows.truncate(fits);
        // In the order in which they were opened, so that they stay where they are
        windows.sort_by_key(|window| window.id.protocol_id());
        let count = windows.len() as f32;
        let all = count * tile + (count - 1.0) * BETWEEN + 2.0 * ROOM;
        let across = PICTURE + Size::new(2.0 * TILE, 2.0 * TILE + TITLE);
        let size = if windows.is_empty() {
            Size::new((kit.width(&name, 13.0) * 1.04 + 28.0).ceil(), NAME)
        } else if is_side {
            Size::new(across.width + 2.0 * ROOM, all)
        } else {
            Size::new(all, across.height + 2.0 * ROOM)
        };
        Self {
            name,
            windows,
            is_side,
            pictures: HashMap::new(),
            start: Spring::new(0.0, PULL),
            width: Spring::new(size.width, PULL),
            height: Spring::new(size.height, PULL),
            shown: Motion::new(0.0, 170),
        }
    }

    pub fn windows_without_picture(&self) -> Vec<String> {
        let names = self.windows.iter().map(|window| window.identifier.clone());
        names.filter(|name| !name.is_empty()).collect()
    }

    /// Comes to its place, from that of the one before it if there is one.
    pub fn after(mut self, before: Option<Self>, middle: f32, long: f32, now: Instant) -> Self {
        let own = if self.is_side {
            self.height
        } else {
            self.width
        };
        let most = (long - own.to() - MARGIN).max(MARGIN);
        let start = (middle - own.to() / 2.0).clamp(MARGIN, most).round();
        self.start.jump(start);
        if let Some(before) = before {
            let go = |mut spring: Spring, to: Spring| {
                spring.go(to.to(), now);
                spring
            };
            self.start = go(before.start, self.start);
            self.width = go(before.width, self.width);
            self.height = go(before.height, self.height);
            self.shown = before.shown;
            // Pictures from a moment ago are better than none
            self.pictures = before.pictures;
        }
        self.shown.go(1.0, now);
        self
    }

    pub fn close(&mut self, now: Instant) {
        self.shown.go(0.0, now);
    }

    pub fn is_gone(&self, now: Instant) -> bool {
        self.shown.at(now) <= 0.0 && !self.shown.is_moving(now)
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.shown.is_moving(now)
            || [self.start, self.width, self.height]
                .iter()
                .any(|spring| spring.is_moving(now))
    }

    /// Where it is on the surface, this far from the edge of the screen
    pub fn area(&self, surface: Size, edge: Edge, far: f32, now: Instant) -> Rectangle {
        // It comes out of the dock a little
        let far = far - 8.0 * (1.0 - self.shown.at(now));
        let size = Size::new(self.width.at(now), self.height.at(now));
        let start = self.start.at(now);
        let at = match edge {
            Edge::Bottom => Point::new(start, surface.height - far - size.height),
            Edge::Top => Point::new(start, far),
            Edge::Left => Point::new(far, start),
            Edge::Right => Point::new(surface.width - far - size.width, start),
        };
        Rectangle::new(at, size)
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, Message> {
        let shown = self.shown.at(now);
        let content: Element<'_, Message> = if self.windows.is_empty() {
            let name = text(&self.name)
                .size(13)
                .font(kit.strong())
                .color(kit.text().scale_alpha(shown))
                .wrapping(text::Wrapping::None);
            container(name).center(Length::Fill).into()
        } else {
            let tiles = self
                .windows
                .iter()
                .map(|window| self.tile(kit, window, shown));
            let tiles: Element<'_, Message> = if self.is_side {
                Column::from_iter(tiles).spacing(BETWEEN).into()
            } else {
                Row::from_iter(tiles).spacing(BETWEEN).into()
            };
            container(tiles).padding(ROOM).into()
        };
        let most = if kit.window_radius() >= 14.0 {
            20.0
        } else {
            kit.window_radius()
        };
        let height = self.height.at(now);
        let radius = most.min(height / 2.0);
        let background = kit.glass_surface().scale_alpha(shown);
        let border_color = kit.border_over(kit.glass_surface()).scale_alpha(shown);
        let card = container(content)
            .width(self.width.at(now))
            .height(height)
            .clip(true)
            .style(move |_: &Theme| container::Style {
                background: Some(background.into()),
                border: Border {
                    color: border_color,
                    width: 1.0,
                    radius: radius.into(),
                },
                shadow: Shadow {
                    color: kit.shadow_color().scale_alpha(0.7 * shown),
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 20.0,
                },
                ..container::Style::default()
            });
        BlurFrame::new(card, radius, kit.is_glass() && shown > 0.05).into()
    }

    fn tile(&self, kit: Colors, window: &Window, shown: f32) -> Element<'_, Message> {
        let round = 12.0_f32.min(kit.window_radius());
        let picture: Element<'_, Message> = match self.pictures.get(&window.identifier) {
            Some(picture) => image(picture.clone())
                .width(PICTURE.width)
                .height(PICTURE.height)
                .content_fit(ContentFit::Cover)
                .border_radius(round)
                .opacity(shown)
                .into(),
            None => {
                let ink = kit.quiet_color().scale_alpha(shown);
                container(kit.sized(Icon::Window, ink, 24.0))
                    .center_x(PICTURE.width)
                    .center_y(PICTURE.height)
                    .into()
            }
        };
        let back = kit.control_color().scale_alpha(shown);
        let picture = container(picture).style(move |_: &Theme| container::Style {
            background: Some(back.into()),
            border: border::rounded(round),
            ..container::Style::default()
        });
        let title = if window.title.is_empty() {
            &self.name
        } else {
            &window.title
        };
        let ink = if window.is_active {
            kit.text()
        } else {
            kit.quiet_color()
        };
        let title = kit.fit_in(title, 12.5, PICTURE.width - 12.0, kit.font());
        let title = kit.words(title, 12.5, ink.scale_alpha(shown));
        let title = container(title).center_y(TITLE).padding([0, 6]);
        let hover = kit.hover_color();
        button(column![picture, title].width(PICTURE.width))
            .on_press(Message::Show(window.id.clone()))
            .padding(TILE)
            .style(move |_: &Theme, status| button::Style {
                background: match status {
                    button::Status::Hovered | button::Status::Pressed => {
                        Some(hover.scale_alpha(shown).into())
                    }
                    _ => None,
                },
                border: border::rounded(round + TILE),
                text_color: Color::BLACK,
                ..button::Style::default()
            })
            .into()
    }
}

fn tile(is_side: bool) -> f32 {
    2.0 * TILE
        + if is_side {
            PICTURE.height + TITLE
        } else {
            PICTURE.width
        }
}
