//! The design kit: every colour, size and control that Bluecosm's own screens use.
//!
//! One surface, thin separators instead of boxes, and colour only for what is on. The sizes
//! come from version 4 of the design.

use std::{collections::BTreeSet, f32::consts::PI, sync::Mutex, time::Instant};

use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Rotation, Shadow, Size, Theme,
    Vector,
    advanced::text::{self as advanced_text, Paragraph as _},
    border, color,
    widget::{button, column, container, mouse_area, row, scrollable, space, stack, svg, text},
};

use crate::{
    dots::{Dots, Mark},
    motion::Slide,
    switch::between,
    symbol::{self, Symbol},
};

/// Fedora's interface font, a version of Inter
pub const FONT: Font = Font::with_name("Adwaita Sans");

const BODY: f32 = 13.0;
const SMALL: f32 = 12.0;
const TINY: f32 = 11.5;
const ICON: f32 = 18.0;
/// From the edge of the surface to its lines and icons
const INSET: f32 = 16.0;

/// Cells of the grid
const CELL: f32 = 72.0;
const COLUMNS: usize = 3;
/// The pill behind the icon of a cell
const PILL: Size = Size::new(48.0, 32.0);
/// The longest name a cell has room for
const CELL_NAME: f32 = 96.0;

/// Rows of a list, and the column in them for the check mark
const ROW: f32 = 34.0;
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
    pub(crate) shadow: Color,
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
    Activity = "activity",
    Airplane = "plane",
    AppList = "panels-top-left",
    Apps = "layout-grid",
    Back = "arrow-left",
    Battery = "battery-medium",
    BatteryCharging = "battery-charging",
    BatteryLow = "battery-low",
    Bell = "bell",
    Bin = "trash-2",
    Bluetooth = "bluetooth",
    Brightness = "sun",
    Calendar = "calendar",
    Car = "car",
    Check = "check",
    ChevronDown = "chevron-down",
    ChevronRight = "chevron-right",
    Clipboard = "clipboard",
    Clock = "clock",
    Close = "x",
    Code = "qr-code",
    Coffee = "coffee",
    Copy = "copy",
    Dark = "moon",
    Desktop = "layout-dashboard",
    Display = "monitor",
    DoNotDisturb = "bell-off",
    Elsewhere = "external-link",
    Ethernet = "ethernet-port",
    Eye = "eye",
    EyeOff = "eye-off",
    File = "file",
    Folder = "folder",
    Gamepad = "gamepad-2",
    Globe = "globe",
    Headphones = "headphones",
    House = "house",
    Info = "info",
    Keyboard = "keyboard",
    Languages = "languages",
    Laptop = "laptop",
    Layers = "layers",
    Leaf = "leaf",
    Lock = "lock",
    LogOut = "log-out",
    Maximize = "maximize-2",
    Minimize = "minimize-2",
    Minus = "minus",
    Microphone = "mic",
    MicrophoneOff = "mic-off",
    Mouse = "mouse",
    Muted = "volume-x",
    Next = "skip-forward",
    Palette = "palette",
    Panel = "panel-top",
    Pencil = "pencil",
    Phone = "smartphone",
    Picture = "image",
    Plug = "plug",
    Plus = "plus",
    Pointer = "mouse-pointer-2",
    Power = "power",
    PowerMode = "gauge",
    Printer = "printer",
    Restart = "rotate-ccw",
    Scale = "scale",
    Screenshot = "camera",
    Search = "search",
    Settings = "settings",
    Shield = "shield",
    ShieldOn = "shield-check",
    Sliders = "sliders-horizontal",
    Speaker = "speaker",
    Tablet = "tablet",
    Tiled = "columns-2",
    Touchpad = "touchpad",
    Tray = "inbox",
    Unplugged = "unplug",
    User = "user",
    Volume = "volume-2",
    VolumeLow = "volume-1",
    Wifi = "wifi",
    WifiOff = "wifi-off",
    Window = "app-window",
    Zap = "zap",
}

impl Colors {
    /// The colours on their way to those of another look. Everything else is as in that one.
    pub fn toward(self, other: Self, progress: f32) -> Self {
        let mix = |from, to| between(from, to, progress);
        Self {
            surface: mix(self.surface, other.surface),
            text: mix(self.text, other.text),
            quiet: mix(self.quiet, other.quiet),
            line: mix(self.line, other.line),
            hover: mix(self.hover, other.hover),
            tint: mix(self.tint, other.tint),
            off: mix(self.off, other.off),
            dots: mix(self.dots, other.dots),
            accent: mix(self.accent, other.accent),
            track: mix(self.track, other.track),
            danger: mix(self.danger, other.danger),
            danger_tint: mix(self.danger_tint, other.danger_tint),
            ..other
        }
    }

    /// The same for a page that has very little room
    pub fn narrow(self, is_narrow: bool) -> Self {
        Self { is_narrow, ..self }
    }

    /// Whether there is only room for short names
    pub fn narrow_words(self) -> bool {
        self.is_narrow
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

    /// Behind everything, for a picture of it
    pub fn surface_color(self) -> Color {
        self.surface
    }

    /// Under what floats above everything else
    pub fn shadow_color(self) -> Color {
        self.shadow
    }

    pub fn accent_color(self) -> Color {
        self.accent
    }

    /// Behind the sidebar, unless that is like the rest
    pub fn sidebar_color(self) -> Option<Color> {
        self.sidebar
    }

    /// Behind buttons and fields
    pub fn control_color(self) -> Color {
        self.off
    }

    pub fn text(self) -> Color {
        self.text
    }

    pub fn icon<'a, M: 'a>(self, icon: Icon) -> Element<'a, M> {
        self.tinted(icon, self.text)
    }

    pub(crate) fn tinted<'a, M: 'a>(self, icon: Icon, tint: Color) -> Element<'a, M> {
        self.sized(icon, tint, ICON)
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

    pub fn separator<'a, M: 'a>(self) -> Element<'a, M> {
        let line = container(space().width(Length::Fill).height(1))
            .style(move |_: &Theme| container::Style::default().background(self.line));
        container(line).padding([6.0, INSET]).into()
    }

    /// The surface that everything else sits on
    pub fn surface<'a, M: 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        radius: f32,
    ) -> container::Container<'a, M> {
        container(content)
            .clip(true)
            .style(move |_: &Theme| container::Style {
                background: Some(self.surface.into()),
                border: Border {
                    color: self.line,
                    width: 1.0,
                    radius: radius.into(),
                },
                shadow: Shadow {
                    color: self.shadow,
                    offset: Vector::new(0.0, 12.0),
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

    /// A button in the top row
    pub fn icon_button<'a, M: Clone + 'a>(self, icon: Icon, message: M) -> Element<'a, M> {
        self.press(self.icon(icon), message).padding(9).into()
    }

    /// The menu symbol. `open` says whether its list shows, `editing` whether it is a tick.
    pub fn symbol<'a, M: Clone + 'a>(
        self,
        symbol: &Symbol,
        now: Instant,
        (open, editing): (bool, bool),
        on: SymbolEvents<M>,
    ) -> Element<'a, M> {
        let active = open || editing;
        let lines = if active { self.accent } else { self.text };
        let drawing = symbol.draw(now, lines, self.dots, !active);
        let background = if symbol.pressed {
            Some(self.off)
        } else if symbol.hovered || active {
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

    /// The short list that opens from the menu symbol
    pub fn popover<'a, M: Clone + 'a>(
        self,
        rows: impl IntoIterator<Item = (Icon, &'a str, M)>,
    ) -> Element<'a, M> {
        let rows = rows.into_iter().map(|(icon, words, message)| {
            let content = row![
                self.sized(icon, self.quiet, 16.0),
                self.words(words, BODY, self.text)
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            self.press(container(content).center_y(Length::Fill), message)
                .padding([0, 10])
                .width(Length::Fill)
                .height(36)
                .into()
        });
        self.surface(container(column(rows)).padding(4), 12.0)
            .width(220)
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

    /// A setting in the grid. A click switches it, and a tint behind its icon shows that it is
    /// on. If it has a list, the arrow in its corner opens that, and so does a right click.
    pub fn cell<'a, M: Clone + 'a>(
        self,
        icon: Icon,
        name: &str,
        on: bool,
        switch: M,
        corner: Corner<M>,
    ) -> Element<'a, M> {
        let (tint, ink) = if on {
            (self.accent, self.text)
        } else {
            (self.quiet, self.quiet)
        };
        let pill = container(self.sized(icon, tint, 20.0))
            .center_x(PILL.width)
            .center_y(PILL.height)
            .style(move |_: &Theme| container::Style {
                background: on.then_some(Background::Color(self.tint)),
                border: border::rounded(PILL.height / 2.0),
                ..container::Style::default()
            });
        let content = column![pill, self.words(self.fit(name, TINY, CELL_NAME), TINY, ink)]
            .spacing(5)
            .align_x(Alignment::Center);
        let cell = self
            .press(container(content).center(Length::Fill), switch)
            .padding(0)
            .width(Length::Fill)
            .height(CELL);
        let in_corner = |content: Element<'a, M>, right: f32| {
            container(content)
                .width(Length::Fill)
                .align_x(Alignment::End)
                .padding(iced::padding::top(6).right(right))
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
                stack![cell, in_corner(minus.into(), 14.0)].into()
            }
            Corner::List { open, show } => {
                let arrow = self.arrow(Icon::ChevronDown, 14.0, open.unwrap_or(0.0) * PI);
                let arrow = button(container(arrow).center(28))
                    .on_press(show.clone())
                    .padding(0)
                    .style(move |_: &Theme, status| button::Style {
                        background: (open.is_some() || status != button::Status::Active)
                            .then(|| self.hover.into()),
                        border: border::rounded(14),
                        ..button::Style::default()
                    });
                mouse_area(stack![cell, in_corner(arrow.into(), 2.0)])
                    .on_right_press(show)
                    .into()
            }
        }
    }

    /// A quiet arrow, turned by this angle
    pub(crate) fn arrow<'a, M: 'a>(self, icon: Icon, size: f32, turn: f32) -> Element<'a, M> {
        svg(svg::Handle::from_memory(icon.bytes()))
            .width(size)
            .height(size)
            .rotation(Rotation::Floating(turn.into()))
            .style(move |_: &Theme, _| svg::Style {
                color: Some(self.quiet),
            })
            .into()
    }

    /// Cells in rows of three. A list goes right under the row of its cell.
    pub fn grid<'a, M: 'a>(
        self,
        cells: Vec<(Element<'a, M>, Option<Element<'a, M>>)>,
    ) -> Element<'a, M> {
        let mut rows = column![];
        let mut cells = cells.into_iter().peekable();
        while cells.peek().is_some() {
            let mut list = None;
            let mut row = row![];
            for _ in 0..COLUMNS {
                let (cell, own_list) = cells.next().unwrap_or_else(|| (space().into(), None));
                row = row.push(container(cell).width(Length::Fill));
                list = list.or(own_list);
            }
            rows = rows.push(container(row).padding([0, 12])).push(list);
        }
        rows.into()
    }

    /// A list that slides open: a line, its rows, and a link to all the settings. Without progress it
    /// is always open, and has no line above it.
    pub fn list<'a, M: Clone + 'a>(
        self,
        rows: Vec<Element<'a, M>>,
        settings: &'a str,
        open_settings: M,
        progress: Option<f32>,
    ) -> Element<'a, M> {
        let line = container(space().width(Length::Fill).height(1))
            .style(move |_: &Theme| container::Style::default().background(self.line));
        // Everything lines up with the names in the rows
        let names = 8.0 + CHECK + 10.0;
        let link = self
            .press(
                container(self.words(settings, BODY, self.quiet)).center_y(Length::Fill),
                open_settings,
            )
            .padding(iced::padding::left(names).right(8))
            .width(Length::Fill)
            .height(ROW);
        let rows = column(rows)
            .push(container(line).padding(iced::padding::all(4).right(8).left(names)))
            .push(link);
        let rows = container(rows).padding([0, 8]);
        let Some(progress) = progress else {
            return rows.into();
        };
        Slide::new(column![self.separator(), rows], progress, self.surface).into()
    }

    /// A row in a list, with a check mark if it is in use, and what a click does if that isn't
    /// clear from the name
    pub fn choice<'a, M: Clone + 'a>(
        self,
        name: &str,
        chosen: bool,
        end: End<'a>,
        message: M,
    ) -> Element<'a, M> {
        let mark = if chosen {
            self.sized(Icon::Check, self.accent, CHECK)
        } else {
            space().width(CHECK).into()
        };
        let end = match end {
            End::Empty => None,
            End::Action(words) => Some(self.words(words, SMALL, self.quiet)),
            End::Locked => Some(self.sized(Icon::Lock, self.quiet, 14.0)),
        };
        let content = row![
            mark,
            self.words(self.fit(name, BODY, 210.0), BODY, self.text),
            space().width(Length::Fill)
        ]
        .push(end)
        .spacing(10)
        .align_y(Alignment::Center);
        self.press(container(content).center_y(Length::Fill), message)
            .padding([0, 8])
            .width(Length::Fill)
            .height(ROW)
            .into()
    }

    /// A VPN that is on, and how far its row has slid open
    pub fn vpn<'a, M: Clone + 'a>(self, name: &str, off: M, shown: f32) -> Element<'a, M> {
        let words = format!("{} VPN is on", self.fit(name, BODY, 150.0));
        let disconnect = text("Disconnect").size(SMALL).font(self.font);
        let disconnect = button(container(disconnect).center_y(28))
            .on_press(off)
            .padding(0)
            .style(move |_: &Theme, status| button::Style {
                text_color: if status == button::Status::Active {
                    self.quiet
                } else {
                    self.danger
                },
                ..button::Style::default()
            });
        let content = row![
            self.tinted(Icon::ShieldOn, self.accent),
            self.words(words, BODY, self.text),
            space().width(Length::Fill),
            disconnect
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let content = container(content).center_y(36).padding([0.0, INSET]);
        Slide::new(content, shown, self.surface).into()
    }

    /// A row with words and nothing to click
    pub fn note<'a, M: 'a>(self, words: &'a str) -> Element<'a, M> {
        container(self.words(words, BODY, self.quiet))
            .center_y(ROW)
            .padding(iced::padding::left(8.0 + CHECK + 10.0))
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

    /// Settings that are not in the grid, to put back
    pub fn tray<'a, M: Clone + 'a>(
        self,
        spare: impl Iterator<Item = (Icon, &'a str, M)>,
    ) -> Element<'a, M> {
        self.spare("Not in your menu", spare)
    }

    /// The same under another title
    pub fn spare<'a, M: Clone + 'a>(
        self,
        title: &'a str,
        spare: impl Iterator<Item = (Icon, &'a str, M)>,
    ) -> Element<'a, M> {
        let chips = spare.map(|(icon, name, add)| {
            let words = format!("+ {name}");
            let width = (10.0 + 15.0 + 7.0 + self.width(&words, SMALL) + 12.0).ceil();
            let content = row![
                self.sized(icon, self.quiet, 15.0),
                self.words(words, SMALL, self.text)
            ]
            .spacing(7)
            .align_y(Alignment::Center);
            let chip = button(container(content).center_y(Length::Fill))
                .on_press(add)
                .padding(iced::padding::left(10))
                .width(width)
                .height(32)
                .style(move |_: &Theme, status| button::Style {
                    background: (status != button::Status::Active).then(|| self.hover.into()),
                    border: border::rounded(self.round),
                    ..button::Style::default()
                });
            stack![chip, self.dashes(width, 32.0)].into()
        });
        let chips = row(chips.collect::<Vec<_>>()).spacing(8);
        let title = self.words(title, TINY, self.quiet);
        container(column![title, chips.wrap()].spacing(8))
            .padding([2.0, INSET])
            .into()
    }

    /// A dashed pill, for something that isn't there yet
    pub(crate) fn dashes<'a, M: 'a>(self, width: f32, height: f32) -> Element<'a, M> {
        let (inner_width, inner_height) = (width - 1.0, height - 1.0);
        let radius = inner_height / 2.0;
        let drawing = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}"><rect x="0.5" y="0.5" width="{inner_width}" height="{inner_height}" rx="{radius}" fill="none" stroke="black" stroke-dasharray="3 3"/></svg>"#
        );
        svg(svg::Handle::from_memory(drawing.into_bytes()))
            .width(width)
            .height(height)
            .style(move |_: &Theme, _| svg::Style {
                color: Some(self.dots),
            })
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

    /// A line for something with an amount or a few choices, behind its icon. A click on the
    /// icon can do something, and an arrow at the end can open a list.
    pub fn line<'a, M: Clone + 'a>(
        self,
        icon: Icon,
        on_icon: Option<M>,
        line: Element<'a, M>,
        list: Option<(Option<f32>, M)>,
    ) -> Element<'a, M> {
        let start: Element<'a, M> = match on_icon {
            Some(message) => self.press(self.icon(icon), message).padding(7).into(),
            None => container(self.icon(icon)).padding(7).into(),
        };
        let end: Element<'a, M> = match list {
            Some((open, show)) => {
                let turn = open.unwrap_or(0.0) * PI / 2.0;
                self.press(self.arrow(Icon::ChevronRight, 16.0, turn), show)
                    .padding([8, 4])
                    .into()
            }
            None => space().width(24).into(),
        };
        let line = container(line)
            .width(Length::Fill)
            .padding(iced::padding::right(12));
        // The icon has room around it for a click, which reaches into the inset and the gap
        row![start, space().width(5), line, end]
            .padding(iced::padding::left(INSET - 7.0).right(INSET))
            .align_y(Alignment::Center)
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

/// What is in the top right corner of a cell
pub enum Corner<M> {
    Empty,
    Remove,
    /// An arrow for its list, which is this far open, if it is
    List {
        open: Option<f32>,
        show: M,
    },
}

/// What is at the end of a row in a list
pub enum End<'a> {
    Empty,
    Action(&'a str),
    Locked,
}

impl Colors {
    /// How wide the words are on screen
    pub(crate) fn width(self, words: &str, size: f32) -> f32 {
        type Paragraph = <iced::Renderer as advanced_text::Renderer>::Paragraph;
        Paragraph::with_text(advanced_text::Text {
            content: words,
            bounds: Size::INFINITE,
            size: size.into(),
            line_height: advanced_text::LineHeight::default(),
            font: self.font,
            align_x: advanced_text::Alignment::Default,
            align_y: iced::alignment::Vertical::Top,
            shaping: advanced_text::Shaping::Advanced,
            wrapping: advanced_text::Wrapping::None,
        })
        .min_width()
    }

    /// Shortens words that are wider than there is room for.
    pub(crate) fn fit(self, words: &str, size: f32, room: f32) -> String {
        let mut words = words.to_owned();
        if self.width(&words, size) <= room {
            return words;
        }
        while words.pop().is_some() {
            let short = format!("{}…", words.trim_end());
            if self.width(&short, size) <= room {
                return short;
            }
        }
        words
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_only_what_is_too_long() {
        assert_eq!(DARK.fit("Fjord", TINY, CELL_NAME), "Fjord");
        let long = DARK.fit("Modern Mobile Mouse in the kitchen", TINY, CELL_NAME);
        assert!(long.starts_with("Modern") && long.ends_with('…'));
        assert!(DARK.width(&long, TINY) <= CELL_NAME);
    }
}
