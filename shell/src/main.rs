//! Quick settings: one menu in the top right corner for sound, network, Bluetooth and power.
//!
//! Running it opens the menu. Running it again, pressing Escape or clicking elsewhere closes it.

mod config;
mod kit;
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
use kit::{Icon, colors};
use sound::Sound;
use system::{Change, System};

const NAME: &str = "bluecosm-quick-settings";
const WIDTH: f32 = 340.0;

struct Menu {
    dark: bool,
    do_not_disturb: bool,
    sound: Sound,
    outputs_open: bool,
    system: System,
    /// Counts changes, so that an answer from before the last one can't undo it on screen
    changes: u64,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Close,
    Ignore,
    Sound(sound::Update),
    Volume(u32),
    Mute,
    ShowOutputs,
    Output(u32),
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
        .subscription(|_| {
            Subscription::batch([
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
            outputs_open: false,
            system: System::default(),
            changes: 0,
        };
        let read = menu.read_system();
        (menu, read)
    }

    fn read_system(&self) -> Task<Message> {
        let changes = self.changes;
        Task::perform(system::read(), move |system| {
            Message::System(changes, system)
        })
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Close => return iced::exit(),
            Message::Sound(update) => self.sound.apply(update),
            Message::Volume(volume) => self.sound.set_volume(volume),
            Message::Mute => self.sound.toggle_mute(),
            Message::ShowOutputs => self.outputs_open = !self.outputs_open,
            Message::Output(id) => self.sound.choose(id),
            Message::Refresh => {
                self.dark = DARK_MODE.read();
                self.do_not_disturb = DO_NOT_DISTURB.read();
                return self.read_system();
            }
            Message::System(changes, system) if changes == self.changes => self.system = system,
            Message::Change(change) => {
                self.changes += 1;
                match change {
                    Change::Wifi(on) => {
                        if let Some(wifi) = &mut self.system.wifi {
                            wifi.on = on;
                        }
                    }
                    Change::Bluetooth(on) => {
                        if let Some(bluetooth) = &mut self.system.bluetooth {
                            bluetooth.on = on;
                        }
                    }
                    Change::Brightness(percent) => self.system.brightness = Some(percent),
                }
                return Task::perform(system::change(change), |()| Message::Changed);
            }
            Message::Changed => self.changes += 1,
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
        if let Some((volume, muted)) = self.sound.volume() {
            let speaker = if muted || volume == 0 {
                Icon::Muted
            } else {
                Icon::Volume
            };
            let arrow = if self.outputs_open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            };
            sliders = sliders.push(kit.slider_row(
                kit.icon_button(speaker, Message::Mute),
                kit.slider(if muted { 0 } else { volume }, Message::Volume),
                Some(kit.icon_button(arrow, Message::ShowOutputs)),
            ));
            if self.outputs_open {
                for (id, name, chosen) in self.sound.outputs() {
                    sliders = sliders.push(kit.choice(name, chosen, Message::Output(id)));
                }
            }
        }
        if let Some(brightness) = self.system.brightness {
            sliders = sliders.push(kit.slider_row(
                container(kit.icon(Icon::Brightness)).padding(7).into(),
                kit.slider(brightness, |percent| {
                    Message::Change(Change::Brightness(percent))
                }),
                None,
            ));
        }
        if self.sound.volume().is_some() || self.system.brightness.is_some() {
            groups.push(sliders.into());
        }

        let radio = |icon, name, radio: &'_ system::Radio, change| {
            let detail = match (&radio.connected, radio.on) {
                (_, false) => "Off",
                (Some(connected), true) => connected,
                (None, true) => "Not connected",
            };
            // Borrowed from self, not from the closure
            (icon, name, detail.to_owned(), radio.on, change)
        };
        let mut radios = column![];
        let rows = [
            self.system.wifi.as_ref().map(|wifi| {
                radio(
                    Icon::Wifi,
                    "Wi-Fi",
                    wifi,
                    Message::Change(Change::Wifi(!wifi.on)),
                )
            }),
            self.system.bluetooth.as_ref().map(|bluetooth| {
                let change = Message::Change(Change::Bluetooth(!bluetooth.on));
                radio(Icon::Bluetooth, "Bluetooth", bluetooth, change)
            }),
        ];
        let has_radios = rows.iter().any(Option::is_some);
        for (icon, name, detail, on, change) in rows.into_iter().flatten() {
            radios = radios.push(kit.switch_row(icon, name, Some(detail), on, change));
        }
        if has_radios {
            groups.push(radios.into());
        }

        groups.push(
            column![
                kit.switch_row(
                    Icon::DoNotDisturb,
                    "Do not disturb",
                    None,
                    self.do_not_disturb,
                    Message::DoNotDisturb
                ),
                kit.switch_row(Icon::Dark, "Dark mode", None, self.dark, Message::DarkMode),
            ]
            .into(),
        );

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
            container(opaque(kit.surface(content).width(WIDTH)))
                .padding(8)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::Right),
        )
        .on_press(Message::Close)
        .into()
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
