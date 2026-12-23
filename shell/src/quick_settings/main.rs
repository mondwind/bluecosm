//! Quick settings: one menu in the top right corner for the settings you change most.
//!
//! Running it opens the menu. Running it again, pressing Escape or clicking elsewhere closes it.

mod layout;

use std::{
    env, io,
    process::{Child, Command},
    time::{Duration, Instant, SystemTime},
};

use bluecosm_shell::{
    bluetooth::Bluetooth,
    config::{DARK_MODE, DO_NOT_DISTURB, Setting},
    kit::{self, Colors, Corner, End, Icon, SymbolEvents},
    motion::Motion,
    network::ActiveVpn,
    single,
    sound::{self, Direction, Sound},
    symbol::Symbol,
    system::{self, Change, Details, System},
    themes,
    wifi::Wifi,
};

use iced::{
    Color, Element, Length, Subscription, Task, Theme, keyboard,
    widget::{column, container, mouse_area, opaque, row, space, stack},
};
use iced_exwlshell::{
    layershell::application,
    reexport::{Anchor, KeyboardInteractivity, Layer, LayerSize},
    settings::LayerShellSettings,
    to_layer_message,
};

use layout::{Cell, Hidden};

const NAME: &str = "bluecosm-quick-settings";
const WIDTH: f32 = 360.0;
/// Lists show this many networks or devices. The settings have the rest.
const MOST: usize = 6;

struct Menu {
    dark: bool,
    look: Colors,
    /// When the themes last changed
    themes: [Option<SystemTime>; 5],
    do_not_disturb: bool,
    sound: Sound,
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
    system: System,
    /// The rows of VPNs, which slide in and out
    vpns: Vec<(ActiveVpn, Motion)>,
    /// Counts changes, so that an answer from before the last one can't undo it on screen
    changes: u64,
}

const SCREENSHOT: Message = Message::Open(&["cosmic-screenshot"]);

/// The lists inside the menu. One is open at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
enum List {
    Outputs,
    Wifi,
    Bluetooth,
    KeyboardLight,
    Microphones,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Close,
    Ignore,
    Sound(sound::Update),
    Volume(u32),
    Mute(Direction),
    Device(Direction, u32),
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
    Refresh,
    System(u64, System),
    Change(Change),
    Changed,
    DarkMode,
    DoNotDisturb,
    Open(&'static [&'static str]),
    /// Opens Bluecosm's own settings with these arguments
    Settings(Vec<String>),
}

fn main() -> Result<(), iced_exwlshell::Error> {
    if single::close_running(NAME) {
        return Ok(());
    }
    application(Menu::new, || NAME.to_owned(), Menu::update, Menu::view)
        .subscription(|menu| {
            let frames = if menu.is_moving() {
                iced::time::every(Duration::from_millis(12)).map(|_| Message::Frame)
            } else {
                Subscription::none()
            };
            Subscription::batch([
                frames,
                Subscription::run(sound::follow).map(Message::Sound),
                Subscription::run(close_requests),
                iced::time::every(Duration::from_secs(2)).map(|_| Message::Refresh),
                keyboard::listen().map(|event| match event {
                    keyboard::Event::KeyPressed {
                        key: keyboard::Key::Named(keyboard::key::Named::Escape),
                        ..
                    } => Message::Close,
                    _ => Message::Ignore,
                }),
            ])
        })
        .style(|_, _: &Theme| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: Color::BLACK,
        })
        .default_font(kit::FONT)
        .layer_settings(LayerShellSettings {
            // It covers the screen, so that a click anywhere else reaches it and closes it
            size: LayerSize::FILL,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Overlay,
            // Keep clear of the space that panels reserve
            exclusive_zone: 0,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            ..LayerShellSettings::default()
        })
        .run()
}

impl Menu {
    fn new() -> (Self, Task<Message>) {
        let dark = DARK_MODE.read();
        let menu = Self {
            dark,
            look: themes::look(dark),
            themes: themes::changed(),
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
            changes: 0,
        };
        let read = menu.read_system(true);
        (menu, read)
    }

    /// Reads everything again, and the networks too if they are on screen or asked for.
    fn read_system(&self, with_networks: bool) -> Task<Message> {
        let changes = self.changes;
        let with_networks = with_networks || self.open == Some(List::Wifi);
        let details = Details {
            networks: with_networks,
            ..Details::default()
        };
        Task::perform(system::read(details), move |system| {
            Message::System(changes, system)
        })
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Close => return iced::exit(),
            Message::Sound(update) => self.sound.apply(update),
            Message::Volume(volume) => self.sound.set_volume(volume),
            Message::Mute(direction) => self.sound.toggle_mute(direction),
            Message::Device(direction, id) => self.sound.choose(direction, id),
            Message::Show(list) => {
                self.open = (self.open != Some(list)).then_some(list);
                self.now = Instant::now();
                self.slide.restart(0.0, 1.0, self.now);
                return self.read_system(false);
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
            Message::Refresh => {
                let changed = themes::changed();
                if changed != self.themes {
                    self.themes = changed;
                    self.dark = DARK_MODE.read();
                    self.look = themes::look(self.dark);
                }
                self.do_not_disturb = DO_NOT_DISTURB.read();
                return self.read_system(false);
            }
            Message::System(changes, mut system) if changes == self.changes => {
                // Keep the networks from last time, so their list opens at its full height
                if let (Some(new), Some(old)) = (&mut system.wifi, self.system.wifi.take())
                    && new.networks.is_empty()
                {
                    new.networks = old.networks;
                }
                self.system = system;
                self.show_vpns();
            }
            Message::Change(change) => {
                self.changes += 1;
                self.system.expect(&change);
                self.show_vpns();
                return Task::perform(system::change(change), |()| Message::Changed);
            }
            Message::Changed => {
                self.changes += 1;
                return self.read_system(false);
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
                return iced::exit();
            }
            Message::Settings(arguments) => {
                if let Err(why) = open_settings(&arguments) {
                    eprintln!("The settings didn't open: {why}");
                }
                return iced::exit();
            }
            _ => {}
        }
        Task::none()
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

    fn view(&self) -> Element<'_, Message> {
        let kit = self.look;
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
        let content = container(content).padding([10, 0]);
        let mut menu = stack![kit.surface(content, kit.window_radius()).width(WIDTH)];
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

        mouse_area(
            container(opaque(menu))
                .padding(8)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::Right),
        )
        .on_press(Message::Close)
        .into()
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
            if let Some(progress) = open {
                lines.push(self.sound_devices(kit, Direction::Output, progress));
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
                let choose = Message::Change(Change::PowerMode(mode.clone()));
                kit.step(mode_name(mode), *mode == power.mode, choose)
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
            open.and_then(|progress| self.list(kit, list, progress)),
        )
    }

    fn list(&self, kit: Colors, list: List, progress: f32) -> Option<Element<'_, Message>> {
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
        progress: f32,
    ) -> Element<'_, Message> {
        let rows = self.sound.devices(direction).map(|(id, name, chosen)| {
            kit.choice(name, chosen, End::Empty, Message::Device(direction, id))
        });
        let settings = Message::Open(&["cosmic-settings", "sound"]);
        kit.list(rows.collect(), "Sound settings", settings, progress)
    }
}

fn networks(kit: Colors, wifi: &Wifi, progress: f32) -> Element<'_, Message> {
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

fn bluetooth_devices(kit: Colors, bluetooth: &Bluetooth, progress: f32) -> Element<'_, Message> {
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

fn mode_name(mode: &str) -> &str {
    match mode {
        "power-saver" => "Saver",
        "balanced" => "Balanced",
        "performance" => "Fast",
        other => other,
    }
}

fn flip(setting: Setting<bool>, on: &mut bool) {
    match setting.write(!*on) {
        Ok(()) => *on = !*on,
        Err(why) => eprintln!("{setting:?} wasn't saved: {why}"),
    }
}

/// Opens Bluecosm's settings, or those of COSMIC where Bluecosm's aren't installed.
fn open_settings(arguments: &[String]) -> io::Result<Child> {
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

/// Closes the menu when it is started a second time.
fn close_requests() -> impl futures::Stream<Item = Message> {
    let asked = futures::stream::once(single::asked_to_close(NAME));
    futures::StreamExt::filter_map(asked, async |asked| match asked {
        Ok(()) => Some(Message::Close),
        Err(why) => {
            eprintln!("Starting this again won't close the menu: {why}");
            None
        }
    })
}
