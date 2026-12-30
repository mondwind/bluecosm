// SPDX-License-Identifier: GPL-3.0-only

//! The title bars that Bluecosm draws for apps that leave them to the system. How they look is in the
//! files of `io.github.mondwind.Bluecosm.TitleBars`, which Bluecosm's settings write. The build adds
//! this file to COSMIC's compositor, and `title_bars.patch` connects it.

use std::sync::{
    LazyLock, RwLock,
    atomic::{AtomicI32, Ordering},
};

use calloop::LoopHandle;
use cosmic::{
    Apply as _, Element, Renderer, Theme,
    cosmic_theme::{self, DARK_THEME_ID, LIGHT_THEME_ID, Roundness, palette::Srgba},
    iced::{
        Alignment, Background, Border, Color, Event, Length, Point, Rectangle, Size,
        core::{
            Clipboard, Layout, Shell, Widget, layout, mouse,
            renderer::{self, Quad, Renderer as _},
            svg::{Handle, Renderer as _, Svg},
            text, touch,
            widget::{Tree, tree},
        },
        widget::container,
    },
    widget,
};
use cosmic_config::{Config, ConfigGet as _, CosmicConfigEntry as _};
use serde::{Deserialize, de::DeserializeOwned};
use tracing::warn;

use crate::{
    hooks::{Decorations, Hooks},
    shell::element::window::{CosmicWindowInternal, Message},
    state::State,
};

const SETTINGS: &str = "io.github.mondwind.Bluecosm.TitleBars";
const USUAL_HEIGHT: i32 = 36;

/// How title bars look. The names are those in the files.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TitleBars {
    style: Style,
    side: Side,
    title: Title,
    icon: bool,
    tint: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
enum Style {
    #[default]
    Plain,
    Round,
    /// Lines that turn into symbols when the pointer is near
    Lines,
    Leaf,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
enum Side {
    Left,
    #[default]
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
enum Title {
    /// Next to the edge, or to the buttons if they are there
    Side,
    #[default]
    Center,
    Hidden,
}

static LOOK: RwLock<TitleBars> = RwLock::new(TitleBars {
    style: Style::Plain,
    side: Side::Right,
    title: Title::Center,
    icon: false,
    tint: false,
});
static HEIGHT: AtomicI32 = AtomicI32::new(USUAL_HEIGHT);

/// How high a title bar is, in logical pixels
pub fn height() -> i32 {
    HEIGHT.load(Ordering::Relaxed)
}

pub fn hooks() -> Hooks {
    Hooks {
        window_decorations: Some(std::sync::Arc::new(Bluecosm)),
        ..Hooks::default()
    }
}

/// Reads the settings, and follows them from then on.
pub fn follow(handle: &LoopHandle<'_, State>) {
    let config = match Config::new(SETTINGS, 1) {
        Ok(config) => config,
        Err(why) => return warn!(?why, "Title bars keep their usual look"),
    };
    // No window is there yet
    take(&config);
    let source = match cosmic_config::calloop::ConfigWatchSource::new(&config) {
        Ok(source) => source,
        Err(why) => return warn!(?why, "Title bars don't follow their settings"),
    };
    let added = handle.insert_source(source, |(config, _), (), state| {
        let before = height();
        if !take(&config) {
            return;
        }
        let mut shell = state.common.shell.write();
        for mapped in shell.mapped() {
            mapped.change_title_bar();
        }
        if height() != before {
            // Makes the windows fit below their title bars again
            shell.workspaces.recalculate();
        }
    });
    if let Err(why) = added {
        warn!(?why, "Title bars don't follow their settings");
    }
}

/// Takes over what is in the files, and says whether that is something new.
fn take(config: &Config) -> bool {
    fn read<T: DeserializeOwned + Default>(config: &Config, name: &str) -> T {
        config.get(name).unwrap_or_default()
    }
    let look = TitleBars {
        style: read(config, "style"),
        side: read(config, "side"),
        title: read(config, "title"),
        icon: read(config, "icon"),
        tint: read(config, "tint"),
    };
    let height = config.get("height").unwrap_or(USUAL_HEIGHT).clamp(28, 48);
    let is_higher = HEIGHT.swap(height, Ordering::Relaxed) != height;
    let mut used = LOOK.write().unwrap();
    let is_new = *used != look;
    *used = look;
    is_new || is_higher
}

#[derive(Debug)]
struct Bluecosm;

impl Decorations<CosmicWindowInternal, Message> for Bluecosm {
    fn view(&self, window: &CosmicWindowInternal) -> Element<'_, Message> {
        let look = *LOOK.read().unwrap();
        let is_active = window.window.is_activated(false);
        let is_maximized = window.window.is_maximized(false);
        let colors = Colors::of(&window.theme);

        let mut buttons = vec![(Button::Close, Message::Close)];
        if cosmic::config::show_maximize() {
            let button = if is_maximized {
                Button::Restore
            } else {
                Button::Maximize
            };
            buttons.insert(0, (button, Message::Maximize));
        }
        if cosmic::config::show_minimize() {
            buttons.insert(0, (Button::Minimize, Message::Minimize));
        }
        if look.side == Side::Left {
            // Close stays at the edge, and the others keep their order
            buttons.rotate_right(1);
        }
        let buttons = Buttons {
            buttons,
            style: look.style,
            is_active,
            is_tinted: look.tint && is_active,
            colors,
        };
        let room = buttons.width();
        let buttons = Element::new(buttons);

        let title = (look.title != Title::Hidden).then(|| {
            let icon = look.icon.then(|| {
                let app = window.window.app_id();
                widget::icon::from_name(app).size(16).icon()
            });
            let words = widget::text::body(window.last_title.clone())
                .font(if is_active {
                    cosmic::font::semibold()
                } else {
                    cosmic::font::default()
                })
                .wrapping(text::Wrapping::None)
                .ellipsize(text::Ellipsize::End(text::EllipsizeHeightLimit::Lines(1)));
            widget::row::with_capacity(2)
                .push_maybe(icon)
                .push(words)
                .spacing(8)
                .align_y(Alignment::Center)
        });

        let title = container(title).padding([0, 8]);
        let title: Element<_> = match (look.title, look.side) {
            (Title::Center, Side::Left) => Middle(title.into(), -room).into(),
            (Title::Center, Side::Right) => Middle(title.into(), room).into(),
            _ => title.width(Length::Fill).into(),
        };
        let row = widget::row::with_capacity(2).align_y(Alignment::Center);
        let row = match look.side {
            Side::Left => row.push(buttons).push(title),
            Side::Right => row.push(title).push(buttons),
        };

        let is_sharp =
            is_maximized || (window.is_tiled() && !window.appearance_conf.clip_tiled_windows);
        let [left, right, ..] = if is_sharp {
            [0.0; 4]
        } else {
            // As the compositor rounds the window itself
            let radii = window.theme.cosmic().radius_s();
            radii.map(|radius| if radius < 4.0 { radius } else { radius + 4.0 })
        };
        let back = if look.tint && is_active {
            colors.tint
        } else {
            colors.surface
        };
        let ink = if is_active { colors.text } else { colors.quiet };
        container(row)
            .style(move |_| container::Style {
                text_color: Some(ink),
                icon_color: Some(ink),
                background: Some(Background::Color(back)),
                border: Border {
                    radius: [left, right, 0.0, 0.0].into(),
                    ..Border::default()
                },
                snap: true,
                ..container::Style::default()
            })
            .center_y(Length::Fixed(height() as f32))
            .width(Length::Fill)
            .padding([0, 6])
            .apply(widget::mouse_area)
            .on_drag(Message::DragStart)
            .on_double_press(Message::Maximize)
            .on_right_press(Message::Menu)
            .into()
    }
}

/// The colours of Bluecosm's screens under a theme, by the same rules as in shell/src/look.rs
#[derive(Debug, Clone, Copy, PartialEq)]
struct Colors {
    surface: Color,
    text: Color,
    quiet: Color,
    dots: Color,
    off: Color,
    accent: Color,
    tint: Color,
    /// A tint that can be seen on a tinted title bar
    leaf: Color,
    danger: Color,
    danger_tint: Color,
    /// How round a button is at most
    round: f32,
}

/// COSMIC's themes as they come, the dark one first
static STOCK: LazyLock<[cosmic_theme::Theme; 2]> = LazyLock::new(|| {
    [DARK_THEME_ID, LIGHT_THEME_ID].map(|id| {
        let is_dark = id == DARK_THEME_ID;
        let theme = Config::system(id, cosmic_theme::Theme::VERSION).ok();
        let theme = theme.map(|config| {
            cosmic_theme::Theme::get_entry(&config).unwrap_or_else(|(_, theme)| theme)
        });
        match theme {
            Some(theme) if theme.is_dark == is_dark => theme,
            _ if is_dark => cosmic_theme::Theme::dark_default(),
            _ => cosmic_theme::Theme::light_default(),
        }
    })
});

impl Colors {
    fn of(theme: &Theme) -> Self {
        let theme = theme.cosmic();
        let dark = theme.is_dark;
        let stock = &STOCK[usize::from(!dark)];
        let same = |one: Srgba, other: Srgba| {
            Color::from(one).into_rgba8() == Color::from(other).into_rgba8()
        };
        let hex = Color::from_rgb8;

        let [mut surface, mut text, mut accent, danger] = if dark {
            [
                hex(0x27, 0x26, 0x24),
                hex(0xf3, 0xf1, 0xea),
                hex(0x5b, 0x92, 0xf0),
                hex(0xf0, 0x80, 0x78),
            ]
        } else {
            [
                hex(0xfb, 0xfa, 0xf7),
                hex(0x22, 0x21, 0x1f),
                hex(0x2a, 0x66, 0xcf),
                hex(0xad, 0x2f, 0x27),
            ]
        };
        if !same(theme.bg_color(), stock.bg_color()) {
            surface = theme.bg_color().into();
            text = theme.on_bg_color().into();
        } else if theme.text_tint.is_some() {
            text = theme.on_bg_color().into();
        }
        if !same(theme.accent.base, stock.accent.base) {
            accent = theme.accent_text_color().into();
        }
        let ink = |share| between(surface, text, share);
        let [quiet, off, dots] = if dark {
            [0.62, 0.095, 0.49]
        } else {
            [0.66, 0.07, 0.5]
        }
        .map(ink);
        Self {
            // Frosted glass is left out, since nothing blurs what is behind a title bar
            surface: Color { a: 1.0, ..surface },
            text,
            quiet,
            dots,
            off,
            accent,
            tint: between(surface, accent, if dark { 0.17 } else { 0.12 }),
            leaf: between(surface, accent, if dark { 0.34 } else { 0.26 }),
            danger,
            danger_tint: between(surface, danger, if dark { 0.16 } else { 0.1 }),
            round: match Roundness::from(theme.corner_radii) {
                Roundness::Round => 16.0,
                Roundness::SlightlyRound => 8.0,
                Roundness::Square => 2.0,
            },
        }
    }
}

fn between(from: Color, to: Color, share: f32) -> Color {
    let mix = |from: f32, to: f32| from + (to - from) * share;
    Color::from_rgb(mix(from.r, to.r), mix(from.g, to.g), mix(from.b, to.b))
}

/// A title in the middle of its window. The buttons take the number of pixels to its right, or to its
/// left if that is negative. A long title moves away from them before it is cut.
struct Middle<'a>(Element<'a, Message>, f32);

impl<'a> From<Middle<'a>> for Element<'a, Message> {
    fn from(middle: Middle<'a>) -> Self {
        Element::new(middle)
    }
}

impl Middle<'_> {
    /// Where the title starts in the space next to the buttons
    fn start(&self, space: f32, title: f32) -> f32 {
        let most = (space - title).max(0.0);
        ((space + self.1 - title) / 2.0).clamp(0.0, most).round()
    }
}

impl Widget<Message, Theme, Renderer> for Middle<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.0)]
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.0));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let title = &mut tree.children[0];
        let title = self
            .0
            .as_widget_mut()
            .layout(title, renderer, &limits.loose());
        let size = title.size();
        let space = limits.max().width;
        let start = self.start(space, size.width);
        let title = title.move_to(Point::new(start, 0.0));
        layout::Node::with_children(Size::new(space, size.height), vec![title])
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let (title, layout) = (&tree.children[0], layout.child(0));
        let widget = self.0.as_widget();
        widget.draw(title, renderer, theme, style, layout, cursor, viewport);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Button {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Button {
    /// Its symbol. The strokes are those of the icons in shell/icons.
    fn symbol(self) -> Handle {
        static SYMBOLS: LazyLock<[Handle; 4]> = LazyLock::new(|| {
            [
                r#"<path d="M5 12h14"/>"#,
                r#"<rect x="5" y="5" width="14" height="14" rx="3"/>"#,
                r#"<rect x="4" y="8" width="12" height="12" rx="3"/><path d="M9 4h8a3 3 0 0 1 3 3v8"/>"#,
                r#"<path d="M18 6 6 18M6 6l12 12"/>"#,
            ]
            .map(|strokes| {
                let svg = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{strokes}</svg>"#
                );
                Handle::from_memory(svg.into_bytes())
            })
        });
        SYMBOLS[self as usize].clone()
    }
}

/// The buttons of a window. They are one widget, since "Lines" changes all of them at once.
struct Buttons {
    buttons: Vec<(Button, Message)>,
    style: Style,
    is_active: bool,
    /// Whether the title bar behind them is tinted
    is_tinted: bool,
    colors: Colors,
}

impl Buttons {
    /// How large a button is, and how far it is from the next
    fn sizes(&self) -> (Size, f32) {
        let high = (height() as f32 - 6.0).min(28.0);
        match self.style {
            Style::Plain => (Size::new(28.0, high), 2.0),
            Style::Round => (Size::new(high, high), 6.0),
            Style::Lines => (Size::new(26.0, high), 0.0),
            Style::Leaf => (Size::new(28.0, high), 3.0),
        }
    }

    fn width(&self) -> f32 {
        let (size, gap) = self.sizes();
        self.buttons.len() as f32 * (size.width + gap) - gap
    }

    fn places(&self, bounds: Rectangle) -> impl Iterator<Item = Rectangle> {
        let (size, gap) = self.sizes();
        (0..self.buttons.len()).map(move |index| {
            let x = bounds.x + index as f32 * (size.width + gap);
            Rectangle::new(Point::new(x, bounds.y), size)
        })
    }

    fn at(&self, bounds: Rectangle, point: Option<Point>) -> Option<usize> {
        let point = point?;
        self.places(bounds).position(|place| place.contains(point))
    }
}

/// The button that is held down
#[derive(Default)]
struct Held(Option<usize>);

impl Widget<Message, Theme, Renderer> for Buttons {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Held>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Held::default())
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(self.width(), self.sizes().0.height))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let held = &mut tree.state.downcast_mut::<Held>().0;
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                *held = self.at(bounds, cursor.position());
                if held.is_some() {
                    // The title bar would start to drag the window
                    shell.capture_event();
                }
            }
            Event::Touch(touch::Event::FingerPressed { position, .. }) => {
                *held = self.at(bounds, Some(*position));
                if held.is_some() {
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                self.release(held.take(), self.at(bounds, cursor.position()), shell);
            }
            Event::Touch(touch::Event::FingerLifted { position, .. }) => {
                self.release(held.take(), self.at(bounds, Some(*position)), shell);
            }
            Event::Touch(touch::Event::FingerLost { .. }) => *held = None,
            _ => {}
        }
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let colors = self.colors;
        let bounds = layout.bounds();
        let pointed = self.at(bounds, cursor.position());
        let is_near = cursor.is_over(bounds);
        for (index, place) in self.places(bounds).enumerate() {
            let button = self.buttons[index].0;
            let is_close = button == Button::Close;
            let is_pointed = pointed == Some(index);

            if self.style == Style::Lines && !is_near {
                let width = match button {
                    Button::Maximize | Button::Restore => 16.0,
                    _ => 12.0,
                };
                let line = centered(place, Size::new(width, 3.0));
                let color = if is_close && self.is_active {
                    colors.accent
                } else {
                    colors.dots
                };
                fill(renderer, line, [1.5; 4], color);
                continue;
            }

            let back = match self.style {
                _ if is_pointed && is_close => Some(colors.danger_tint),
                Style::Leaf if self.is_tinted => Some(colors.leaf),
                Style::Leaf if self.is_active || is_pointed => Some(colors.tint),
                Style::Leaf => Some(colors.off),
                Style::Round if is_pointed => Some(colors.dots),
                Style::Round => Some(colors.off),
                Style::Plain | Style::Lines => is_pointed.then_some(colors.off),
            };
            let ink = match self.style {
                _ if is_pointed && is_close => colors.danger,
                Style::Round if is_pointed => colors.surface,
                Style::Leaf if self.is_active || is_pointed => colors.accent,
                _ if self.is_active || is_pointed => colors.text,
                _ => colors.quiet,
            };
            if let Some(back) = back {
                let large = (place.height / 2.0).min(colors.round);
                let radius = match (self.style, is_pointed) {
                    (Style::Leaf, _) => {
                        let (large, small) = (large.min(12.0), large.min(3.0));
                        if is_pointed {
                            [small, large, small, large]
                        } else {
                            [large, small, large, small]
                        }
                    }
                    _ => [large; 4],
                };
                fill(renderer, place, radius, back);
            }
            let svg = Svg::new(button.symbol()).color(ink);
            let area = centered(place, Size::new(16.0, 16.0));
            renderer.draw_svg(svg, area, *viewport);
        }
    }
}

impl Buttons {
    fn release(&self, held: Option<usize>, at: Option<usize>, shell: &mut Shell<'_, Message>) {
        let Some(button) = held else {
            return;
        };
        shell.capture_event();
        if at == Some(button)
            && let Some((_, message)) = self.buttons.get(button)
        {
            shell.publish(message.clone());
        }
    }
}

fn centered(place: Rectangle, size: Size) -> Rectangle {
    let center = place.center();
    let corner = Point::new(center.x - size.width / 2.0, center.y - size.height / 2.0);
    Rectangle::new(corner, size)
}

fn fill(renderer: &mut Renderer, bounds: Rectangle, radius: [f32; 4], color: Color) {
    let quad = Quad {
        bounds,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..Quad::default()
    };
    renderer.fill_quad(quad, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_settings_write() {
        assert_eq!(ron::from_str::<Style>("Leaf"), Ok(Style::Leaf));
        assert_eq!(ron::from_str::<Side>("Left"), Ok(Side::Left));
        assert_eq!(ron::from_str::<Title>("Hidden"), Ok(Title::Hidden));
    }

    #[test]
    fn keeps_titles_in_the_middle() {
        let start = |buttons, title| Middle(widget::text("").into(), buttons).start(300.0, title);
        assert_eq!(start(100.0, 100.0), 150.0);
        assert_eq!(start(-100.0, 100.0), 50.0);
        // Longer ones stay clear of the buttons
        assert_eq!(start(100.0, 250.0), 50.0);
        assert_eq!(start(-100.0, 250.0), 0.0);
        assert_eq!(start(100.0, 300.0), 0.0);
    }

    #[test]
    fn finds_the_button_under_the_pointer() {
        let buttons = Buttons {
            buttons: vec![
                (Button::Minimize, Message::Minimize),
                (Button::Close, Message::Close),
            ],
            style: Style::Plain,
            is_active: true,
            is_tinted: false,
            colors: Colors::of(&Theme::dark()),
        };
        let bounds = Rectangle::new(Point::new(10.0, 4.0), Size::new(58.0, 28.0));
        let at = |x, y| buttons.at(bounds, Some(Point::new(x, y)));
        assert_eq!(at(12.0, 10.0), Some(0));
        assert_eq!(at(39.0, 10.0), None);
        assert_eq!(at(67.0, 10.0), Some(1));
        assert_eq!(at(67.0, 40.0), None);
        assert_eq!(buttons.at(bounds, None), None);
    }
}
