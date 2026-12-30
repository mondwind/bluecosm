//! The devices that this computer knows: how full the batteries of those are that are connected, and the
//! others to connect them.

use bluecosm_shell::{
    bluetooth::Device,
    dots::Level,
    kit::{Colors, Icon},
    power, quick_menu,
    system::Change,
};
use iced::{
    Alignment, Element, Length, Task, Theme, border,
    border::Radius,
    widget::{button, column, container, mouse_area, row, space},
};

use super::{BODY, Message, SMALL, head, nothing};
use crate::Bar;

const CONNECTED: f32 = 42.0;
const KNOWN: f32 = 32.0;
/// Behind the symbol of a device that is connected
const SIGN: f32 = 34.0;
/// Between the two halves, and how much of the room the left one has
const APART: f32 = 30.0;
const LEFT: f32 = 0.545;
/// How far the rows on the right reach out, so that their symbols stand under the title
const REACH: f32 = 10.0;

impl Bar {
    pub fn ask_bluetooth(&mut self, change: Change) -> Task<crate::Message> {
        if let Change::Device(device) = &change {
            self.hub.busy = Some(device.path.clone());
            // It moves to the other side, away from the pointer
            self.hub.device = None;
        }
        let change = quick_menu::Message::Change(change);
        self.act(crate::Message::Quick(change))
    }

    pub fn bluetooth(&self, kit: Colors) -> Element<'_, Message> {
        let bluetooth = self.quick.system.bluetooth.as_ref();
        let Some(bluetooth) = bluetooth.filter(|it| !it.adapters.is_empty()) else {
            return nothing(
                kit,
                "No Bluetooth",
                "This computer has none, or it can’t be reached.",
            );
        };
        let is_on = bluetooth.is_on();
        let known = || bluetooth.devices.iter();
        let connected = known().filter(|device| is_on && device.connected);
        let connected: Vec<_> = connected
            .map(|device| self.connected(kit, device))
            .collect();
        let connected: Element<'_, Message> = if connected.is_empty() {
            let say = if is_on {
                "Nothing yet"
            } else {
                "Bluetooth is off"
            };
            let words = kit.words(say, BODY, kit.quiet_color());
            container(words).center_y(KNOWN).into()
        } else {
            kit.scroll(column(connected))
        };

        let others = known().filter(|device| device.paired && !device.connected);
        let others = others.map(|device| self.known(kit, device));
        let add = row![
            kit.sized(Icon::Plus, kit.quiet_color(), 16.0),
            kit.words("Add a device", BODY, kit.text())
        ];
        let add = known_row(kit, add.spacing(10), Message::Settings("bluetooth"));
        let others = is_on.then(|| kit.scroll(column(others).push(add)));
        let turn = button(kit.switch(is_on))
            .on_press(Message::Change(Change::Bluetooth(!is_on)))
            .padding(0)
            .style(|_: &Theme, _| button::Style::default());
        let title = head(kit, "Not connected", Some(turn.into()));
        let room = self.panel.hub.room().width - APART;
        row![
            column![head(kit, "Connected", None), connected]
                .spacing(4)
                .width(room * LEFT),
            column![container(title).padding(iced::padding::left(REACH))]
                .push(others)
                .spacing(4)
                .width(Length::Fill)
        ]
        .spacing(APART - REACH)
        .into()
    }

    fn connected(&self, kit: Colors, device: &Device) -> Element<'_, Message> {
        let sign = container(kit.sized(device.icon, kit.accent_color(), 18.0)).center(SIGN);
        let sign = sign.style(move |_: &Theme| {
            // A leaf, like everything that is on
            let leaf = Radius {
                top_left: SIGN / 2.0,
                top_right: 5.0,
                bottom_right: SIGN / 2.0,
                bottom_left: 5.0,
            };
            container::Style::default()
                .background(kit.tint_color())
                .border(border::rounded(leaf))
        });
        let is_low = |percent| f64::from(percent) <= power::LOW;
        let (say, ink) = match device.battery {
            _ if self.is_busy(device) => ("Disconnecting…".to_owned(), kit.quiet_color()),
            _ if self.hub.device.as_ref() == Some(&device.path) => {
                ("Disconnect".to_owned(), kit.quiet_color())
            }
            Some(percent) if is_low(percent) => (format!("{percent}%"), kit.amber()),
            Some(percent) => (format!("{percent}%"), kit.text()),
            None => (String::new(), kit.quiet_color()),
        };
        let room = (self.panel.hub.room().width - APART) * LEFT - SIGN - 12.0;
        let room = room - kit.width(&say, SMALL) - 10.0;
        let name = kit.fit_in(&device.name, BODY, room, kit.font());
        let top = row![
            container(kit.words(name, BODY, kit.text())).width(Length::Fill),
            kit.words(say, SMALL, ink)
        ]
        .align_y(Alignment::Center);
        let below: Element<'_, Message> = match device.battery {
            Some(percent) => {
                let line = Level {
                    filled: f32::from(percent) / 100.0,
                    full: if is_low(percent) {
                        kit.amber()
                    } else {
                        kit.accent_color()
                    },
                    empty: kit.dots_color(),
                };
                container(Element::from(line)).center_y(12).into()
            }
            None => kit.words("No battery level", SMALL, kit.quiet_color()),
        };
        let content = row![sign, column![top, below].width(Length::Fill)]
            .spacing(12)
            .align_y(Alignment::Center);
        let press = button(container(content).center_y(Length::Fill))
            .on_press(Message::Change(Change::Device(device.clone())))
            .padding(0)
            .height(CONNECTED)
            .style(|_: &Theme, _| button::Style::default());
        pointed(press, device)
    }

    fn known(&self, kit: Colors, device: &Device) -> Element<'_, Message> {
        let say = if self.is_busy(device) {
            "Connecting…"
        } else if self.hub.device.as_ref() == Some(&device.path) {
            "Connect"
        } else {
            ""
        };
        let room = (self.panel.hub.room().width - APART) * (1.0 - LEFT) - REACH - 26.0;
        let room = room - kit.width(say, SMALL) - 10.0;
        let name = kit.fit_in(&device.name, BODY, room, kit.font());
        let content = row![
            kit.sized(device.icon, kit.quiet_color(), 16.0),
            kit.words(name, BODY, kit.text()),
            space().width(Length::Fill),
            kit.words(say, SMALL, kit.quiet_color())
        ];
        let connect = Message::Change(Change::Device(device.clone()));
        pointed(known_row(kit, content.spacing(10), connect), device)
    }

    fn is_busy(&self, device: &Device) -> bool {
        self.hub.busy.as_ref() == Some(&device.path)
    }
}

fn known_row<'a>(
    kit: Colors,
    content: iced::widget::Row<'a, Message>,
    message: Message,
) -> Element<'a, Message> {
    let content = content.align_y(Alignment::Center);
    button(container(content).center_y(Length::Fill))
        .on_press(message)
        .padding([0.0, REACH])
        .width(Length::Fill)
        .height(KNOWN)
        .style(move |_: &Theme, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then(|| kit.hover_color().into()),
            border: border::rounded(12),
            ..button::Style::default()
        })
        .into()
}

/// Tells when the pointer is on this device.
fn pointed<'a>(content: impl Into<Element<'a, Message>>, device: &Device) -> Element<'a, Message> {
    mouse_area(content)
        .on_enter(Message::PointDevice(Some(device.path.clone())))
        .on_exit(Message::PointDevice(None))
        .into()
}
