//! Quick settings: one menu in the top right corner for the settings you change most.
//!
//! Running it opens the menu. Running it again, pressing Escape or clicking elsewhere closes it.

mod config;
mod dots;
mod kit;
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
use kit::{Colors, Icon, colors};
use sound::{Direction, Sound};
use system::{BALANCED, Change, System};

const NAME: &str = "bluecosm-quick-settings";
const WIDTH: f32 = 380.0;
/// Menus show this many networks or devices. COSMIC Settings has the rest.
const MOST: usize = 6;

struct Menu {
    dark: bool,
    do_not_disturb: bool,
    sound: Sound,
    open: Option<Submenu>,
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
    PowerMode,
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
        let mut groups: Vec<Element<Message>> = Vec::new();

        let mut sliders = column![];
        if let Some(volume) = self.sound.volume() {
            let muted = self.sound.muted(Direction::Output) == Some(true);
            let speaker = if muted || volume == 0 {
                Icon::Muted
            } else {
                Icon::Volume
            };
            let open = self.open == Some(Submenu::Outputs);
            let arrow = if open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            };
            sliders = sliders.push(kit.slider_row(
                kit.icon_button(speaker, Message::Mute(Direction::Output)),
                kit.slider(volume, 100, !muted, Message::Volume),
                Some(kit.icon_button(arrow, Message::Show(Submenu::Outputs))),
            ));
            if open {
                sliders = sliders.push(self.sound_devices(kit, Direction::Output));
            }
        }
        if let Some(brightness) = self.system.brightness {
            sliders = sliders.push(kit.slider_row(
                container(kit.icon(Icon::Brightness)).padding(7).into(),
                kit.slider(brightness, 100, true, |percent| {
                    Message::Change(Change::Brightness(percent))
                }),
                None,
            ));
        }
        if self.sound.volume().is_some() || self.system.brightness.is_some() {
            groups.push(sliders.into());
        }
        groups.push(kit.grid(self.tiles(kit)));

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
        groups.push(
            row![
                container(battery.map_or_else(|| space().into(), Element::from)).padding([0, 7]),
                space().width(Length::Fill),
                kit.icon_button(Icon::Screenshot, Message::Open(&["cosmic-screenshot"])),
                kit.icon_button(Icon::Settings, Message::Open(&["cosmic-settings"])),
                kit.icon_button(Icon::Lock, Message::Open(&["loginctl", "lock-session"])),
                kit.icon_button(Icon::Power, Message::Open(&["cosmic-osd", "shutdown"])),
            ]
            .padding([0, 5])
            .align_y(iced::Center)
            .into(),
        );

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

    /// Every tile, each with its menu if that is open
    fn tiles<'a>(
        &'a self,
        kit: Colors,
    ) -> Vec<(Element<'a, Message>, Option<Element<'a, Message>>)> {
        let mut tiles = Vec::new();
        let menu = |submenu| Some((self.open == Some(submenu), Message::Show(submenu)));
        let is_open = |submenu| self.open == Some(submenu);

        if let Some(wifi) = &self.system.wifi {
            let detail = match &wifi.connected {
                _ if !wifi.on => "Off",
                Some(name) => name,
                None => "Not connected",
            };
            let tile = kit.tile(
                Icon::Wifi,
                "Wi-Fi",
                Some(detail),
                wifi.on,
                Message::Change(Change::Wifi(!wifi.on)),
                menu(Submenu::Wifi),
            );
            let open = is_open(Submenu::Wifi).then(|| networks(kit, wifi));
            tiles.push((tile, open));
        }
        if let Some(bluetooth) = &self.system.bluetooth {
            let mut connected = bluetooth.devices.iter().filter(|device| device.connected);
            let detail = match connected.next() {
                _ if !bluetooth.on => "Off",
                Some(device) => &device.name,
                None => "Not connected",
            };
            let tile = kit.tile(
                Icon::Bluetooth,
                "Bluetooth",
                Some(detail),
                bluetooth.on,
                Message::Change(Change::Bluetooth(!bluetooth.on)),
                menu(Submenu::Bluetooth),
            );
            let open = is_open(Submenu::Bluetooth).then(|| bluetooth_devices(kit, bluetooth));
            tiles.push((tile, open));
        }
        if let Some(power) = &self.system.power
            && let Some(other) = power.other()
        {
            let tile = kit.tile(
                Icon::PowerMode,
                "Power mode",
                Some(mode_name(&power.mode)),
                power.mode != BALANCED,
                Message::Change(Change::PowerMode(other.clone())),
                menu(Submenu::PowerMode),
            );
            let open = is_open(Submenu::PowerMode).then(|| {
                column(power.modes.iter().map(|mode| {
                    let choose = Message::Change(Change::PowerMode(mode.clone()));
                    kit.choice(mode_name(mode), *mode == power.mode, None, choose)
                }))
                .into()
            });
            tiles.push((tile, open));
        }
        if let Some(keyboard) = self.system.keyboard {
            let on = keyboard.level > 0;
            let level = |level| Message::Change(Change::KeyboardLight(level));
            let tile = kit.tile(
                Icon::Keyboard,
                "Keyboard",
                Some(if on { "On" } else { "Off" }),
                on,
                level(if on { 0 } else { keyboard.max }),
                menu(Submenu::KeyboardLight),
            );
            let open = is_open(Submenu::KeyboardLight).then(|| {
                kit.slider_row(
                    container(kit.icon(Icon::Keyboard)).padding(7).into(),
                    kit.slider(keyboard.level, keyboard.max, true, level),
                    None,
                )
            });
            tiles.push((tile, open));
        }
        if let Some(muted) = self.sound.muted(Direction::Input) {
            let (icon, detail) = if muted {
                (Icon::MicrophoneOff, "Muted")
            } else {
                (Icon::Microphone, "On")
            };
            let tile = kit.tile(
                icon,
                "Microphone",
                Some(detail),
                !muted,
                Message::Mute(Direction::Input),
                menu(Submenu::Microphones),
            );
            let open = is_open(Submenu::Microphones).then(|| {
                let meter = kit.slider_row(
                    container(kit.icon(icon)).padding(7).into(),
                    kit.meter(if muted { 0.0 } else { self.level }),
                    None,
                );
                column![meter, self.sound_devices(kit, Direction::Input)].into()
            });
            tiles.push((tile, open));
        }
        let switches = [
            (
                Icon::DoNotDisturb,
                "Do not disturb",
                Some(self.do_not_disturb),
                Message::DoNotDisturb,
            ),
            (Icon::Dark, "Dark mode", Some(self.dark), Message::DarkMode),
            (
                Icon::Airplane,
                "Airplane mode",
                self.system.airplane(),
                Message::Change(Change::Airplane(self.system.airplane() != Some(true))),
            ),
        ];
        for (icon, name, on, switch) in switches {
            if let Some(on) = on {
                tiles.push((kit.tile(icon, name, None, on, switch, None), None));
            }
        }
        tiles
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
        "power-saver" => "Power saver",
        BALANCED => "Balanced",
        "performance" => "Performance",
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
