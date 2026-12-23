//! Quick settings: one menu in the top right corner for the settings you change most.
//!
//! Running it opens the menu. Running it again, pressing Escape or clicking elsewhere closes it.

mod config;
mod dots;
mod kit;
mod layout;
mod level;
mod sound;
mod system;

use std::{env, fs, io, os::unix::net as unix, path::PathBuf, time::Duration};

use iced::{
    Color, Element, Length, Subscription, Task, Theme, keyboard,
    widget::{column, container, mouse_area, opaque, row, space},
};
use iced_exwlshell::{
    layershell::application,
    reexport::{Anchor, KeyboardInteractivity, Layer, LayerSize},
    settings::LayerShellSettings,
    to_layer_message,
};

use config::{DARK_MODE, DO_NOT_DISTURB, Setting};
use kit::{Colors, Corner, Icon, colors};
use layout::{Cell, Hidden};
use sound::{Direction, Sound};
use system::{Change, System};

const NAME: &str = "bluecosm-quick-settings";
const WIDTH: f32 = 360.0;
/// Menus show this many networks or devices. COSMIC Settings has the rest.
const MOST: usize = 6;

struct Menu {
    dark: bool,
    do_not_disturb: bool,
    sound: Sound,
    open: Option<Submenu>,
    hidden: Hidden,
    editing: bool,
    /// How loud the microphone is, from 0 to 1
    level: f32,
    system: System,
    /// Counts changes, so that an answer from before the last one can't undo it on screen
    changes: u64,
}

/// The menus inside the menu. One is open at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Submenu {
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
    Show(Submenu),
    Edit,
    /// Takes a setting out of the grid, or puts it back
    Move(Cell),
    Level(f32),
    Refresh,
    System(u64, System),
    Change(Change),
    Changed,
    DarkMode,
    DoNotDisturb,
    Open(&'static [&'static str]),
}

fn main() -> Result<(), iced_exwlshell::Error> {
    // A menu that is already open closes as soon as someone connects to it
    if unix::UnixStream::connect(socket()).is_ok() {
        return Ok(());
    }
    application(Menu::new, || NAME.to_owned(), Menu::update, Menu::view)
        .subscription(|menu| {
            // Listen only while the level is on screen
            let listening = menu.open == Some(Submenu::Microphones)
                && menu.sound.muted(Direction::Input) == Some(false);
            let level = if listening {
                Subscription::run(level::follow).map(Message::Level)
            } else {
                Subscription::none()
            };
            Subscription::batch([
                level,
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
        let menu = Self {
            dark: DARK_MODE.read(),
            do_not_disturb: DO_NOT_DISTURB.read(),
            sound: Sound::default(),
            open: None,
            hidden: Hidden::read(),
            editing: false,
            level: 0.0,
            system: System::default(),
            changes: 0,
        };
        let read = menu.read_system();
        (menu, read)
    }

    fn read_system(&self) -> Task<Message> {
        let changes = self.changes;
        let with_networks = self.open == Some(Submenu::Wifi);
        Task::perform(system::read(with_networks), move |system| {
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
            Message::Show(submenu) => {
                self.open = (self.open != Some(submenu)).then_some(submenu);
                return self.read_system();
            }
            Message::Edit => {
                self.editing = !self.editing;
                self.open = None;
            }
            Message::Move(cell) => {
                self.hidden.toggle(cell);
                if let Err(why) = self.hidden.write() {
                    eprintln!("The menu's layout wasn't saved: {why}");
                }
            }
            Message::Level(level) => self.level = level,
            Message::Refresh => {
                self.dark = DARK_MODE.read();
                self.do_not_disturb = DO_NOT_DISTURB.read();
                return self.read_system();
            }
            Message::System(changes, system) if changes == self.changes => self.system = system,
            Message::Change(change) => {
                self.changes += 1;
                self.system.expect(&change);
                return Task::perform(system::change(change), |()| Message::Changed);
            }
            Message::Changed => {
                self.changes += 1;
                return self.read_system();
            }
            Message::DarkMode => flip(DARK_MODE, &mut self.dark),
            Message::DoNotDisturb => flip(DO_NOT_DISTURB, &mut self.do_not_disturb),
            Message::Open(command) => {
                if let Err(why) = std::process::Command::new(command[0])
                    .args(&command[1..])
                    .spawn()
                {
                    eprintln!("{} didn't start: {why}", command[0]);
                }
                return iced::exit();
            }
            _ => {}
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let kit = colors(self.dark);
        let mut groups: Vec<Element<Message>> = vec![self.header(kit)];
        groups.extend(self.lines(kit));

        let available = Cell::ALL.into_iter().filter(|cell| self.has(*cell));
        let (hidden, shown): (Vec<_>, Vec<_>) =
            available.partition(|cell| self.hidden.contains(*cell));
        if !shown.is_empty() {
            groups.push(kit.grid(shown.into_iter().map(|cell| self.cell(kit, cell)).collect()));
        }
        if self.editing && !hidden.is_empty() {
            let spare = hidden.into_iter().map(|cell| {
                let (icon, _, _) = self.state(cell);
                (icon, cell.label(), Message::Move(cell))
            });
            groups.push(kit.tray(spare));
        }
        groups.extend(self.submenu(kit));

        let mut content = column![];
        for (index, group) in groups.into_iter().enumerate() {
            content = content
                .push((index > 0).then(|| kit.separator()))
                .push(group);
        }

        mouse_area(
            container(opaque(kit.surface(kit.scroll(content)).width(WIDTH)))
                .padding(8)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::Right),
        )
        .on_press(Message::Close)
        .into()
    }

    fn header(&self, kit: Colors) -> Element<'_, Message> {
        let battery = self.system.battery.as_ref().map(|battery| {
            let icon = if battery.charging {
                Icon::BatteryCharging
            } else {
                Icon::Battery
            };
            row![kit.icon(icon), kit.small(format!("{}%", battery.percent))]
                .spacing(8)
                .align_y(iced::Center)
        });
        row![
            container(battery.map_or_else(|| space().into(), Element::from)).padding([0, 7]),
            space().width(Length::Fill),
            kit.word_button(if self.editing { "Done" } else { "Edit" }, Message::Edit),
            kit.icon_button(Icon::Settings, Message::Open(&["cosmic-settings"])),
            kit.icon_button(Icon::Lock, Message::Open(&["loginctl", "lock-session"])),
            kit.icon_button(Icon::Power, Message::Open(&["cosmic-osd", "shutdown"])),
        ]
        .spacing(4)
        .padding([0, 5])
        .align_y(iced::Center)
        .into()
    }

    /// Volume, brightness and power mode. None if this computer has none of them.
    fn lines(&self, kit: Colors) -> Option<Element<'_, Message>> {
        let mut lines: Vec<Element<Message>> = Vec::new();
        if let Some(volume) = self.sound.volume() {
            let muted = self.sound.muted(Direction::Output) == Some(true);
            let speaker = if muted || volume == 0 {
                Icon::Muted
            } else {
                Icon::Volume
            };
            let arrow = if self.open == Some(Submenu::Outputs) {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            };
            lines.push(kit.slider_row(
                kit.icon_button(speaker, Message::Mute(Direction::Output)),
                kit.slider(volume, 100, !muted, Message::Volume),
                Some(kit.icon_button(arrow, Message::Show(Submenu::Outputs))),
            ));
        }
        if let Some(brightness) = self.system.brightness {
            lines.push(kit.slider_row(
                container(kit.icon(Icon::Brightness)).padding(7).into(),
                kit.slider(brightness, 100, true, |percent| {
                    Message::Change(Change::Brightness(percent))
                }),
                None,
            ));
        }
        if let Some(power) = &self.system.power
            && power.modes.len() > 1
        {
            let steps = power.modes.iter().map(|mode| {
                let choose = Message::Change(Change::PowerMode(mode.clone()));
                kit.step(mode_name(mode), *mode == power.mode, choose)
            });
            lines.push(kit.slider_row(
                container(kit.icon(Icon::PowerMode)).padding(7).into(),
                row(steps).spacing(6).into(),
                None,
            ));
        }
        (!lines.is_empty()).then(|| column(lines).into())
    }

    /// Whether this computer has the setting
    fn has(&self, cell: Cell) -> bool {
        match cell {
            Cell::Wifi => self.system.wifi.is_some(),
            Cell::Bluetooth => self.system.bluetooth.is_some(),
            Cell::Keyboard => self.system.keyboard.is_some(),
            Cell::Microphone => self.sound.muted(Direction::Input).is_some(),
            Cell::Airplane => self.system.airplane().is_some(),
            Cell::Quiet | Cell::DarkMode | Cell::Screenshot => true,
        }
    }

    /// The icon of a setting, whether it is on, and what a click does
    fn state(&self, cell: Cell) -> (Icon, Option<bool>, Message) {
        match cell {
            Cell::Wifi => {
                let on = self.system.wifi.as_ref().is_some_and(|wifi| wifi.on);
                let switch = Message::Change(Change::Wifi(!on));
                (Icon::Wifi, Some(on), switch)
            }
            Cell::Bluetooth => {
                let on = self.system.bluetooth.as_ref().is_some_and(|radio| radio.on);
                let switch = Message::Change(Change::Bluetooth(!on));
                (Icon::Bluetooth, Some(on), switch)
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
                (Icon::Keyboard, Some(on), switch)
            }
            Cell::Microphone => {
                let on = self.sound.muted(Direction::Input) == Some(false);
                let icon = if on {
                    Icon::Microphone
                } else {
                    Icon::MicrophoneOff
                };
                (icon, Some(on), Message::Mute(Direction::Input))
            }
            Cell::Quiet => {
                let on = self.do_not_disturb;
                (Icon::DoNotDisturb, Some(on), Message::DoNotDisturb)
            }
            Cell::DarkMode => (Icon::Dark, Some(self.dark), Message::DarkMode),
            Cell::Airplane => {
                let on = self.system.airplane() == Some(true);
                let switch = Message::Change(Change::Airplane(!on));
                (Icon::Airplane, Some(on), switch)
            }
            Cell::Screenshot => {
                let take = Message::Open(&["cosmic-screenshot"]);
                (Icon::Screenshot, None, take)
            }
        }
    }

    fn cell(&self, kit: Colors, cell: Cell) -> Element<'_, Message> {
        let (icon, on, switch) = self.state(cell);
        let submenu = match cell {
            Cell::Wifi => Some(Submenu::Wifi),
            Cell::Bluetooth => Some(Submenu::Bluetooth),
            Cell::Keyboard => Some(Submenu::KeyboardLight),
            Cell::Microphone => Some(Submenu::Microphones),
            _ => None,
        };
        if self.editing {
            return kit.cell(icon, cell.label(), on, Message::Move(cell), Corner::Remove);
        }
        let corner = submenu.map_or(Corner::Empty, |submenu| Corner::Menu {
            open: self.open == Some(submenu),
            show: Message::Show(submenu),
        });
        kit.cell(icon, cell.label(), on, switch, corner)
    }

    /// The menu that is open, which goes under the grid
    fn submenu(&self, kit: Colors) -> Option<Element<'_, Message>> {
        match self.open? {
            Submenu::Outputs => Some(self.sound_devices(kit, Direction::Output)),
            Submenu::Wifi => self.system.wifi.as_ref().map(|wifi| networks(kit, wifi)),
            Submenu::Bluetooth => {
                let bluetooth = self.system.bluetooth.as_ref()?;
                Some(bluetooth_devices(kit, bluetooth))
            }
            Submenu::KeyboardLight => {
                let light = self.system.keyboard?;
                Some(kit.slider_row(
                    container(kit.icon(Icon::Keyboard)).padding(7).into(),
                    kit.slider(light.level, light.max, true, |level| {
                        Message::Change(Change::KeyboardLight(level))
                    }),
                    None,
                ))
            }
            Submenu::Microphones => {
                let muted = self.sound.muted(Direction::Input)?;
                let icon = if muted {
                    Icon::MicrophoneOff
                } else {
                    Icon::Microphone
                };
                let meter = kit.slider_row(
                    container(kit.icon(icon)).padding(7).into(),
                    kit.meter(if muted { 0.0 } else { self.level }),
                    None,
                );
                Some(column![meter, self.sound_devices(kit, Direction::Input)].into())
            }
        }
    }

    fn sound_devices(&self, kit: Colors, direction: Direction) -> Element<'_, Message> {
        let devices = self.sound.devices(direction).map(|(id, name, chosen)| {
            kit.choice(name, chosen, None, Message::Device(direction, id))
        });
        column(devices)
            .push(kit.more(
                "Sound settings",
                Message::Open(&["cosmic-settings", "sound"]),
            ))
            .into()
    }
}

fn networks(kit: Colors, wifi: &system::Wifi) -> Element<'_, Message> {
    const SETTINGS: Message = Message::Open(&["cosmic-settings", "wireless"]);
    let mut list = column![];
    if !wifi.on {
        list = list.push(kit.note("Wi-Fi is off"));
    } else if wifi.networks.is_empty() {
        list = list.push(kit.note("Looking for networks"));
    } else {
        for network in wifi.networks.iter().take(MOST) {
            // COSMIC Settings asks for the password
            let join = if network.needs_password() {
                SETTINGS
            } else {
                Message::Change(Change::Network(network.clone()))
            };
            let lock = network.needs_password().then_some(Icon::Lock);
            list = list.push(kit.choice(&network.name, network.connected, lock, join));
        }
    }
    list.push(kit.more("Wi-Fi settings", SETTINGS)).into()
}

fn bluetooth_devices(kit: Colors, bluetooth: &system::Bluetooth) -> Element<'_, Message> {
    let mut list = column![];
    if !bluetooth.on {
        list = list.push(kit.note("Bluetooth is off"));
    } else if bluetooth.devices.is_empty() {
        list = list.push(kit.note("No paired devices"));
    } else {
        for device in bluetooth.devices.iter().take(MOST) {
            let connect = Message::Change(Change::Device(device.clone()));
            list = list.push(kit.choice(&device.name, device.connected, None, connect));
        }
    }
    let settings = Message::Open(&["cosmic-settings", "bluetooth"]);
    list.push(kit.more("Bluetooth settings", settings)).into()
}

fn mode_name(mode: &str) -> &str {
    match mode {
        "power-saver" => "Saver",
        "balanced" => "Balanced",
        "performance" => "Fast",
        other => other,
    }
}

fn flip(setting: Setting, on: &mut bool) {
    match setting.write(!*on) {
        Ok(()) => *on = !*on,
        Err(why) => eprintln!("{setting:?} wasn't saved: {why}"),
    }
}

fn socket() -> PathBuf {
    PathBuf::from(env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into()))
        .join(format!("{NAME}.sock"))
}

/// Closes the menu when it is started a second time.
fn close_requests() -> impl futures::Stream<Item = Message> {
    async fn wait() -> io::Result<()> {
        // Nobody answered at startup, so a file that is still there is left over from a crash
        match fs::remove_file(socket()) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
            _ => {}
        }
        tokio::net::UnixListener::bind(socket())?.accept().await?;
        Ok(())
    }
    futures::StreamExt::filter_map(futures::stream::once(wait()), async |result| match result {
        Ok(()) => Some(Message::Close),
        Err(why) => {
            eprintln!("Starting this again won't close the menu: {why}");
            None
        }
    })
}
