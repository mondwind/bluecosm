//! The design kit: every colour, size and control that Bluecosm's own screens use.
//!
//! One surface, thin separators instead of boxes, and colour only for what is on.

use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector, border,
    color, font,
    widget::{button, column, container, mouse_area, row, scrollable, space, stack, svg, text},
};

use crate::dots::{Dots, Mark, Meter};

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
/// Cells of the grid
const CELL: f32 = 72.0;
const CELL_ICON: f32 = 21.0;
const CELL_WORDS: f32 = 11.5;
const COLUMNS: usize = 3;

#[derive(Debug, Clone, Copy)]
pub struct Colors {
    surface: Color,
    text: Color,
    quiet: Color,
    line: Color,
    hover: Color,
    /// Behind the minus that takes a setting away
    off: Color,
    dots: Color,
    accent: Color,
    shadow: Color,
}

const LIGHT: Colors = Colors {
    surface: color!(0xfbfaf7),
    text: color!(0x22211f),
    quiet: color!(0x6c6961),
    line: color!(0xe5e3de),
    hover: color!(0xf1f0ec),
    off: color!(0xeceae5),
    dots: color!(0x8f8c84),
    accent: color!(0x2a66cf),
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
    ChevronUp = "chevron-up",
    ChevronRight = "chevron-right",
    Dark = "moon",
    DoNotDisturb = "bell-off",
    Keyboard = "keyboard",
    Lock = "lock",
    Minus = "minus",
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
        self.sized(icon, tint, ICON)
    }

    fn sized<'a, M: 'a>(self, icon: Icon, tint: Color, size: f32) -> Element<'a, M> {
        svg(svg::Handle::from_memory(icon.bytes()))
            .width(size)
            .height(size)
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
        self.words(words, SMALL, self.quiet)
    }

    fn words<'a, M: 'a>(
        self,
        words: impl text::IntoFragment<'a>,
        size: f32,
        tint: Color,
    ) -> Element<'a, M> {
        text(words)
            .size(size)
            .font(FONT)
            .color(tint)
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

    /// A quiet button that is only a word
    pub fn word_button<'a, M: Clone + 'a>(self, word: &'a str, message: M) -> Element<'a, M> {
        self.press(self.small(word), message).padding([8, 8]).into()
    }

    fn mark<'a, M: 'a>(self, on: bool, width: impl Into<Length>, height: f32) -> Element<'a, M> {
        Mark {
            width: width.into(),
            height,
            on,
            bar: self.accent,
            dots: self.dots,
        }
        .into()
    }

    /// A setting in the grid. A click switches it. The line under it is solid when it is on and
    /// dotted when it is off, and missing for something that is neither. If it has a menu, the
    /// arrow in its corner opens that, and so does a right click.
    pub fn cell<'a, M: Clone + 'a>(
        self,
        icon: Icon,
        name: &'a str,
        on: Option<bool>,
        switch: M,
        corner: Corner<M>,
    ) -> Element<'a, M> {
        let tint = if on == Some(true) {
            self.text
        } else {
            self.quiet
        };
        let mark = match on {
            Some(on) => self.mark(on, 24, 3.0),
            None => space().height(3).into(),
        };
        let content = column![
            self.sized(icon, tint, CELL_ICON),
            self.words(name, CELL_WORDS, tint),
            mark
        ]
        .spacing(6)
        .align_x(Alignment::Center);
        let cell = self
            .press(container(content).center(Length::Fill), switch)
            .padding(0)
            .width(Length::Fill)
            .height(CELL);
        let in_corner = |content: Element<'a, M>| {
            container(content)
                .width(Length::Fill)
                .align_x(Alignment::End)
                .padding(2)
        };
        match corner {
            Corner::Empty => cell.into(),
            Corner::Remove => {
                // Only a sign: the whole cell takes the click
                let minus = container(self.sized(Icon::Minus, self.text, 12.0))
                    .center(16)
                    .style(move |_: &Theme| {
                        container::Style::default()
                            .background(self.off)
                            .border(border::rounded(8))
                    });
                stack![cell, in_corner(container(minus).padding(4).into())].into()
            }
            Corner::Menu { open, show } => {
                let arrow = if open {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                };
                let arrow = self
                    .press(self.sized(arrow, self.quiet, 14.0), show.clone())
                    .padding(7);
                mouse_area(stack![cell, in_corner(arrow.into())])
                    .on_right_press(show)
                    .into()
            }
        }
    }

    pub fn grid<'a, M: 'a>(self, cells: Vec<Element<'a, M>>) -> Element<'a, M> {
        let mut rows = column![];
        let mut cells = cells.into_iter().peekable();
        while cells.peek().is_some() {
            let filler = std::iter::repeat_with(|| space().width(Length::Fill).into());
            let cells = cells.by_ref().chain(filler).take(COLUMNS);
            let cells = cells.map(|cell| container(cell).width(Length::Fill).into());
            rows = rows.push(row(cells.collect::<Vec<_>>()));
        }
        container(rows).padding([0, 4]).into()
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
            .padding([5, 0])
            .width(Length::Fill)
            .style(|_: &Theme, _| button::Style::default())
            .into()
    }

    /// Settings that are not in the grid, to put back
    pub fn tray<'a, M: Clone + 'a>(
        self,
        spare: impl Iterator<Item = (Icon, &'a str, M)>,
    ) -> Element<'a, M> {
        let chips = spare.map(|(icon, name, add)| {
            let content = row![
                self.sized(icon, self.quiet, 15.0),
                self.words(format!("+ {name}"), SMALL, self.text)
            ]
            .spacing(7)
            .align_y(Alignment::Center);
            button(content)
                .on_press(add)
                .padding([7, 11])
                .style(move |_: &Theme, status| button::Style {
                    background: (status != button::Status::Active).then(|| self.hover.into()),
                    border: Border {
                        color: self.dots,
                        width: 1.0,
                        radius: 16.0.into(),
                    },
                    ..button::Style::default()
                })
                .into()
        });
        let chips = row(chips.collect::<Vec<_>>()).spacing(8);
        container(column![self.small("Not in your menu"), chips.wrap()].spacing(8))
            .padding([4.0, INSET])
            .into()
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

/// What is in the top right corner of a cell
pub enum Corner<M> {
    Empty,
    Remove,
    Menu { open: bool, show: M },
}
