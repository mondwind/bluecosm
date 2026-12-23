//! The design kit: every colour, size and control that Bluecosm's own screens use.
//!
//! One surface, thin separators instead of boxes, and colour only for what is on.

use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector, border,
    color, font,
    widget::{button, column, container, mouse_area, row, scrollable, space, svg, text},
};

use crate::dots::{Dots, Meter};

/// Fedora's interface font, a version of Inter
pub const FONT: Font = Font::with_name("Adwaita Sans");
const MEDIUM: Font = Font {
    weight: font::Weight::Medium,
    ..FONT
};

const BODY: f32 = 14.0;
const SMALL: f32 = 12.0;
const ICON: f32 = 18.0;
const RADIUS: f32 = 10.0;
/// Space from the edge of the surface to the words and lines in it
const INSET: f32 = 12.0;
/// The round spot behind the icon of a tile
const SPOT: f32 = 34.0;

#[derive(Debug, Clone, Copy)]
pub struct Colors {
    surface: Color,
    text: Color,
    quiet: Color,
    line: Color,
    hover: Color,
    /// Behind the icon of something that is off
    off: Color,
    dots: Color,
    accent: Color,
    /// Icons on the accent colour
    on_accent: Color,
    shadow: Color,
}

const LIGHT: Colors = Colors {
    surface: color!(0xfbfaf7),
    text: color!(0x22211f),
    quiet: color!(0x75726b),
    line: color!(0xe7e6e2),
    hover: color!(0xf1f0ec),
    off: color!(0xeceae5),
    dots: color!(0xa9a69e),
    accent: color!(0x2f6fde),
    on_accent: color!(0xffffff),
    shadow: color!(0x000000, 0.16),
};

const DARK: Colors = Colors {
    surface: color!(0x272624),
    text: color!(0xf3f1ea),
    quiet: color!(0xa5a197),
    line: color!(0x3a3936),
    hover: color!(0x32312e),
    off: color!(0x3a3936),
    dots: color!(0x8b887f),
    accent: color!(0x5b92f0),
    on_accent: color!(0xffffff),
    shadow: color!(0x000000, 0.4),
};

pub fn colors(dark: bool) -> Colors {
    if dark { DARK } else { LIGHT }
}

macro_rules! icons {
    ($($name:ident = $file:literal),* $(,)?) => {
        /// Icons from Lucide, see icons/LICENSE
        #[derive(Debug, Clone, Copy)]
        pub enum Icon { $($name),* }

        impl Icon {
            fn bytes(self) -> &'static [u8] {
                match self {
                    $(Self::$name => include_bytes!(concat!("../icons/", $file, ".svg"))),*
                }
            }
        }
    };
}

icons! {
    Airplane = "plane",
    Battery = "battery-medium",
    BatteryCharging = "battery-charging",
    Bluetooth = "bluetooth",
    Brightness = "sun",
    Check = "check",
    ChevronDown = "chevron-down",
    ChevronRight = "chevron-right",
    Dark = "moon",
    DoNotDisturb = "bell-off",
    Keyboard = "keyboard",
    Lock = "lock",
    Microphone = "mic",
    MicrophoneOff = "mic-off",
    Muted = "volume-x",
    Power = "power",
    PowerMode = "gauge",
    Screenshot = "camera",
    Settings = "settings",
    Volume = "volume-2",
    Wifi = "wifi",
}

impl Colors {
    pub fn icon<'a, M: 'a>(self, icon: Icon) -> Element<'a, M> {
        self.tinted(icon, self.text)
    }

    fn tinted<'a, M: 'a>(self, icon: Icon, tint: Color) -> Element<'a, M> {
        svg(svg::Handle::from_memory(icon.bytes()))
            .width(ICON)
            .height(ICON)
            .style(move |_: &Theme, _| svg::Style { color: Some(tint) })
            .into()
    }

    pub fn body<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        text(words)
            .size(BODY)
            .font(MEDIUM)
            .color(self.text)
            .wrapping(text::Wrapping::None)
            .into()
    }

    pub fn small<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        text(words)
            .size(SMALL)
            .font(FONT)
            .color(self.quiet)
            .wrapping(text::Wrapping::None)
            .into()
    }

    pub fn separator<'a, M: 'a>(self) -> Element<'a, M> {
        let line = container(space().width(Length::Fill).height(1))
            .style(move |_: &Theme| container::Style::default().background(self.line));
        container(line).padding([6.0, INSET]).into()
    }

    /// The surface that everything else sits on
    pub fn surface<'a, M: 'a>(
        self,
        content: impl Into<Element<'a, M>>,
    ) -> container::Container<'a, M> {
        container(content)
            .padding(8)
            .clip(true)
            .style(move |_: &Theme| container::Style {
                background: Some(self.surface.into()),
                border: Border {
                    color: self.line,
                    width: 1.0,
                    radius: 16.0.into(),
                },
                shadow: Shadow {
                    color: self.shadow,
                    offset: Vector::new(0.0, 8.0),
                    blur_radius: 32.0,
                },
                ..container::Style::default()
            })
    }

    /// Lets content that is taller than the screen scroll. There is no bar for it.
    pub fn scroll<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        let bar = scrollable::Scrollbar::hidden();
        scrollable(content)
            .direction(scrollable::Direction::Vertical(bar))
            .into()
    }

    fn press<'a, M: Clone + 'a>(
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
                border: border::rounded(RADIUS),
                text_color: self.text,
                ..button::Style::default()
            })
    }

    pub fn icon_button<'a, M: Clone + 'a>(self, icon: Icon, message: M) -> Element<'a, M> {
        self.press(self.icon(icon), message).padding(7).into()
    }

    /// A setting that a click switches on or off. If it has a menu, the arrow opens it,
    /// and so does a right click.
    pub fn tile<'a, M: Clone + 'a>(
        self,
        icon: Icon,
        name: &'a str,
        detail: Option<&str>,
        on: bool,
        switch: M,
        menu: Option<(bool, M)>,
    ) -> Element<'a, M> {
        let (tint, spot) = if on {
            (self.on_accent, self.accent)
        } else {
            (self.text, self.off)
        };
        let spot = container(self.tinted(icon, tint))
            .center(SPOT)
            .style(move |_: &Theme| {
                container::Style::default()
                    .background(spot)
                    .border(border::rounded(SPOT / 2.0))
            });
        let words = column![self.body(name)]
            .push(detail.map(|detail| self.small(shorten(detail))))
            .spacing(1);
        let content = row![spot, container(words).width(Length::Fill).clip(true)]
            .spacing(10)
            .align_y(Alignment::Center);
        let tile = self
            .press(content, switch)
            .padding([5.0, INSET - 5.0])
            .width(Length::Fill);
        let Some((open, menu)) = menu else {
            return tile.into();
        };
        let arrow = if open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        let arrow = self
            .press(self.tinted(arrow, self.quiet), menu.clone())
            .padding([13, 5]);
        mouse_area(row![tile, arrow].align_y(Alignment::Center))
            .on_right_press(menu)
            .into()
    }

    /// Tiles in two columns. The menu that is open goes under its own row.
    pub fn grid<'a, M: 'a>(
        self,
        tiles: Vec<(Element<'a, M>, Option<Element<'a, M>>)>,
    ) -> Element<'a, M> {
        let mut rows = column![];
        let mut tiles = tiles.into_iter();
        let mut first = true;
        while let Some((left, left_menu)) = tiles.next() {
            let (right, right_menu) = tiles
                .next()
                .unwrap_or_else(|| (space().width(Length::Fill).into(), None));
            let line = container(space().width(1).height(24))
                .style(move |_: &Theme| container::Style::default().background(self.line));
            let pair = row![
                container(left).width(Length::Fill),
                line,
                container(right).width(Length::Fill)
            ]
            .spacing(4)
            // Lines the arrows up with those of the sliders
            .padding(iced::padding::right(6))
            .align_y(Alignment::Center);
            rows = rows.push((!first).then(|| self.separator())).push(pair);
            if let Some(menu) = left_menu.or(right_menu) {
                rows = rows.push(self.separator()).push(menu);
            }
            first = false;
        }
        rows.into()
    }

    /// A row in a menu. The chosen one has a check mark.
    pub fn choice<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        chosen: bool,
        note: Option<Icon>,
        message: M,
    ) -> Element<'a, M> {
        let mark = if chosen {
            self.tinted(Icon::Check, self.accent)
        } else {
            space().width(ICON).into()
        };
        let content = row![
            mark,
            container(self.body(name)).width(Length::Fill).clip(true)
        ]
        .push(note.map(|icon| self.tinted(icon, self.quiet)))
        .spacing(INSET)
        .align_y(Alignment::Center);
        self.press(content, message)
            .padding([7.0, INSET])
            .width(Length::Fill)
            .into()
    }

    /// The last row in a menu, for what doesn't fit in it
    pub fn more<'a, M: Clone + 'a>(self, words: &'a str, message: M) -> Element<'a, M> {
        let content = row![space().width(ICON), self.small(words)].spacing(INSET);
        self.press(content, message)
            .padding([7.0, INSET])
            .width(Length::Fill)
            .into()
    }

    /// A line of words in a menu that has nothing to choose
    pub fn note<'a, M: 'a>(self, words: &'a str) -> Element<'a, M> {
        container(row![space().width(ICON), self.small(words)].spacing(INSET))
            .padding([7.0, INSET])
            .into()
    }

    pub fn slider<'a, M: 'a>(
        self,
        value: u32,
        max: u32,
        active: bool,
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Element<'a, M> {
        let bar = if active { self.accent } else { self.dots };
        Dots::new(value, max, bar, self.dots, self.text, on_change).into()
    }

    /// Shows a level from 0 to 1
    pub fn meter<'a, M: 'a>(self, level: f32) -> Element<'a, M> {
        Meter {
            level,
            loud: self.accent,
            quiet: self.dots,
        }
        .into()
    }

    /// A slider or meter between its icon button and an optional button at the end
    pub fn slider_row<'a, M: Clone + 'a>(
        self,
        start: Element<'a, M>,
        line: Element<'a, M>,
        end: Option<Element<'a, M>>,
    ) -> Element<'a, M> {
        let end = end.unwrap_or_else(|| space().width(ICON + 14.0).into());
        // The icon buttons have room around their icons. This lines the icons up with the rows.
        row![start, line, end]
            .spacing(6)
            .padding([2.0, INSET - 7.0])
            .align_y(Alignment::Center)
            .into()
    }
}

/// Names of networks and devices can be long, and a tile is small.
fn shorten(words: &str) -> String {
    const MOST: usize = 15;
    if words.chars().count() <= MOST {
        return words.to_owned();
    }
    let start: String = words.chars().take(MOST - 1).collect();
    format!("{}…", start.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_long_names() {
        assert_eq!(shorten("Fjord"), "Fjord");
        assert_eq!(shorten("Modern Mobile Mouse"), "Modern Mobile…");
        assert_eq!(shorten("Gästezimmer Süd"), "Gästezimmer Süd");
    }
}
