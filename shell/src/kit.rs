//! The design kit: every colour, size and control that Bluecosm's own screens use.
//!
//! One surface, thin separators instead of boxes, and colour only for what is on. The sizes
//! come from version 4 of the design.

use std::{collections::BTreeSet, sync::Mutex, time::Instant};

use iced::{
    Background, Color, Element, Font, Length, Theme, border, color,
    widget::{button, column, container, mouse_area, scrollable, svg, text},
};

use crate::{
    dots::Mark,
    symbol::{self, Symbol},
};

/// Fedora's interface font, a version of Inter
pub const FONT: Font = Font::with_name("Adwaita Sans");

pub(crate) const CHECK: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub(crate) surface: Color,
    pub(crate) text: Color,
    pub(crate) quiet: Color,
    pub(crate) line: Color,
    pub(crate) hover: Color,
    /// Behind the icon of a setting that is on
    pub(crate) tint: Color,
    /// Behind the minus that takes a setting away
    pub(crate) off: Color,
    pub(crate) dots: Color,
    pub(crate) accent: Color,
    /// Behind the knob of a switch that is on
    pub(crate) track: Color,
    /// For what takes something away, and behind it
    pub(crate) danger: Color,
    pub(crate) danger_tint: Color,
    shadow: Color,
    /// Behind the sidebar, if it has a colour of its own
    pub(crate) sidebar: Option<Color>,
    /// How much of what is behind a window shows. 1 is nothing.
    pub(crate) glass: f32,
    pub(crate) font: Font,
    /// The corners of windows, of rows and fields, and of buttons that are round
    pub(crate) window_radius: f32,
    pub(crate) radius: f32,
    pub(crate) round: f32,
    /// The height of rows, in the sidebar and on pages
    pub(crate) side_row: f32,
    pub(crate) row: f32,
    /// Whether there is so little room that lines go under their names
    pub(crate) is_narrow: bool,
}

const LIGHT: Colors = Colors {
    surface: color!(0xfbfaf7),
    text: color!(0x22211f),
    quiet: color!(0x6c6961),
    line: color!(0xe5e3de),
    hover: color!(0xf1f0ec),
    tint: color!(0xe2e8f2),
    off: color!(0xeceae5),
    dots: color!(0x8f8c84),
    accent: color!(0x2a66cf),
    track: color!(0xb4c8e9),
    danger: color!(0xad2f27),
    danger_tint: color!(0xf3e6e2),
    shadow: color!(0x000000, 0.16),
    sidebar: None,
    glass: 1.0,
    font: FONT,
    window_radius: 14.0,
    radius: 8.0,
    round: 16.0,
    side_row: 31.0,
    row: 44.0,
    is_narrow: false,
};

const DARK: Colors = Colors {
    surface: color!(0x272624),
    text: color!(0xf3f1ea),
    quiet: color!(0xa5a197),
    line: color!(0x3a3936),
    hover: color!(0x32312e),
    tint: color!(0x303949),
    off: color!(0x3a3936),
    dots: color!(0x8b887f),
    accent: color!(0x5b92f0),
    track: color!(0x394b69),
    danger: color!(0xf08078),
    danger_tint: color!(0x473431),
    shadow: color!(0x000000, 0.4),
    ..LIGHT
};

/// A font by its name. Each name stays in memory, since fonts are named for good.
pub(crate) fn font(name: &str) -> Font {
    static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut names = NAMES.lock().expect("nothing fails while it holds this");
    let name = names.get(name).copied().unwrap_or_else(|| {
        let name: &'static str = name.to_owned().leak();
        names.insert(name);
        name
    });
    Font::with_name(name)
}

/// The colour that covers a surface this much and looks like another one there. The renderer mixes
/// light, not the numbers of colours, so this does too.
fn see_through(color: Color, surface: Color, cover: f32) -> Color {
    let (color, surface) = (color.into_linear(), surface.into_linear());
    let part = |at: usize| (surface[at] + (color[at] - surface[at]) / cover).clamp(0.0, 1.0);
    Color::from_linear_rgba(part(0), part(1), part(2), cover)
}

/// Bluecosm's own look
pub fn colors(dark: bool) -> Colors {
    if dark { DARK } else { LIGHT }
}

macro_rules! icons {
    ($($name:ident = $file:literal),* $(,)?) => {
        /// Icons from Lucide, see icons/LICENSE
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub enum Icon { $($name),* }

        impl Icon {
            pub(crate) fn bytes(self) -> &'static [u8] {
                match self {
                    $(Self::$name => include_bytes!(concat!("../icons/", $file, ".svg"))),*
                }
            }
        }
    };
}

icons! {
    Accessibility = "accessibility",
    Apps = "layout-grid",
    Back = "arrow-left",
    Battery = "battery-medium",
    Bell = "bell",
    Bluetooth = "bluetooth",
    Check = "check",
    ChevronRight = "chevron-right",
    Clock = "clock",
    Close = "x",
    Desktop = "layout-dashboard",
    Display = "monitor",
    Elsewhere = "external-link",
    Globe = "globe",
    Info = "info",
    Keyboard = "keyboard",
    Mouse = "mouse",
    Palette = "palette",
    Picture = "image",
    Pointer = "mouse-pointer-2",
    Search = "search",
    User = "user",
    Volume = "volume-2",
    Wifi = "wifi",
}

impl Colors {
    /// The same for a page that has very little room
    pub fn narrow(self, is_narrow: bool) -> Self {
        Self { is_narrow, ..self }
    }

    /// Whether what is behind a window shows through. It needs to be blurred then.
    pub fn is_glass(self) -> bool {
        self.glass < 1.0
    }

    /// The same on glass: what lies on it lets some of it through as well, so that it stays lighter
    /// or darker than whatever shows behind it.
    pub fn on_glass(self) -> Self {
        if !self.is_glass() {
            return self;
        }
        let over = |color, cover| see_through(color, self.surface, cover);
        Self {
            line: over(self.line, 0.12),
            hover: over(self.hover, 0.12),
            off: over(self.off, 0.12),
            tint: over(self.tint, 0.3),
            track: over(self.track, 0.5),
            danger_tint: over(self.danger_tint, 0.3),
            ..self
        }
    }

    /// The same without glass, where nothing can be blurred
    pub fn opaque(self) -> Self {
        Self { glass: 1.0, ..self }
    }

    pub fn window_radius(self) -> f32 {
        self.window_radius
    }

    pub fn text(self) -> Color {
        self.text
    }

    pub(crate) fn sized<'a, M: 'a>(self, icon: Icon, tint: Color, size: f32) -> Element<'a, M> {
        svg(svg::Handle::from_memory(icon.bytes()))
            .width(size)
            .height(size)
            .style(move |_: &Theme, _| svg::Style { color: Some(tint) })
            .into()
    }

    pub(crate) fn words<'a, M: 'a>(
        self,
        words: impl text::IntoFragment<'a>,
        size: f32,
        tint: Color,
    ) -> Element<'a, M> {
        text(words)
            .size(size)
            .font(self.font)
            .color(tint)
            .wrapping(text::Wrapping::None)
            .into()
    }

    /// Lets content that is taller than the screen scroll. There is no bar for it.
    pub fn scroll<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        let bar = scrollable::Scrollbar::hidden();
        scrollable(content)
            .direction(scrollable::Direction::Vertical(bar))
            .into()
    }

    pub(crate) fn press<'a, M: Clone + 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        message: M,
    ) -> button::Button<'a, M> {
        button(content)
            .on_press(message)
            .style(move |_: &Theme, status| button::Style {
                background: match status {
                    button::Status::Hovered => Some(Background::Color(self.hover)),
                    button::Status::Pressed => Some(Background::Color(self.line)),
                    _ => None,
                },
                border: border::rounded(self.radius),
                text_color: self.text,
                ..button::Style::default()
            })
    }

    /// The menu symbol
    pub fn symbol<'a, M: Clone + 'a>(
        self,
        symbol: &Symbol,
        now: Instant,
        on: SymbolEvents<M>,
    ) -> Element<'a, M> {
        let drawing = symbol.draw(now, self.text, self.dots);
        let background = if symbol.pressed {
            Some(self.off)
        } else if symbol.hovered {
            Some(self.hover)
        } else {
            None
        };
        let drawing = svg(svg::Handle::from_memory(drawing.into_bytes()))
            .width(symbol::SIZE)
            .height(symbol::SIZE);
        let button = container(drawing)
            .center(36)
            .style(move |_: &Theme| container::Style {
                background: background.map(Background::Color),
                border: border::rounded(self.radius),
                ..container::Style::default()
            });
        mouse_area(button)
            .on_enter(on.enter)
            .on_exit(on.exit)
            .on_press(on.press)
            .on_release(on.release)
            .interaction(iced::mouse::Interaction::Pointer)
            .into()
    }

    pub(crate) fn mark<'a, M: 'a>(
        self,
        on: bool,
        width: impl Into<Length>,
        height: f32,
    ) -> Element<'a, M> {
        Mark {
            width: width.into(),
            height,
            on,
            bar: self.accent,
            dots: self.dots,
        }
        .into()
    }

    /// One of a few choices on a line: its own piece of the line, with its name under it
    pub fn step<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        chosen: bool,
        message: M,
    ) -> Element<'a, M> {
        let tint = if chosen { self.text } else { self.quiet };
        let content = column![
            self.mark(chosen, Length::Fill, 5.0),
            self.words(name, 11.0, tint)
        ]
        .spacing(5);
        // Its own pieces show what is chosen, so there is no background under the pointer
        button(content)
            .on_press(message)
            .padding([4, 0])
            .width(Length::Fill)
            .style(|_: &Theme, _| button::Style::default())
            .into()
    }
}

/// What the menu symbol reports
pub struct SymbolEvents<M> {
    pub enter: M,
    pub exit: M,
    pub press: M,
    pub release: M,
}
