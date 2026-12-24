//! The quick menu, for the settings you change most. The panel shows it, and so does a program of its
//! own where the panel doesn't run.

mod layout;

use std::{
    collections::HashMap,
    env, io,
    process::{Child, Command},
    time::Instant,
};

use crate::{
    bluetooth::Bluetooth,
    config::{DARK_MODE, DO_NOT_DISTURB, Setting},
    kit::{Colors, Corner, End, Icon, SymbolEvents},
    motion::Motion,
    network::ActiveVpn,
    power::Mode,
    sound::{self, Direction, Sound},
    symbol::Symbol,
    system::{self, Change, Details, Part, System},
    themes, watch,
    wifi::Wifi,
};

use iced::{
    Element, Length, Subscription, Task,
    widget::{column, container, mouse_area, opaque, row, space, stack},
    window,
};

use layout::{Cell, Hidden};

pub const WIDTH: f32 = 360.0;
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
    /// How far the list has slid open
    slide: Motion,
    symbol: Symbol,
    /// Whether the short list under the menu symbol shows
    options: bool,
    /// The moment that movements are drawn for
    now: Instant,
    pub system: System,
    /// The rows of VPNs, which slide in and out
    vpns: Vec<(ActiveVpn, Motion)>,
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
            slide: Motion::new(0.0, 240),
            symbol: Symbol::default(),
            options: false,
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
            bluetooth.is_some_and(|bluetooth| !bluetooth.adapters.is_empty()),
            connected.map(|device| device.name.clone()),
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
        self.options = false;
        if self.editing {
            self.edit(false);
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Close => {}
            Message::Sound(update) => self.sound.apply(update),
            Message::Volume(volume) => self.sound.set_volume(volume),
            Message::Mute(direction) => self.sound.toggle_mute(direction),
            Message::Device(id) => self.sound.choose(id),
            Message::Show(list) => {
                self.open = (self.open != Some(list)).then_some(list);
                self.now = Instant::now();
                self.slide.restart(0.0, 1.0, self.now);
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
                    self.options = true;
                    self.open = None;
                }
            }
            Message::CloseOptions => self.options = false,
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
                let mut shown = Motion::new(0.0, 240);
                shown.go(1.0, self.now);
                self.vpns.push((vpn.clone(), shown));
            }
        }
    }

    fn edit(&mut self, on: bool) {
        self.now = Instant::now();
        self.symbol.edit(on, self.now);
        self.editing = on;
        self.options = false;
        self.open = None;
    }

    fn is_moving(&self) -> bool {
        // Asks about the moment on screen, so the end of a movement gets drawn too
        let mut vpns = self.vpns.iter();
        self.symbol.is_moving(self.now)
            || vpns.any(|(_, shown)| shown.is_moving(self.now))
            || (self.open.is_some() && self.slide.is_moving(self.now))
    }

    /// How far this list is open. None if it is closed.
    fn progress(&self, list: List) -> Option<f32> {
        (self.open == Some(list)).then(|| self.slide.at(self.now))
    }

    /// All of it, without a surface behind it. Such a list is `WIDTH` wide.
    pub fn view(&self, kit: Colors) -> Element<'_, Message> {
        let mut groups: Vec<Element<Message>> = Vec::new();

        let available = Cell::ALL.into_iter().filter(|cell| self.has(*cell));
        let (hidden, shown): (Vec<_>, Vec<_>) =
            available.partition(|cell| self.hidden.contains(*cell));
        if !shown.is_empty() {
            let cells = shown.into_iter().map(|cell| self.cell(kit, cell));
            groups.push(kit.grid(cells.collect()));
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
        if self.editing && !hidden.is_empty() {
            let spare = hidden.into_iter().map(|cell| {
                let (icon, _, _) = self.state(cell);
                (icon, cell.label(), Message::Move(cell))
            });
            groups.push(kit.tray(spare));
        }
        groups.extend(self.lines(kit));

        let mut content = column![];
        for group in groups {
            content = content.push(kit.separator()).push(group);
        }
        // The top row stays in reach when the rest has to scroll
        let content = column![self.header(kit), kit.scroll(content)];
        let mut menu = stack![container(content).padding([10, 0]).width(Length::Fill)];
        if self.options {
            let options = kit.popover([
                (Icon::Settings, "Add or remove settings", Message::Edit),
                (Icon::Screenshot, "Take a screenshot", SCREENSHOT),
            ]);
            let behind = mouse_area(space().width(Length::Fill).height(Length::Fill))
                .on_press(Message::CloseOptions);
            let place = iced::padding::left(10).top(50);
            menu = menu
                .push(opaque(behind))
                .push(container(opaque(options)).padding(place));
        }
        menu.into()
    }

    fn header(&self, kit: Colors) -> Element<'_, Message> {
        let events = SymbolEvents {
            enter: Message::Point(true),
            exit: Message::Point(false),
            press: Message::Hold,
            release: Message::Release,
        };
        let state = (self.options, self.editing);
        row![
            kit.symbol(&self.symbol, self.now, state, events),
            space().width(Length::Fill),
            kit.icon_button(Icon::Settings, Message::Settings(Vec::new())),
            kit.icon_button(Icon::Lock, Message::Open(&["loginctl", "lock-session"])),
            kit.icon_button(Icon::Power, Message::Open(&["cosmic-osd", "shutdown"])),
        ]
        .spacing(4)
        .padding([0, 10])
        .align_y(iced::Center)
        .into()
    }

    /// Volume, brightness and power mode. None if this computer has none of them.
    fn lines(&self, kit: Colors) -> Option<Element<'_, Message>> {
        let mut lines: Vec<Element<Message>> = Vec::new();
        let more = self.system.brightness.is_some() || self.system.power.is_some();
        if let Some(volume) = self.sound.volume() {
            let muted = self.sound.muted(Direction::Output) == Some(true);
            let speaker = if muted || volume == 0 {
                Icon::Muted
            } else {
                Icon::Volume
            };
            let open = self.progress(List::Outputs);
            lines.push(kit.line(
                speaker,
                Some(Message::Mute(Direction::Output)),
                kit.slider(volume, 100, !muted, Message::Volume),
                Some((open, Message::Show(List::Outputs))),
            ));
            if open.is_some() {
                lines.push(self.sound_devices(kit, Direction::Output, open));
                if more {
                    lines.push(kit.separator());
                }
            }
        }
        if let Some(brightness) = self.system.brightness {
            let slider = kit.slider(brightness, 100, true, |percent| {
                Message::Change(Change::Brightness(percent))
            });
            lines.push(kit.line(Icon::Brightness, None, slider, None));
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

    /// The icon of a setting, whether it is on, and what a click does
    fn state(&self, cell: Cell) -> (Icon, bool, Message) {
        match cell {
            Cell::Wifi => {
                let on = self.system.wifi.as_ref().is_some_and(|wifi| wifi.on);
                let switch = Message::Change(Change::Wifi(!on));
                (Icon::Wifi, on, switch)
            }
            Cell::Bluetooth => {
                let on = self.system.bluetooth.as_ref().is_some_and(Bluetooth::is_on);
                let switch = Message::Change(Change::Bluetooth(!on));
                (Icon::Bluetooth, on, switch)
            }
            Cell::Keyboard => {
                let light = self.system.keyboard;
                let on = light.is_some_and(|light| light.level > 0);
                let level = if on {
                    0
                } else {
                    light.map_or(0, |light| light.max)
                };
                let switch = Message::Change(Change::KeyboardLight(level));
                (Icon::Keyboard, on, switch)
            }
            Cell::Microphone => {
                let on = self.sound.muted(Direction::Input) == Some(false);
                let icon = if on {
                    Icon::Microphone
                } else {
                    Icon::MicrophoneOff
                };
                (icon, on, Message::Mute(Direction::Input))
            }
            Cell::Quiet => {
                let on = self.do_not_disturb;
                (Icon::DoNotDisturb, on, Message::DoNotDisturb)
            }
            Cell::DarkMode => (Icon::Dark, self.dark, Message::DarkMode),
            Cell::Airplane => {
                let on = self.system.airplane() == Some(true);
                let switch = Message::Change(Change::Airplane(!on));
                (Icon::Airplane, on, switch)
            }
            Cell::Screenshot => (Icon::Screenshot, false, SCREENSHOT),
        }
    }

    /// A setting in the grid, and its list if that is open
    fn cell(
        &self,
        kit: Colors,
        cell: Cell,
    ) -> (Element<'_, Message>, Option<Element<'_, Message>>) {
        let (icon, on, switch) = self.state(cell);
        let connected = |wifi: &Wifi| wifi.connected.clone().filter(|_| wifi.on);
        let network = (cell == Cell::Wifi)
            .then(|| self.system.wifi.as_ref().and_then(connected))
            .flatten();
        let name = network.as_deref().unwrap_or(cell.label());
        if self.editing {
            let remove = Message::Move(cell);
            return (kit.cell(icon, name, on, remove, Corner::Remove), None);
        }
        let list = match cell {
            Cell::Wifi => List::Wifi,
            Cell::Bluetooth => List::Bluetooth,
            Cell::Keyboard => List::KeyboardLight,
            Cell::Microphone => List::Microphones,
            _ => return (kit.cell(icon, name, on, switch, Corner::Empty), None),
        };
        let open = self.progress(list);
        let show = Message::Show(list);
        (
            kit.cell(icon, name, on, switch, Corner::List { open, show }),
            open.and_then(|progress| self.list(kit, list, Some(progress))),
        )
    }

    /// One of its lists, for an applet that has only that
    pub fn only(&self, kit: Colors, list: List) -> Option<Element<'_, Message>> {
        self.list(kit, list, None)
    }

    fn list(&self, kit: Colors, list: List, progress: Option<f32>) -> Option<Element<'_, Message>> {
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
                    kit.choice(name, level == light.nearest(), End::Empty, choose)
                });
                let settings = Message::Open(&["cosmic-settings", "keyboard"]);
                Some(kit.list(rows.collect(), "Keyboard settings", settings, progress))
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
        let rows = devices
            .map(|(id, name, chosen)| kit.choice(&name, chosen, End::Empty, Message::Device(id)));
        let settings = Message::Settings(vec!["sound".to_owned()]);
        kit.list(rows.collect(), "Sound settings", settings, progress)
    }
}

fn networks(kit: Colors, wifi: &Wifi, progress: Option<f32>) -> Element<'_, Message> {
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
        vec![kit.choice("Turn on Wi-Fi", false, End::Empty, turn_on)]
    } else if networks.peek().is_none() {
        vec![kit.note("Looking for networks")]
    } else {
        let networks = networks.take(MOST).map(|network| {
            let join = Message::Change(Change::Network(network.clone()));
            let (end, message) = if network.connected {
                (End::Action("Disconnect"), join)
            } else if network.needs_password() {
                // The settings ask for the password
                (End::Locked, settings(Some(&network.name)))
            } else {
                (End::Empty, join)
            };
            kit.choice(&network.name, network.connected, end, message)
        });
        networks.collect()
    };
    kit.list(rows, "Wi-Fi settings", settings(None), progress)
}

fn bluetooth_devices(
    kit: Colors,
    bluetooth: &Bluetooth,
    progress: Option<f32>,
) -> Element<'_, Message> {
    let rows = if !bluetooth.is_on() {
        let turn_on = Message::Change(Change::Bluetooth(true));
        vec![kit.choice("Turn on Bluetooth", false, End::Empty, turn_on)]
    } else if bluetooth.paired().next().is_none() {
        vec![kit.note("No paired devices")]
    } else {
        let devices = bluetooth.paired().take(MOST).map(|device| {
            let connect = Message::Change(Change::Device(device.clone()));
            let end = if device.connected {
                End::Action("Disconnect")
            } else {
                End::Empty
            };
            kit.choice(&device.name, device.connected, end, connect)
        });
        devices.collect()
    };
    let settings = Message::Settings(vec!["bluetooth".to_owned()]);
    kit.list(rows, "Bluetooth settings", settings, progress)
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Saver => "Saver",
        Mode::Balanced => "Balanced",
        Mode::Performance => "Fast",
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
