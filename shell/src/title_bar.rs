//! How the title bars of windows look, and the buttons in them. The window manager draws the title bars
//! by these settings, with the same buttons, see `compositor/title_bars.rs`.

use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style as Inherited},
        svg::{Handle, Renderer as _, Svg},
        widget::{Tree, tree},
    },
    border, touch,
};
use serde::{Deserialize, Serialize};

use crate::{
    config::{MAXIMIZE_BUTTON, MINIMIZE_BUTTON, Setting},
    kit::Colors,
};

const PROGRAM: &str = "io.github.mondwind.Bluecosm.TitleBars";
pub const STYLE: Setting<Style> = Setting::new(PROGRAM, "style", Style::Plain);
pub const SIDE: Setting<Side> = Setting::new(PROGRAM, "side", Side::Right);
pub const TITLE: Setting<Title> = Setting::new(PROGRAM, "title", Title::Center);
pub const ICON: Setting<bool> = Setting::new(PROGRAM, "icon", false);
pub const TINT: Setting<bool> = Setting::new(PROGRAM, "tint", false);
/// In pixels
pub const HEIGHT: Setting<u32> = Setting::new(PROGRAM, "height", 36);
pub const LOWEST: u32 = 28;
pub const HIGHEST: u32 = 48;

/// How the buttons look. The names are those in the file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Style {
    Plain,
    Round,
    /// Lines that turn into symbols when the pointer is near
    Lines,
    Leaf,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Title {
    Side,
    Center,
    Hidden,
}

/// Everything that is set about title bars
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleBar {
    pub style: Style,
    pub side: Side,
    pub title: Title,
    pub icon: bool,
    pub tint: bool,
    pub height: u32,
    pub minimize: bool,
    pub maximize: bool,
}

impl TitleBar {
    pub fn read() -> Self {
        Self {
            style: STYLE.read(),
            side: SIDE.read(),
            title: TITLE.read(),
            icon: ICON.read(),
            tint: TINT.read(),
            height: HEIGHT.read().clamp(LOWEST, HIGHEST),
            minimize: MINIMIZE_BUTTON.read(),
            maximize: MAXIMIZE_BUTTON.read(),
        }
    }

    /// The buttons from left to right. Close is always at the edge.
    pub fn buttons(self) -> Vec<Button> {
        let mut buttons = vec![Button::Close];
        if self.maximize {
            buttons.insert(0, Button::Maximize);
        }
        if self.minimize {
            buttons.insert(0, Button::Minimize);
        }
        if self.side == Side::Left {
            buttons.rotate_right(1);
        }
        buttons
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Button {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Button {
    fn symbol(self) -> Handle {
        let bytes: &[u8] = match self {
            Self::Minimize => include_bytes!("../icons/minus.svg"),
            Self::Maximize => include_bytes!("../icons/window-maximize.svg"),
            Self::Restore => include_bytes!("../icons/window-restore.svg"),
            Self::Close => include_bytes!("../icons/x.svg"),
        };
        Handle::from_memory(bytes)
    }
}

/// The buttons of a window. They are one widget, since "Lines" changes all of them at once.
pub struct Buttons<M> {
    buttons: Vec<(Button, Option<M>)>,
    style: Style,
    height: f32,
    /// How wide those are that aren't round
    width: f32,
    kit: Colors,
}

impl<M> Buttons<M> {
    /// The buttons that this window has, and what they do
    pub fn new(bar: TitleBar, kit: Colors, does: impl Fn(Button) -> M) -> Self {
        let buttons = bar.buttons().into_iter();
        Self {
            buttons: buttons.map(|button| (button, Some(does(button)))).collect(),
            style: bar.style,
            height: (bar.height as f32 - 6.0).min(28.0),
            width: 28.0,
            kit,
        }
    }

    /// Buttons that only show what a style looks like
    pub fn sample(style: Style, kit: Colors) -> Self {
        let all = [Button::Minimize, Button::Maximize, Button::Close];
        Self {
            buttons: all.map(|button| (button, None)).into(),
            style,
            height: 24.0,
            width: 24.0,
            kit,
        }
    }

    /// Shows that maximize goes back.
    pub fn maximized(mut self, is_maximized: bool) -> Self {
        for (button, _) in &mut self.buttons {
            if *button == Button::Maximize && is_maximized {
                *button = Button::Restore;
            }
        }
        self
    }

    /// How large a button is, and how far it is from the next
    fn sizes(&self) -> (Size, f32) {
        let height = self.height;
        match self.style {
            Style::Plain => (Size::new(self.width, height), 2.0),
            Style::Round => (Size::new(height, height), 6.0),
            Style::Lines => (Size::new(self.width - 2.0, height), 0.0),
            Style::Leaf => (Size::new(self.width, height), 3.0),
        }
    }

    pub fn whole_width(&self) -> f32 {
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

    fn at(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        let mut places = self.places(bounds);
        places.position(|place| cursor.is_over(place))
    }
}

#[derive(Default)]
struct State {
    held: Option<usize>,
    pointed: Option<usize>,
    is_near: bool,
}

impl<M: Clone> Widget<M, Theme, Renderer> for Buttons<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(self.whole_width(), self.height))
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
        if self.buttons.iter().all(|(_, message)| message.is_none()) {
            return;
        }
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let pointed = self.at(bounds, cursor);
        let is_near = cursor.is_over(bounds);
        if (pointed, is_near) != (state.pointed, state.is_near) {
            (state.pointed, state.is_near) = (pointed, is_near);
            shell.request_redraw();
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                state.held = pointed;
                if pointed.is_some() {
                    // The title bar would start to drag the window
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                let Some(held) = state.held.take() else {
                    return;
                };
                shell.capture_event();
                if pointed == Some(held)
                    && let Some((_, Some(message))) = self.buttons.get(held)
                {
                    shell.publish(message.clone());
                }
            }
            Event::Touch(touch::Event::FingerLost { .. }) => state.held = None,
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &Inherited,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let kit = self.kit;
        for (index, place) in self.places(layout.bounds()).enumerate() {
            let button = self.buttons[index].0;
            let is_close = button == Button::Close;
            let is_pointed = state.pointed == Some(index);
            if self.style == Style::Lines && !state.is_near {
                let width = match button {
                    Button::Maximize | Button::Restore => 16.0,
                    _ => 12.0,
                };
                let color = if is_close { kit.accent } else { kit.dots };
                fill(renderer, centered(place, width, 3.0), [1.5; 4], color);
                continue;
            }
            let back = match self.style {
                _ if is_pointed && is_close => Some(kit.danger_tint),
                Style::Leaf => Some(kit.tint),
                Style::Round if is_pointed => Some(kit.dots),
                Style::Round => Some(kit.off),
                Style::Plain | Style::Lines => is_pointed.then_some(kit.off),
            };
            let ink = match self.style {
                _ if is_pointed && is_close => kit.danger,
                Style::Round if is_pointed => kit.surface,
                Style::Leaf => kit.accent,
                _ => kit.text,
            };
            if let Some(back) = back {
                let large = (place.height / 2.0).min(kit.round);
                let radius = if self.style == Style::Leaf {
                    let (large, small) = (large.min(12.0), large.min(3.0));
                    if is_pointed {
                        [small, large, small, large]
                    } else {
                        [large, small, large, small]
                    }
                } else {
                    [large; 4]
                };
                fill(renderer, place, radius, back);
            }
            let symbol = Svg::new(button.symbol()).color(ink);
            renderer.draw_svg(symbol, centered(place, 16.0, 16.0), *viewport);
        }
    }
}

impl<'a, M: Clone + 'a> From<Buttons<M>> for Element<'a, M> {
    fn from(buttons: Buttons<M>) -> Self {
        Self::new(buttons)
    }
}

fn centered(place: Rectangle, width: f32, height: f32) -> Rectangle {
    let center = place.center();
    let corner = Point::new(center.x - width / 2.0, center.y - height / 2.0);
    Rectangle::new(corner, Size::new(width, height))
}

fn fill(renderer: &mut Renderer, bounds: Rectangle, corners: [f32; 4], color: Color) {
    let [top_left, top_right, bottom_right, bottom_left] = corners;
    let radius = border::Radius {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    };
    let quad = Quad {
        bounds,
        border: border::rounded(radius),
        ..Quad::default()
    };
    renderer.fill_quad(quad, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_is_at_the_edge() {
        let mut bar = TitleBar {
            style: Style::Plain,
            side: Side::Right,
            title: Title::Center,
            icon: false,
            tint: false,
            height: 36,
            minimize: true,
            maximize: true,
        };
        let (minimize, maximize) = (Button::Minimize, Button::Maximize);
        assert_eq!(bar.buttons(), [minimize, maximize, Button::Close]);
        bar.side = Side::Left;
        assert_eq!(bar.buttons(), [Button::Close, minimize, maximize]);
        bar.minimize = false;
        assert_eq!(bar.buttons(), [Button::Close, maximize]);
    }

    /// The window manager reads these names, see its test
    #[test]
    fn writes_what_the_window_manager_reads() {
        let words = |value| ron::to_string(&value).unwrap();
        assert_eq!(words(Style::Leaf), "Leaf");
        assert_eq!(ron::to_string(&Side::Left).unwrap(), "Left");
        assert_eq!(ron::to_string(&Title::Hidden).unwrap(), "Hidden");
    }
}
