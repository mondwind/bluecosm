//! The quick menu, for the settings you change most. The panel shows it, and so does a program of its
//! own where the panel doesn't run.

mod layout;

use std::{
    collections::HashMap,
    env, io,
    process::{Child, Command},
    time::Instant,
};

use crate::kit::{Colors, End, Icon, SymbolEvents};
use crate::motion::{Pull, Slide, Spring};
use crate::services::sound::{self, Direction, Sound};
use crate::themes;
use crate::widgets::symbol::Symbol;
use crate::widgets::tile::{self, Tile};
use bluecosm_core::config::{DARK_MODE, DO_NOT_DISTURB, Setting};
use bluecosm_core::hardware::bluetooth::Bluetooth;
use bluecosm_core::hardware::network::ActiveVpn;
use bluecosm_core::hardware::power::Mode;
use bluecosm_core::hardware::system::{self, Change, Details, Part, System};
use bluecosm_core::hardware::wifi::Wifi;
use bluecosm_core::watch;

use iced::{
    Element, Length, Subscription, Task, Theme,
    widget::{column, container, mouse_area, opaque, row, space, stack, tooltip},
    window,
};

use layout::{Cell, Hidden};

pub const WIDTH: f32 = 400.0;
/// The buttons beside the tiles
const BUTTON: f32 = 36.0;
/// Above and below everything
const PAD: f32 = 10.0;
/// Lists show this many networks or devices. The settings have the rest.
const MOST: usize = 6;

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
    /// Whether the short list under the menu symbol shows
    options: bool,
    options_shown: Spring,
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

/// What is on a tile
struct State {
    is_on: bool,
    /// What it shows now, and after a click
    icons: [Icon; 2],
    status: String,
    /// What a click does, in words
    result: String,
    switch: Message,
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
    /// The menu symbol: the pointer is on it, or holds it down, and lets go
    Point(bool),
    Hold,
    Release,
    CloseOptions,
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
            options: false,
            options_shown: Spring::new(0.0, Pull::firm(0.24)),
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
        self.options = false;
        self.options_shown.jump(0.0);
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
                if self.editing {
                    self.edit(false);
                } else {
                    self.show_options(true);
                    self.unfold(None);
                }
            }
            Message::CloseOptions => {
                self.now = Instant::now();
                self.show_options(false);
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

    fn show_options(&mut self, on: bool) {
        self.options = on;
        self.options_shown.go(f32::from(u8::from(on)), self.now);
    }

    fn edit(&mut self, on: bool) {
        self.now = Instant::now();
        self.symbol.edit(on, self.now);
        self.editing = on;
        self.spare_shown.go(f32::from(u8::from(on)), self.now);
        self.show_options(false);
        self.unfold(None);
    }

    pub fn is_moving(&self) -> bool {
        // Asks about the moment on screen, so the end of a movement gets drawn too
        let vpns = self.vpns.iter().map(|(_, shown)| shown);
        let folds = self.folds.iter().map(|(_, shown)| shown);
        let others = [&self.options_shown, &self.spare_shown];
        self.symbol.is_moving(self.now)
            || vpns
                .chain(folds)
                .chain(others)
                .any(|shown| shown.is_moving(self.now))
    }

    /// How far this list is open. None if it is closed.
    fn progress(&self, list: List) -> Option<f32> {
        let (_, shown) = self.folds.iter().find(|(known, _)| *known == list)?;
        let shown = shown.at(self.now);
        (self.open == Some(list) || shown > 0.0).then_some(shown.clamp(0.0, 1.0))
    }

    /// All of it, without a surface behind it. Such a list is `WIDTH` wide.
    pub fn view(&self, kit: Colors) -> Element<'_, Message> {
        let mut groups: Vec<Element<Message>> = Vec::new();

        let available = Cell::ALL.into_iter().filter(|cell| self.has(*cell));
        let (hidden, shown): (Vec<_>, Vec<_>) =
            available.partition(|cell| self.hidden.contains(*cell));
        if !shown.is_empty() {
            let tiles = shown.into_iter().map(|cell| self.tile(kit, cell));
            groups.push(kit.halves(tiles.collect()));
        }
        // They belong to the grid, so there is no line between them
        let vpns = self.vpns.iter().map(|(vpn, shown)| {
            let off = Message::Change(Change::VpnOff(vpn.active.clone()));
            kit.vpn(&vpn.name, off, shown.at(self.now))
        });
        if let Some(grid) = groups.pop() {
            groups.push(column![grid].extend(vpns).into());
        } else if !self.vpns.is_empty() {
            groups.push(column(vpns).into());
        }
        let spare_shown = self.spare_shown.at(self.now).clamp(0.0, 1.0);
        let mut spare_tray: Option<Element<Message>> = None;
        if (self.editing || spare_shown > 0.0) && !hidden.is_empty() {
            let spare = hidden.into_iter().map(|cell| {
                // The icon that it has while it is on
                let state = self.tile_state(cell);
                let icon = state.icons[usize::from(!state.is_on)];
                (icon, cell.label(), Message::Move(cell))
            });
            let tray = column![kit.separator(), kit.tray(spare)];
            let tray = Slide::new(tray, spare_shown, kit.glass_surface());
            spare_tray = Some(tray.in_menu().into());
        }
        groups.extend(self.lines(kit));

        // The tiles come first, beside the buttons, which stay where they are when a list opens
        let mut groups = groups.into_iter();
        let tiles = container(groups.next())
            .width(Length::Fill)
            .padding(iced::padding::left(14).right(10));
        let line = container(space().width(1).height(Length::Fill))
            .style(move |_: &Theme| container::Style::default().background(kit.line));
        let mut content = column![row![tiles, line, self.buttons(kit)].height(Length::Shrink)];
        content = content.push(spare_tray);
        for group in groups {
            content = content.push(kit.separator()).push(group);
        }
        let content = kit.scroll(content);
        let mut menu = stack![
            container(content)
                .padding(iced::padding::vertical(PAD))
                .width(Length::Fill)
        ];
        let options_shown = self.options_shown.at(self.now).clamp(0.0, 1.0);
        if self.options || options_shown > 0.0 {
            let rows = [
                (
                    Icon::Settings,
                    crate::fl!("common-quick-edit"),
                    Message::Edit,
                ),
                (
                    Icon::Screenshot,
                    crate::fl!("common-quick-take-screenshot"),
                    SCREENSHOT,
                ),
            ];
            let options = kit.popover(rows, options_shown);
            let behind = mouse_area(space().width(Length::Fill).height(Length::Fill))
                .on_press(Message::CloseOptions);
            // Beside the symbol, which is the third button
            let place = iced::padding::right(48).top(PAD + 2.0 * BUTTON);
            menu = menu.push(self.options.then(|| opaque(behind))).push(
                container(opaque(options))
                    .padding(place)
                    .align_x(iced::Right)
                    .width(Length::Fill),
            );
        }
        menu.into()
    }

    /// What is beside the tiles: power, lock, the menu symbol and the settings
    fn buttons(&self, kit: Colors) -> Element<'_, Message> {
        let events = SymbolEvents {
            enter: Message::Point(true),
            exit: Message::Point(false),
            press: Message::Hold,
            release: Message::Release,
        };
        let state = (self.options, self.editing);
        let named = |icon, name, press| {
            kit.named(kit.icon_button(icon, press), name, tooltip::Position::Left)
        };
        column![
            named(
                Icon::Power,
                crate::fl!("common-shut-down"),
                Message::Open(&["cosmic-osd", "shutdown"])
            ),
            named(
                Icon::Lock,
                crate::fl!("common-lock"),
                Message::Open(&["loginctl", "lock-session"])
            ),
            kit.symbol(&self.symbol, self.now, state, events),
            named(
                Icon::Settings,
                crate::fl!("common-settings"),
                Message::Settings(Vec::new())
            ),
        ]
        .padding([0, 6])
        .into()
    }

    /// Volume, brightness and power mode. None if this computer has none of them.
    fn lines(&self, kit: Colors) -> Option<Element<'_, Message>> {
        let mut lines: Vec<Element<Message>> = Vec::new();
        if let Some(volume) = self.sound.volume() {
            let muted = self.sound.muted(Direction::Output) == Some(true);
            let speaker = Icon::of_volume(volume, muted);
            let open = self.progress(List::Outputs);
            lines.push(kit.line(
                speaker,
                Some(Message::Mute(Direction::Output)),
                kit.slider(volume, 100, !muted, Message::Volume),
                Some((volume, Some(Message::Show(List::Outputs)))),
            ));
            if let Some(progress) = open {
                let devices = self.sound_devices(kit, Direction::Output, open);
                lines.push(
                    container(devices)
                        .padding(iced::padding::horizontal(14).bottom(6.0 * progress))
                        .into(),
                );
            }
        }
        if let Some(brightness) = self.system.brightness {
            let slider = kit.slider(brightness, 100, true, |percent| {
                Message::Change(Change::Brightness(percent))
            });
            lines.push(kit.line(Icon::Brightness, None, slider, Some((brightness, None))));
        }
        if let Some(power) = &self.system.power
            && power.modes.len() > 1
        {
            let steps = power.modes.iter().map(|mode| {
                let choose = Message::Change(Change::PowerMode(*mode));
                kit.step(mode_name(*mode), *mode == power.mode, choose)
            });
            let steps = row(steps).spacing(4).into();
            lines.push(kit.line(Icon::PowerMode, None, steps, None));
        }
        (!lines.is_empty()).then(|| column(lines).into())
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

    /// What is on the tile of a setting
    fn tile_state(&self, cell: Cell) -> State {
        // The icon that shows it is on, and the one for off
        let state = |on: bool,
                     [lit, unlit]: [Icon; 2],
                     status: String,
                     [off, turn_on]: [String; 2],
                     switch: Message| State {
            is_on: on,
            icons: if on { [lit, unlit] } else { [unlit, lit] },
            status,
            result: if on { off } else { turn_on },
            switch,
        };
        match cell {
            Cell::Wifi => {
                let wifi = self.system.wifi.as_ref();
                let on = wifi.is_some_and(|wifi| wifi.on);
                let network = wifi.and_then(|wifi| wifi.connected.as_deref());
                let status = if on {
                    network.map_or_else(|| crate::fl!("common-not-connected"), str::to_owned)
                } else {
                    crate::fl!("common-off")
                };
                let icon = wifi.map_or(Icon::WifiOff, Wifi::icon);
                let icons = if on {
                    [icon, Icon::WifiOff]
                } else {
                    [Icon::Wifi, icon]
                };
                let switch = Message::Change(Change::Wifi(!on));
                state(
                    on,
                    icons,
                    status,
                    [
                        crate::fl!("common-go-offline"),
                        crate::fl!("common-turn-on"),
                    ],
                    switch,
                )
            }
            Cell::Bluetooth => {
                let bluetooth = self.system.bluetooth.as_ref();
                let on = bluetooth.is_some_and(Bluetooth::is_on);
                let device = bluetooth
                    .filter(|_| on)
                    .and_then(|it| it.paired().find(|device| device.connected));
                let status = match device {
                    Some(device) => device.name.clone(),
                    None if on => crate::fl!("common-not-connected"),
                    None => crate::fl!("common-off"),
                };
                let lit = if device.is_some() {
                    Icon::BluetoothConnected
                } else {
                    Icon::Bluetooth
                };
                let icons = [lit, Icon::BluetoothOff];
                let switch = Message::Change(Change::Bluetooth(!on));
                state(
                    on,
                    icons,
                    status,
                    [crate::fl!("common-turn-off"), crate::fl!("common-turn-on")],
                    switch,
                )
            }
            Cell::Keyboard => {
                let light = self.system.keyboard;
                let on = light.is_some_and(|light| light.level > 0);
                let status = light.and_then(|light| {
                    let mut choices = light.choices().into_iter();
                    choices.find(|(_, level)| *level == light.nearest())
                });
                let level = light.filter(|_| !on).map_or(0, |light| light.max);
                let icons = [Icon::KeyboardLight, Icon::KeyboardLightOff];
                let switch = Message::Change(Change::KeyboardLight(level));
                let status = status.map_or_else(
                    || crate::fl!("common-off"),
                    |(name, _)| kbd_step_label(name),
                );
                state(
                    on,
                    icons,
                    status,
                    [crate::fl!("common-turn-off"), crate::fl!("common-turn-on")],
                    switch,
                )
            }
            Cell::Microphone => {
                let on = self.sound.muted(Direction::Input) == Some(false);
                let icons = [Icon::Microphone, Icon::MicrophoneOff];
                let status = if on {
                    crate::fl!("common-on")
                } else {
                    crate::fl!("common-muted")
                };
                let switch = Message::Mute(Direction::Input);
                state(
                    on,
                    icons,
                    status,
                    [
                        crate::fl!("common-quick-mute"),
                        crate::fl!("common-quick-unmute"),
                    ],
                    switch,
                )
            }
            Cell::Quiet => {
                let on = self.do_not_disturb;
                let icons = [Icon::DoNotDisturb, Icon::Bell];
                let status = if on {
                    crate::fl!("common-quick-banners-wait")
                } else {
                    crate::fl!("common-off")
                };
                let results = [
                    crate::fl!("common-quick-banners-allow"),
                    crate::fl!("common-quick-banners-hold"),
                ];
                state(on, icons, status, results, Message::DoNotDisturb)
            }
            Cell::DarkMode => {
                let icons = [Icon::Dark, Icon::Brightness];
                let status = if self.dark {
                    crate::fl!("common-on")
                } else {
                    crate::fl!("common-off")
                };
                let results = [
                    crate::fl!("common-quick-turn-light"),
                    crate::fl!("common-quick-turn-dark"),
                ];
                state(self.dark, icons, status, results, Message::DarkMode)
            }
            Cell::Airplane => {
                let on = self.system.airplane() == Some(true);
                let icons = [Icon::Airplane, Icon::AirplaneOff];
                let status = if on {
                    crate::fl!("common-on")
                } else {
                    crate::fl!("common-off")
                };
                let switch = Message::Change(Change::Airplane(!on));
                state(
                    on,
                    icons,
                    status,
                    [
                        crate::fl!("common-go-online"),
                        crate::fl!("common-go-offline"),
                    ],
                    switch,
                )
            }
            Cell::Screenshot => {
                let icons = [Icon::Screenshot; 2];
                state(
                    false,
                    icons,
                    crate::fl!("common-quick-of-screen"),
                    [String::new(), crate::fl!("common-quick-take-one")],
                    SCREENSHOT,
                )
            }
        }
    }

    /// What the list of a setting has, in a few words. None if it has no list.
    fn list_of(&self, cell: Cell) -> Option<(List, String)> {
        Some(match cell {
            Cell::Wifi => {
                let networks = &self.system.wifi.as_ref()?.networks;
                let near = networks.iter().filter(|it| it.is_in_range()).count();
                // They are only asked for once the list is open
                let holds = if near == 0 {
                    crate::fl!("common-quick-networks")
                } else {
                    crate::fl!("common-quick-networks-count", count = near)
                };
                (List::Wifi, holds)
            }
            Cell::Bluetooth => {
                let devices = self.system.bluetooth.as_ref()?.paired().count();
                (
                    List::Bluetooth,
                    crate::fl!("common-quick-devices-count", count = devices),
                )
            }
            Cell::Keyboard => (List::KeyboardLight, crate::fl!("common-quick-brightness")),
            Cell::Microphone => {
                let inputs = self.sound.devices(Direction::Input).len();
                (
                    List::Microphones,
                    crate::fl!("common-quick-inputs-count", count = inputs),
                )
            }
            Cell::Quiet | Cell::DarkMode | Cell::Airplane | Cell::Screenshot => return None,
        })
    }

    /// The tile of a setting, and its list if that is open
    fn tile(
        &self,
        kit: Colors,
        cell: Cell,
    ) -> (Element<'_, Message>, Option<Element<'_, Message>>) {
        let state = self.tile_state(cell);
        let list = self.list_of(cell);
        let open = list.as_ref().and_then(|(list, _)| self.progress(*list));
        let content = list
            .as_ref()
            .zip(open)
            .and_then(|((list, _), progress)| self.list(kit, *list, Some(progress)));
        let mut tile = Tile {
            kit,
            icons: state.icons,
            is_on: state.is_on,
            name: cell.label(),
            status: state.status,
            result: state.result,
            switch: state.switch,
            list: list
                .filter(|_| !self.editing)
                .map(|(list, holds)| tile::List {
                    holds,
                    is_open: self.open == Some(list),
                    show: Message::Show(list),
                }),
            removes: self.editing,
        };
        if self.editing {
            tile.icons[1] = tile.icons[0];
            tile.result = crate::fl!("common-quick-take-out");
            tile.switch = Message::Move(cell);
        }
        (tile.into(), content)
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
