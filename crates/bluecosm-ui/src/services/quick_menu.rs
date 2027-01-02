//! The quick menu, for the settings you change most. The panel shows it, and so does a program of its
//! own where the panel doesn't run.

mod layout;

use std::{
    collections::HashMap,
    env, io,
    process::{Child, Command},
    time::Instant,
};

use crate::kit::{Colors, Density, End, Icon};
use crate::motion::{Slide, Spring};
use crate::services::sound::{self, Direction, Sound};
use crate::themes;
use crate::widgets::symbol::Symbol;
use crate::widgets::tile::{Capsule, Stadium};
use bluecosm_core::config::{DARK_MODE, DO_NOT_DISTURB, Setting};
use bluecosm_core::hardware::bluetooth::Bluetooth;
use bluecosm_core::hardware::network::ActiveVpn;
use bluecosm_core::hardware::power::Mode;
use bluecosm_core::hardware::system::{self, Change, Details, Part, System};
use bluecosm_core::hardware::wifi::Wifi;
use bluecosm_core::watch;

use iced::{
    Alignment, Background, Element, Length, Subscription, Task, Theme, border,
    widget::{button, column, container, mouse_area, row, space, svg, tooltip},
    window,
};

use layout::{Cell, Hidden};

/// Default menu width at standard density.
pub const WIDTH: f32 = 368.0;
/// Lists show this many networks or devices. The settings have the rest.
const MOST: usize = 6;
/// Active corner radius of the Soft Stadium quick toggles.
const STADIUM_ACTIVE_RADIUS: f32 = 11.0;

/// Density-scaled layout metrics for the Kinetic Compact quick menu.
#[derive(Debug, Clone, Copy)]
struct Metrics {
    width: f32,
    pad: f32,
    sec_gap: f32,
    grid_gap: f32,
    conn_h: f32,
    stadium_w: f32,
    stadium_h: f32,
    stadium_icon: f32,
    slider_gap: f32,
    util_btn: f32,
}

impl Metrics {
    const fn of(density: Density) -> Self {
        match density {
            Density::Compact => Self {
                width: 344.0,
                pad: 12.0,
                sec_gap: 10.0,
                grid_gap: 6.0,
                conn_h: 40.0,
                stadium_w: 54.0,
                stadium_h: 36.0,
                stadium_icon: 16.0,
                slider_gap: 4.0,
                util_btn: 26.0,
            },
            Density::Standard => Self {
                width: WIDTH,
                pad: 14.0,
                sec_gap: 14.0,
                grid_gap: 8.0,
                conn_h: 44.0,
                stadium_w: 60.0,
                stadium_h: 40.0,
                stadium_icon: 17.0,
                slider_gap: 6.0,
                util_btn: 28.0,
            },
            Density::Spacious => Self {
                width: 400.0,
                pad: 18.0,
                sec_gap: 18.0,
                grid_gap: 10.0,
                conn_h: 50.0,
                stadium_w: 68.0,
                stadium_h: 46.0,
                stadium_icon: 19.0,
                slider_gap: 8.0,
                util_btn: 30.0,
            },
        }
    }
}

/// Width of the quick menu for the active interface density.
pub fn width(kit: Colors) -> f32 {
    Metrics::of(kit.density()).width
}

pub struct Menu {
    dark: bool,
    look: Colors,
    pub do_not_disturb: bool,
    pub sound: Sound,
    open: Option<List>,
    hidden: Hidden,
    editing: bool,
    /// How far each list has slid open. The one before it folds away meanwhile.
    folds: Vec<(List, Spring)>,
    symbol: Symbol,
    /// How far the settings that aren't in the grid have slid open
    spare_shown: Spring,
    /// The moment that movements are drawn for
    now: Instant,
    pub system: System,
    /// The rows of VPNs, which slide in and out
    vpns: Vec<(ActiveVpn, Spring)>,
    /// Counts the changes of each part, so that an answer from before the last one can't undo it on
    /// screen
    changes: HashMap<Part, u64>,
}

const SCREENSHOT: Message = Message::Open(&["cosmic-screenshot"]);

/// The lists inside the menu. One is open at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum List {
    Outputs,
    Wifi,
    Bluetooth,
    KeyboardLight,
    Microphones,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// For whoever shows the menu: it is done
    Close,
    Sound(sound::Update),
    Volume(u32),
    Mute(Direction),
    Device(u32),
    Show(List),
    /// Hover / press states for the top-left Edit symbol button
    Point(bool),
    Hold,
    Release,
    Edit,
    /// Time to draw the next step of a movement
    Frame,
    /// Takes a setting out of the grid, or puts it back
    Move(Cell),
    /// This setting was changed somewhere
    Setting(watch::Part),
    /// This part of the system may have changed
    News(Part),
    /// What was read of one part, or of all at the start, with the changes until then
    System(Option<Part>, u64, System),
    Change(Change),
    Changed(&'static [Part]),
    DarkMode,
    DoNotDisturb,
    Open(&'static [&'static str]),
    /// Opens Bluecosm's own settings with these arguments
    Settings(Vec<String>),
}

impl Menu {
    pub fn new() -> (Self, Task<Message>) {
        let dark = DARK_MODE.read();
        let menu = Self {
            dark,
            look: themes::look(dark),
            do_not_disturb: DO_NOT_DISTURB.read(),
            sound: Sound::default(),
            open: None,
            hidden: Hidden::read(),
            editing: false,
            folds: Vec::new(),
            symbol: Symbol::default(),
            spare_shown: Spring::fold(0.0),
            now: Instant::now(),
            system: System::default(),
            vpns: Vec::new(),
            changes: HashMap::new(),
        };
        let details = Details {
            networks: true,
            ..Details::default()
        };
        let read = Task::perform(system::read(details), |system| {
            Message::System(None, 0, system)
        });
        (menu, read)
    }

    /// What can be seen of it while it is closed: the symbols and names in the panel
    pub fn glance(&self) -> impl PartialEq + use<> {
        let wifi = self.system.wifi.as_ref();
        let bluetooth = self.system.bluetooth.as_ref();
        let connected = bluetooth.and_then(|it| it.paired().find(|device| device.connected));
        (
            wifi.map(|wifi| (wifi.on, wifi.connected.clone())),
            self.system.wired,
            bluetooth.is_some_and(|bluetooth| !bluetooth.adapters.is_empty()),
            connected.map(|device| device.name.clone()),
            bluetooth.is_some_and(Bluetooth::is_on),
            (self.sound.volume(), self.sound.muted(Direction::Output)),
        )
    }

    pub fn look(&self) -> Colors {
        self.look
    }

    fn count(&self, part: Part) -> u64 {
        self.changes.get(&part).copied().unwrap_or(0)
    }

    fn read_system(&self, part: Part) -> Task<Message> {
        let changes = self.count(part);
        let details = Details {
            only: Some(part),
            ..Details::default()
        };
        Task::perform(system::read(details), move |system| {
            Message::System(Some(part), changes, system)
        })
    }

    /// Whatever is in the menu while it shows
    pub fn needs(&self) -> Vec<Part> {
        let mut needs = Part::ALL.to_vec();
        if self.open != Some(List::Wifi) {
            needs.retain(|part| *part != Part::Networks);
        }
        needs
    }

    /// What keeps these parts up to date. The others stay as they are, and nobody asks about them.
    pub fn subscription(&self, needs: &[Part]) -> Subscription<Message> {
        let frames = if self.is_moving() {
            window::frames().map(|_| Message::Frame)
        } else {
            Subscription::none()
        };
        let parts = needs.iter().map(|part| {
            // Each on its own, so that another one doesn't start them all over
            Subscription::run_with(*part, system::follow).map(Message::News)
        });
        let sound = Subscription::run(sound::follow).map(Message::Sound);
        Subscription::batch([frames, sound].into_iter().chain(parts))
    }

    /// Closes everything inside it, for the next time.
    pub fn tidy(&mut self) {
        self.open = None;
        self.folds.clear();
        if self.editing {
            self.edit(false);
        }
        self.spare_shown.jump(0.0);
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Close => {}
            Message::Sound(update) => self.sound.apply(update),
            Message::Volume(volume) => self.sound.set_volume(volume),
            Message::Mute(direction) => self.sound.toggle_mute(direction),
            Message::Device(id) => self.sound.choose(id),
            Message::Show(list) => {
                self.now = Instant::now();
                self.unfold((self.open != Some(list)).then_some(list));
            }
            Message::Point(on) => {
                self.now = Instant::now();
                self.symbol.hover(on, self.now);
            }
            Message::Hold => {
                self.now = Instant::now();
                self.symbol.press(true, self.now);
            }
            Message::Release if self.symbol.pressed => {
                self.now = Instant::now();
                self.symbol.press(false, self.now);
                self.edit(!self.editing);
            }
            Message::Edit => self.edit(true),
            Message::Frame => self.now = Instant::now(),
            Message::Move(cell) => {
                self.hidden.toggle(cell);
                if let Err(why) = self.hidden.write() {
                    eprintln!("The menu's layout wasn't saved: {why}");
                }
            }
            Message::Setting(watch::Part::Look) => {
                self.dark = DARK_MODE.read();
                self.look = themes::look(self.dark);
            }
            Message::Setting(watch::Part::Quiet) => self.do_not_disturb = DO_NOT_DISTURB.read(),
            Message::News(part) => return self.read_system(part),
            Message::System(only, changes, system) => {
                for part in Part::ALL {
                    let is_read = only.is_none_or(|only| only == part);
                    if is_read && changes == self.count(part) {
                        self.system.take(part, &system);
                    }
                }
                self.show_vpns();
            }
            Message::Change(change) => {
                let parts = change.parts();
                self.count_changes(parts);
                self.system.expect(&change);
                self.show_vpns();
                return Task::perform(system::change(change), |()| Message::Changed(parts));
            }
            Message::Changed(parts) => {
                self.count_changes(parts);
                // It may not have worked, which nobody else tells
                return Task::batch(parts.iter().map(|part| self.read_system(*part)));
            }
            Message::DarkMode => {
                flip(DARK_MODE, &mut self.dark);
                self.look = themes::look(self.dark);
            }
            Message::DoNotDisturb => flip(DO_NOT_DISTURB, &mut self.do_not_disturb),
            Message::Open(command) => {
                if let Err(why) = Command::new(command[0]).args(&command[1..]).spawn() {
                    eprintln!("{} didn't start: {why}", command[0]);
                }
                return Task::done(Message::Close);
            }
            Message::Settings(arguments) => {
                if let Err(why) = open_settings(&arguments) {
                    eprintln!("The settings didn't open: {why}");
                }
                return Task::done(Message::Close);
            }
            Message::Release | Message::Setting(_) => {}
        }
        Task::none()
    }

    fn count_changes(&mut self, parts: &[Part]) {
        for part in parts {
            *self.changes.entry(*part).or_default() += 1;
        }
    }

    /// Lets rows for new VPNs slide in, and those of others out.
    fn show_vpns(&mut self) {
        self.now = Instant::now();
        let on = &self.system.vpns;
        self.vpns
            .retain(|(vpn, shown)| on.contains(vpn) || shown.is_moving(self.now));
        for (vpn, shown) in &mut self.vpns {
            shown.go(if on.contains(vpn) { 1.0 } else { 0.0 }, self.now);
        }
        for vpn in on {
            if self.vpns.iter().all(|(known, _)| known != vpn) {
                let mut shown = Spring::fold(0.0);
                shown.go(1.0, self.now);
                self.vpns.push((vpn.clone(), shown));
            }
        }
    }

    /// Lets a list slide open, and all others fold away.
    fn unfold(&mut self, list: Option<List>) {
        self.open = list;
        let now = self.now;
        self.folds
            .retain(|(known, shown)| list == Some(*known) || shown.at(now) > 0.0);
        if let Some(list) = list
            && self.folds.iter().all(|(known, _)| *known != list)
        {
            self.folds.push((list, Spring::fold(0.0)));
        }
        for (known, shown) in &mut self.folds {
            shown.go(f32::from(u8::from(list == Some(*known))), now);
        }
    }

    fn edit(&mut self, on: bool) {
        self.now = Instant::now();
        self.symbol.edit(on, self.now);
        self.editing = on;
        self.spare_shown.go(f32::from(u8::from(on)), self.now);
        self.unfold(None);
    }

    pub fn is_moving(&self) -> bool {
        // Asks about the moment on screen, so the end of a movement gets drawn too
        let vpns = self.vpns.iter().map(|(_, shown)| shown);
        let folds = self.folds.iter().map(|(_, shown)| shown);
        self.symbol.is_moving(self.now)
            || vpns
                .chain(folds)
                .chain([&self.spare_shown])
                .any(|shown| shown.is_moving(self.now))
    }

    /// How far this list is open. None if it is closed.
    fn progress(&self, list: List) -> Option<f32> {
        let (_, shown) = self.folds.iter().find(|(known, _)| *known == list)?;
        let shown = shown.at(self.now);
        (self.open == Some(list) || shown > 0.0).then_some(shown.clamp(0.0, 1.0))
    }

    /// All of it, without a surface behind it. Width matches [`width`].
    pub fn view(&self, kit: Colors) -> Element<'_, Message> {
        let m = Metrics::of(kit.density());
        let mut sections: Vec<Element<Message>> = Vec::new();

        // 1. Top utility row: Edit on the left, Settings / Lock / Power on the right
        sections.push(self.top_row(kit, m));

        // 2. Partition available cells into connectivity capsules, Soft Stadium toggles, and spare
        let available = Cell::ALL.into_iter().filter(|cell| self.has(*cell));
        let (hidden, shown): (Vec<_>, Vec<_>) =
            available.partition(|cell| self.hidden.contains(*cell));
        let (connectivity, toggles): (Vec<_>, Vec<_>) =
            shown.into_iter().partition(|cell| cell.is_connectivity());

        // Connectivity capsules + inline drawers + active VPNs
        if !connectivity.is_empty() || !self.vpns.is_empty() {
            let mut block = column![].spacing(m.grid_gap);
            if !connectivity.is_empty() {
                let capsules = connectivity.iter().map(|cell| self.capsule(kit, m, *cell));
                block = block.push(row(capsules).spacing(m.grid_gap));
                for list in [List::Wifi, List::Bluetooth] {
                    if let Some(progress) = self.progress(list)
                        && let Some(drawer) = self.list(kit, list, Some(progress))
                    {
                        block = block.push(drawer);
                    }
                }
            }
            for (vpn, shown) in &self.vpns {
                let off = Message::Change(Change::VpnOff(vpn.active.clone()));
                block = block.push(kit.vpn(&vpn.name, off, shown.at(self.now)));
            }
            sections.push(block.into());
        }

        // 3. 4-Up Soft Stadium morph toggles + right-click drawers
        if !toggles.is_empty() {
            let mut block = column![].spacing(m.grid_gap);
            for chunk in toggles.chunks(4) {
                let items = chunk.iter().map(|cell| self.stadium(kit, m, *cell));
                block = block.push(row(items).spacing(m.grid_gap));
            }
            for list in [List::Microphones, List::KeyboardLight] {
                if let Some(progress) = self.progress(list)
                    && let Some(drawer) = self.list(kit, list, Some(progress))
                {
                    block = block.push(drawer);
                }
            }
            sections.push(block.into());
        }

        // 4. Sliding spare tray during Edit mode
        let spare_shown = self.spare_shown.at(self.now).clamp(0.0, 1.0);
        if (self.editing || spare_shown > 0.0) && !hidden.is_empty() {
            let spare = hidden
                .into_iter()
                .map(|cell| (self.spare_icon(cell), cell.label(), Message::Move(cell)));
            let tray = Slide::new(kit.tray(spare), spare_shown, kit.glass_surface());
            sections.push(tray.in_menu().into());
        }

        // 5. Bluecosm dotted sliders & dotted power mode steps
        if let Some(lines) = self.lines(kit, m) {
            sections.push(lines);
        }

        let content = container(column(sections).spacing(m.sec_gap))
            .padding(m.pad)
            .width(Length::Fill);
        kit.scroll(content)
    }

    /// Top utility row: Edit on the left, Settings / Lock / Power on the right.
    fn top_row(&self, kit: Colors, m: Metrics) -> Element<'_, Message> {
        let edit_color = if self.editing {
            kit.accent_color()
        } else if self.symbol.hovered || self.symbol.pressed {
            kit.text()
        } else {
            kit.quiet_color()
        };
        let drawing = self
            .symbol
            .draw(self.now, edit_color, kit.dots_color(), !self.editing);
        let glyph = svg(svg::Handle::from_memory(drawing.into_bytes()))
            .width(15.0)
            .height(15.0);
        let label = if self.editing {
            crate::fl!("common-done")
        } else {
            crate::fl!("common-quick-edit-short")
        };
        let bg = if self.symbol.pressed {
            Some(kit.control_color())
        } else if self.symbol.hovered || self.editing {
            Some(kit.hover_color())
        } else {
            None
        };
        let edit_btn = container(
            row![glyph, kit.words(label, 12.0, edit_color)]
                .spacing(6)
                .align_y(Alignment::Center),
        )
        .height(m.util_btn)
        .padding([0, 8])
        .align_y(Alignment::Center)
        .style(move |_: &Theme| container::Style {
            background: bg.map(Background::Color),
            border: border::rounded(8.0),
            ..container::Style::default()
        });
        let edit = mouse_area(edit_btn)
            .on_enter(Message::Point(true))
            .on_exit(Message::Point(false))
            .on_press(Message::Hold)
            .on_release(Message::Release)
            .interaction(iced::mouse::Interaction::Pointer);

        let util = |icon: Icon, name: String, danger: bool, press: Message| {
            let fg = if danger {
                kit.danger_color()
            } else {
                kit.quiet_color()
            };
            let hover_bg = if danger {
                kit.danger_tint_color()
            } else {
                kit.hover_color()
            };
            let btn = button(container(kit.sized(icon, fg, 15.0)).center(Length::Fill))
                .on_press(press)
                .padding(0)
                .width(m.util_btn)
                .height(m.util_btn)
                .style(move |_: &Theme, status| button::Style {
                    background: match status {
                        button::Status::Hovered => Some(Background::Color(hover_bg)),
                        button::Status::Pressed => Some(Background::Color(if danger {
                            kit.danger_tint_color()
                        } else {
                            kit.line_color()
                        })),
                        _ => None,
                    },
                    border: border::rounded(m.util_btn / 2.0),
                    text_color: fg,
                    ..button::Style::default()
                });
            kit.named(btn, name, tooltip::Position::Bottom)
        };

        let right = row![
            util(
                Icon::Settings,
                crate::fl!("common-settings"),
                false,
                Message::Settings(Vec::new()),
            ),
            util(
                Icon::Lock,
                crate::fl!("common-lock"),
                false,
                Message::Open(&["loginctl", "lock-session"]),
            ),
            util(
                Icon::Power,
                crate::fl!("common-shut-down"),
                true,
                Message::Open(&["cosmic-osd", "shutdown"]),
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        row![edit, space().width(Length::Fill), right]
            .align_y(Alignment::Center)
            .into()
    }

    /// Volume, brightness and power mode. None if this computer has none of them.
    fn lines(&self, kit: Colors, m: Metrics) -> Option<Element<'_, Message>> {
        let mut lines: Vec<Element<Message>> = Vec::new();
        if let Some(volume) = self.sound.volume() {
            let muted = self.sound.muted(Direction::Output) == Some(true);
            let speaker = Icon::of_volume(volume, muted);
            let open = self.progress(List::Outputs);
            let is_open = self.open == Some(List::Outputs);
            lines.push(self.slider_row(
                kit,
                speaker,
                muted,
                Some(Message::Mute(Direction::Output)),
                kit.slider(volume, 100, !muted, Message::Volume),
                if muted { 0 } else { volume },
                Some((is_open, Message::Show(List::Outputs))),
            ));
            if let Some(progress) = open {
                let devices = self.sound_devices(kit, Direction::Output, Some(progress));
                lines.push(devices);
            }
        }
        if let Some(brightness) = self.system.brightness {
            let slider = kit.slider(brightness, 100, true, |percent| {
                Message::Change(Change::Brightness(percent))
            });
            lines.push(self.slider_row(
                kit,
                Icon::Brightness,
                false,
                None,
                slider,
                brightness,
                None,
            ));
        }
        if let Some(power) = &self.system.power
            && power.modes.len() > 1
        {
            let steps = power.modes.iter().map(|mode| {
                let choose = Message::Change(Change::PowerMode(*mode));
                kit.step(mode_name(*mode), *mode == power.mode, choose)
            });
            let icon = container(kit.sized(Icon::PowerMode, kit.quiet_color(), 15.0))
                .center_x(26)
                .center_y(26);
            let steps = row(steps).spacing(10).width(Length::Fill);
            lines.push(
                container(row![icon, steps].spacing(10).align_y(Alignment::Center))
                    .padding(iced::padding::top(2))
                    .into(),
            );
        }
        (!lines.is_empty()).then(|| column(lines).spacing(m.slider_gap).into())
    }

    #[allow(clippy::too_many_arguments)]
    fn slider_row<'a>(
        &self,
        kit: Colors,
        icon: Icon,
        alert: bool,
        on_icon: Option<Message>,
        slider: Element<'a, Message>,
        amount: u32,
        drawer: Option<(bool, Message)>,
    ) -> Element<'a, Message> {
        let icon_color = if alert {
            kit.danger_color()
        } else {
            kit.text()
        };
        let start: Element<'a, Message> = match on_icon {
            Some(message) => {
                button(container(kit.sized(icon, icon_color, 16.0)).center(Length::Fill))
                    .on_press(message)
                    .padding(0)
                    .width(26)
                    .height(26)
                    .style(move |_: &Theme, status| button::Style {
                        background: match status {
                            button::Status::Hovered => Some(Background::Color(kit.hover_color())),
                            button::Status::Pressed => Some(Background::Color(kit.line_color())),
                            _ => None,
                        },
                        border: border::rounded(13.0),
                        text_color: icon_color,
                        ..button::Style::default()
                    })
                    .into()
            }
            None => container(kit.sized(icon, icon_color, 16.0))
                .center(26)
                .into(),
        };

        let end: Element<'a, Message> = match drawer {
            Some((is_open, open_msg)) => {
                let tint = if is_open {
                    kit.accent_color()
                } else {
                    kit.quiet_color()
                };
                let chevron = if is_open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                };
                let inner = row![
                    kit.words(amount.to_string(), 11.5, tint),
                    kit.sized(chevron, tint, 12.0),
                ]
                .spacing(2)
                .align_y(Alignment::Center);
                button(
                    container(inner)
                        .align_right(Length::Fill)
                        .align_y(Alignment::Center),
                )
                .on_press(open_msg)
                .padding([0, 4])
                .width(42)
                .height(24)
                .style(move |_: &Theme, status| button::Style {
                    background: match status {
                        button::Status::Hovered => Some(Background::Color(kit.hover_color())),
                        button::Status::Pressed => Some(Background::Color(kit.line_color())),
                        _ => None,
                    },
                    border: border::rounded(6.0),
                    text_color: tint,
                    ..button::Style::default()
                })
                .into()
            }
            None => container(kit.words(amount.to_string(), 11.5, kit.quiet_color()))
                .align_right(42)
                .align_y(Alignment::Center)
                .padding(iced::padding::right(4))
                .into(),
        };

        row![start, container(slider).width(Length::Fill), end]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
    }

    /// Whether this computer has the setting
    fn has(&self, cell: Cell) -> bool {
        match cell {
            Cell::Wifi => self.system.wifi.is_some(),
            Cell::Bluetooth => self
                .system
                .bluetooth
                .as_ref()
                .is_some_and(|bluetooth| !bluetooth.adapters.is_empty()),
            Cell::Keyboard => self.system.keyboard.is_some(),
            Cell::Microphone => self.sound.muted(Direction::Input).is_some(),
            Cell::Airplane => self.system.airplane().is_some(),
            Cell::Quiet | Cell::DarkMode | Cell::Screenshot => true,
        }
    }

    fn spare_icon(&self, cell: Cell) -> Icon {
        match cell {
            Cell::Wifi => Icon::Wifi,
            Cell::Bluetooth => Icon::Bluetooth,
            Cell::Keyboard => Icon::KeyboardLight,
            Cell::Microphone => Icon::Microphone,
            Cell::Quiet => Icon::DoNotDisturb,
            Cell::DarkMode => Icon::Dark,
            Cell::Airplane => Icon::Airplane,
            Cell::Screenshot => Icon::Screenshot,
        }
    }

    /// Single-line split connectivity capsule for Wi-Fi or Bluetooth.
    fn capsule(&self, kit: Colors, m: Metrics, cell: Cell) -> Element<'_, Message> {
        let (icon, is_on, label, switch, list) = match cell {
            Cell::Wifi => {
                let wifi = self.system.wifi.as_ref();
                let on = wifi.is_some_and(|wifi| wifi.on);
                let connected = wifi
                    .filter(|_| on)
                    .and_then(|wifi| wifi.connected.as_deref());
                let label = if self.editing {
                    cell.label()
                } else {
                    connected.map_or_else(|| cell.label(), str::to_owned)
                };
                let icon = if on {
                    wifi.map_or(Icon::Wifi, Wifi::icon)
                } else {
                    Icon::WifiOff
                };
                (
                    icon,
                    on,
                    label,
                    Message::Change(Change::Wifi(!on)),
                    List::Wifi,
                )
            }
            Cell::Bluetooth => {
                let bt = self.system.bluetooth.as_ref();
                let on = bt.is_some_and(Bluetooth::is_on);
                let device = bt
                    .filter(|_| on)
                    .and_then(|it| it.paired().find(|device| device.connected));
                let label = if self.editing {
                    cell.label()
                } else {
                    device.map_or_else(|| cell.label(), |d| d.name.clone())
                };
                let icon = if !on {
                    Icon::BluetoothOff
                } else if device.is_some() {
                    Icon::BluetoothConnected
                } else {
                    Icon::Bluetooth
                };
                (
                    icon,
                    on,
                    label,
                    Message::Change(Change::Bluetooth(!on)),
                    List::Bluetooth,
                )
            }
            _ => unreachable!("only connectivity cells use Capsule"),
        };

        Capsule {
            kit,
            icon,
            is_on,
            label,
            is_open: !self.editing && self.open == Some(list),
            height: m.conn_h,
            switch: if self.editing {
                Message::Move(cell)
            } else {
                switch
            },
            open: (!self.editing).then_some(Message::Show(list)),
            removes: self.editing,
        }
        .into()
    }

    /// Soft Stadium (~1.4:1) morphing quick toggle.
    fn stadium(&self, kit: Colors, m: Metrics, cell: Cell) -> Element<'_, Message> {
        let (icon, is_on, use_accent, label, press, secondary) = match cell {
            Cell::Quiet => {
                let on = self.do_not_disturb;
                (
                    if on { Icon::DoNotDisturb } else { Icon::Bell },
                    on,
                    true,
                    crate::fl!("common-quick-quiet-short"),
                    Message::DoNotDisturb,
                    None,
                )
            }
            Cell::DarkMode => (
                if self.dark {
                    Icon::Dark
                } else {
                    Icon::Brightness
                },
                self.dark,
                false,
                if self.dark {
                    crate::fl!("common-quick-dark-short")
                } else {
                    crate::fl!("common-quick-light-short")
                },
                Message::DarkMode,
                None,
            ),
            Cell::Microphone => {
                let muted = self.sound.muted(Direction::Input) == Some(true);
                (
                    if muted {
                        Icon::MicrophoneOff
                    } else {
                        Icon::Microphone
                    },
                    muted,
                    true,
                    if muted {
                        crate::fl!("common-muted")
                    } else {
                        crate::fl!("common-quick-mic-short")
                    },
                    Message::Mute(Direction::Input),
                    Some(Message::Show(List::Microphones)),
                )
            }
            Cell::Keyboard => {
                let light = self.system.keyboard;
                let on = light.is_some_and(|l| l.level > 0);
                let label = light
                    .filter(|_| on)
                    .and_then(|l| {
                        l.choices()
                            .into_iter()
                            .find(|(_, level)| *level == l.nearest())
                            .map(|(name, _)| kbd_step_label(name))
                    })
                    .unwrap_or_else(|| crate::fl!("common-quick-kbd-short"));
                let next_level = light.map_or(0, |l| {
                    let choices = l.choices();
                    let nearest = l.nearest();
                    choices
                        .iter()
                        .position(|(_, level)| *level == nearest)
                        .map_or(0, |idx| choices[(idx + 1) % choices.len()].1)
                });
                (
                    if on {
                        Icon::KeyboardLight
                    } else {
                        Icon::KeyboardLightOff
                    },
                    on,
                    false,
                    label,
                    Message::Change(Change::KeyboardLight(next_level)),
                    Some(Message::Show(List::KeyboardLight)),
                )
            }
            Cell::Airplane => {
                let on = self.system.airplane() == Some(true);
                (
                    if on {
                        Icon::Airplane
                    } else {
                        Icon::AirplaneOff
                    },
                    on,
                    true,
                    crate::fl!("common-quick-airplane-short"),
                    Message::Change(Change::Airplane(!on)),
                    None,
                )
            }
            Cell::Screenshot => (
                Icon::Screenshot,
                false,
                false,
                crate::fl!("common-quick-screenshot"),
                SCREENSHOT,
                None,
            ),
            Cell::Wifi | Cell::Bluetooth => unreachable!("connectivity cells use Capsule"),
        };

        Stadium {
            kit,
            icon,
            is_on,
            use_accent,
            width: m.stadium_w,
            height: m.stadium_h,
            icon_size: m.stadium_icon,
            active_radius: STADIUM_ACTIVE_RADIUS,
            label: Some(label),
            press: if self.editing {
                Message::Move(cell)
            } else {
                press
            },
            secondary: (!self.editing).then_some(secondary).flatten(),
            removes: self.editing,
        }
        .into()
    }

    /// One of its lists, for an applet that has only that
    pub fn only(&self, kit: Colors, list: List) -> Option<Element<'_, Message>> {
        self.list(kit, list, None)
    }

    fn list(&self, kit: Colors, list: List, progress: Option<f32>) -> Option<Element<'_, Message>> {
        // Rows that slide open lie on a surface of their own
        let rows_kit = progress.map_or(kit, |_| kit.inset());
        match list {
            List::Outputs => Some(self.sound_devices(kit, Direction::Output, progress)),
            List::Microphones => Some(self.sound_devices(kit, Direction::Input, progress)),
            List::Wifi => Some(networks(kit, self.system.wifi.as_ref()?, progress)),
            List::Bluetooth => {
                let bluetooth = self.system.bluetooth.as_ref()?;
                Some(bluetooth_devices(kit, bluetooth, progress))
            }
            List::KeyboardLight => {
                let light = self.system.keyboard?;
                let rows = light.choices().into_iter().map(|(name, level)| {
                    let choose = Message::Change(Change::KeyboardLight(level));
                    rows_kit.choice(
                        &kbd_step_label(name),
                        level == light.nearest(),
                        End::Empty,
                        choose,
                    )
                });
                let settings = Message::Open(&["cosmic-settings", "keyboard"]);
                Some(kit.list(
                    rows.collect(),
                    crate::fl!("common-quick-kbd-settings"),
                    settings,
                    progress,
                ))
            }
        }
    }

    fn sound_devices(
        &self,
        kit: Colors,
        direction: Direction,
        progress: Option<f32>,
    ) -> Element<'_, Message> {
        let devices = self.sound.devices(direction).into_iter();
        let rows_kit = progress.map_or(kit, |_| kit.inset());
        let rows = devices.map(|(id, name, chosen)| {
            rows_kit.choice(&name, chosen, End::Empty, Message::Device(id))
        });
        let settings = Message::Settings(vec!["sound".to_owned()]);
        kit.list(
            rows.collect(),
            crate::fl!("common-quick-sound-settings"),
            settings,
            progress,
        )
    }
}

fn networks(kit: Colors, wifi: &Wifi, progress: Option<f32>) -> Element<'_, Message> {
    let rows_kit = progress.map_or(kit, |_| kit.inset());
    let settings = |network: Option<&str>| {
        let arguments = ["wifi"].into_iter().chain(network);
        Message::Settings(arguments.map(str::to_owned).collect())
    };
    let mut networks = wifi
        .networks
        .iter()
        .filter(|network| network.is_in_range())
        .peekable();
    let rows = if !wifi.on {
        let turn_on = Message::Change(Change::Wifi(true));
        vec![rows_kit.choice(
            &crate::fl!("common-quick-turn-on-wifi"),
            false,
            End::Empty,
            turn_on,
        )]
    } else if networks.peek().is_none() {
        vec![rows_kit.note(crate::fl!("common-quick-looking-networks"))]
    } else {
        let networks = networks.take(MOST).map(|network| {
            let join = Message::Change(Change::Network(network.clone()));
            let (end, message) = if network.connected {
                (End::Action(crate::fl!("common-disconnect")), join)
            } else if network.needs_password() {
                // The settings ask for the password
                (End::Locked, settings(Some(&network.name)))
            } else {
                (End::Empty, join)
            };
            rows_kit.choice(&network.name, network.connected, end, message)
        });
        networks.collect()
    };
    kit.list(
        rows,
        crate::fl!("common-quick-wifi-settings"),
        settings(None),
        progress,
    )
}

fn bluetooth_devices(
    kit: Colors,
    bluetooth: &Bluetooth,
    progress: Option<f32>,
) -> Element<'_, Message> {
    let rows_kit = progress.map_or(kit, |_| kit.inset());
    let rows = if !bluetooth.is_on() {
        let turn_on = Message::Change(Change::Bluetooth(true));
        vec![rows_kit.choice(
            &crate::fl!("common-quick-turn-on-bt"),
            false,
            End::Empty,
            turn_on,
        )]
    } else if bluetooth.paired().next().is_none() {
        vec![rows_kit.note(crate::fl!("common-quick-no-paired-bt"))]
    } else {
        let devices = bluetooth.paired().take(MOST).map(|device| {
            let connect = Message::Change(Change::Device(device.clone()));
            let end = if device.connected {
                End::Action(crate::fl!("common-disconnect"))
            } else {
                End::Empty
            };
            rows_kit.choice(&device.name, device.connected, end, connect)
        });
        devices.collect()
    };
    let settings = Message::Settings(vec!["bluetooth".to_owned()]);
    kit.list(
        rows,
        crate::fl!("common-quick-bt-settings"),
        settings,
        progress,
    )
}

fn kbd_step_label(name: &str) -> String {
    match name {
        "Off" => crate::fl!("common-off"),
        "On" => crate::fl!("common-on"),
        "Low" => crate::fl!("common-quick-kbd-low"),
        "Medium" => crate::fl!("common-quick-kbd-medium"),
        "High" => crate::fl!("common-quick-kbd-high"),
        other => other.to_owned(),
    }
}

fn mode_name(mode: Mode) -> String {
    match mode {
        Mode::Saver => crate::fl!("common-quick-mode-saver"),
        Mode::Balanced => crate::fl!("common-quick-mode-balanced"),
        Mode::Performance => crate::fl!("common-quick-mode-fast"),
    }
}

fn flip(setting: Setting<bool>, on: &mut bool) {
    match setting.write(!*on) {
        Ok(()) => *on = !*on,
        Err(why) => eprintln!("{setting:?} wasn't saved: {why}"),
    }
}

/// Opens Bluecosm's settings, or those of COSMIC where Bluecosm's aren't installed.
pub fn open_settings(arguments: &[String]) -> io::Result<Child> {
    const SETTINGS: &str = "bluecosm-settings";
    // Next to this program first, so that a version that isn't installed opens its own
    let beside = env::current_exe()?.with_file_name(SETTINGS);
    let start = |program: &std::path::Path| Command::new(program).args(arguments).spawn();
    start(&beside)
        .or_else(|_| start(SETTINGS.as_ref()))
        .or_else(|_| {
            let page = arguments.first().map(|page| match page.as_str() {
                "wifi" => "wireless",
                page => page,
            });
            Command::new("cosmic-settings").args(page).spawn()
        })
}
