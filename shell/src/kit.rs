//! The design kit: every colour, size and control that Bluecosm's own screens use.
//!
//! One surface, thin separators instead of boxes, and colour only for what is on.

use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector, border,
    color, font,
    widget::{button, column, container, row, slider, space, svg, text, toggler},
};

/// Fedora's interface font, a version of Inter
pub const FONT: Font = Font::with_name("Adwaita Sans");
const MEDIUM: Font = Font {
    weight: font::Weight::Medium,
    ..FONT
};

const BODY: f32 = 14.0;
const SMALL: f32 = 12.0;
const ICON: f32 = 18.0;
const RADIUS: f32 = 8.0;
/// Space from the edge of the surface to the words and lines in it
const INSET: f32 = 12.0;

#[derive(Debug, Clone, Copy)]
pub struct Colors {
    surface: Color,
    text: Color,
    quiet: Color,
    line: Color,
    hover: Color,
    off: Color,
    accent: Color,
    knob: Color,
    shadow: Color,
}

const LIGHT: Colors = Colors {
    surface: color!(0xfbfaf7),
    text: color!(0x22211f),
    quiet: color!(0x75726b),
    line: color!(0xe7e6e2),
    hover: color!(0xf1f0ec),
    off: color!(0xd6d4cf),
    accent: color!(0x2f6fde),
    knob: color!(0xffffff),
    shadow: color!(0x000000, 0.16),
};

const DARK: Colors = Colors {
    surface: color!(0x272624),
    text: color!(0xf3f1ea),
    quiet: color!(0xa5a197),
    line: color!(0x3a3936),
    hover: color!(0x32312e),
    off: color!(0x504e4a),
    accent: color!(0x5b92f0),
    knob: color!(0xffffff),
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
    Battery = "battery-medium",
    BatteryCharging = "battery-charging",
    Bluetooth = "bluetooth",
    Brightness = "sun",
    Check = "check",
    ChevronDown = "chevron-down",
    ChevronRight = "chevron-right",
    Dark = "moon",
    DoNotDisturb = "bell-off",
    Lock = "lock",
    Muted = "volume-x",
    Power = "power",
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

    /// A row with a switch. Pressing anywhere on the row flips it.
    pub fn switch_row<'a, M: Clone + 'a>(
        self,
        icon: Icon,
        name: &'a str,
        detail: Option<String>,
        on: bool,
        message: M,
    ) -> Element<'a, M> {
        let flip = message.clone();
        let switch =
            toggler(on)
                .size(20)
                .on_toggle(move |_| flip.clone())
                .style(move |_: &Theme, _| toggler::Style {
                    background: (if on { self.accent } else { self.off }).into(),
                    background_border_width: 0.0,
                    background_border_color: Color::TRANSPARENT,
                    foreground: self.knob.into(),
                    foreground_border_width: 0.0,
                    foreground_border_color: Color::TRANSPARENT,
                    text_color: None,
                    border_radius: None,
                    padding_ratio: 0.12,
                });
        let words = column![self.body(name)]
            .push(detail.map(|detail| self.small(detail)))
            .spacing(1);
        let content = row![
            self.icon(icon),
            container(words).width(Length::Fill).clip(true),
            switch
        ]
        .spacing(INSET)
        .align_y(Alignment::Center);
        self.press(container(content).center_y(36), message)
            .padding([4.0, INSET])
            .width(Length::Fill)
            .into()
    }

    /// A row in a list where one entry is chosen
    pub fn choice<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        chosen: bool,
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
        .spacing(INSET)
        .align_y(Alignment::Center);
        self.press(content, message)
            .padding([7.0, INSET])
            .width(Length::Fill)
            .into()
    }

    pub fn slider<'a, M: Clone + 'a>(
        self,
        value: u32,
        on_change: impl Fn(u32) -> M + 'a,
    ) -> slider::Slider<'a, u32, M> {
        slider(0..=100, value.min(100), on_change)
            .height(20)
            .style(move |_: &Theme, _| slider::Style {
                rail: slider::Rail {
                    backgrounds: (self.accent.into(), self.off.into()),
                    width: 4.0,
                    border: border::rounded(2.0),
                },
                handle: slider::Handle {
                    shape: slider::HandleShape::Circle { radius: 8.0 },
                    background: self.knob.into(),
                    border_width: 1.0,
                    border_color: self.off,
                },
            })
    }

    /// A slider between its icon button and an optional button at the end
    pub fn slider_row<'a, M: Clone + 'a>(
        self,
        start: Element<'a, M>,
        slider: slider::Slider<'a, u32, M>,
        end: Option<Element<'a, M>>,
    ) -> Element<'a, M> {
        let end = end.unwrap_or_else(|| space().width(ICON + 14.0).into());
        // The icon buttons have room around their icons. This lines the icons up with the rows.
        row![start, slider, end]
            .spacing(6)
            .padding([2.0, INSET - 7.0])
            .align_y(Alignment::Center)
            .into()
    }
}
