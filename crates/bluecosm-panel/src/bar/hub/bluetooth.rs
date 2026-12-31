//! The devices that this computer knows: how full the batteries of those are that are connected, and the
//! others to connect them.

use crate::widgets::flow::{self, Flow};
use crate::widgets::sign::Sign;
use bluecosm_core::hardware::bluetooth::Device;
use bluecosm_core::hardware::power;
use bluecosm_core::hardware::system::Change;
use bluecosm_shell::fl;
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::services::quick_menu;
use bluecosm_ui::widgets::dots::Level;
use bluecosm_ui::widgets::hub::SetupExt as _;
use bluecosm_ui::widgets::press::Press;
use iced::{
    Alignment, Element, Length, Task, Theme,
    widget::{button, column, container, mouse_area, row, space},
};

use super::{BODY, Message, SMALL, head, nothing, wide_button};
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
                fl!("panel-hub-bt-none-title"),
                fl!("panel-hub-bt-none-body"),
            );
        };
        let is_on = bluetooth.is_on();
        let known = || bluetooth.devices.iter();
        let connected = known().filter(|device| is_on && device.connected);
        let connected: Vec<_> = connected
            .map(|device| (flow::key(&device.path), self.connected(kit, device)))
            .collect();
        let connected: Element<'_, Message> = if connected.is_empty() {
            let say = if is_on {
                fl!("panel-hub-bt-nothing")
            } else {
                fl!("panel-hub-bt-off")
            };
            let words = kit.words(say, BODY, kit.quiet_color());
            container(words).center_y(KNOWN).into()
        } else {
            kit.scroll_all(Flow::column(kit.surface_color(), connected.into_iter()))
        };

        let others = known().filter(|device| device.paired && !device.connected);
        let others = others.map(|device| (flow::key(&device.path), self.known(kit, device)));
        let add = row![
            kit.sized(Icon::Plus, kit.quiet_color(), 16.0),
            kit.words(fl!("panel-hub-bt-add"), BODY, kit.text())
        ];
        let add = known_row(kit, add.spacing(10), Message::Settings("bluetooth"));
        let others = is_on.then(|| {
            let all = others.chain([(0, add)]);
            kit.scroll_all(Flow::column(kit.surface_color(), all))
        });
        let turn = button(kit.switch(is_on))
            .on_press(Message::Change(Change::Bluetooth(!is_on)))
            .padding(0)
            .style(|_: &Theme, _| button::Style::default());
        let title = head(
            kit,
            fl!("panel-hub-bt-not-connected"),
            None,
            Some(turn.into()),
        );
        let room = self.panel.hub.room().width - APART;
        row![
            column![
                head(kit, fl!("panel-hub-bt-connected"), None, None),
                connected
            ]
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
        let sign = Sign {
            kit,
            icon: device.icon,
            is_on: !self.is_busy(device),
            size: SIGN,
            symbol: 18.0,
        };
        let is_low = |percent| f64::from(percent) <= power::LOW;
        let (say, ink) = match device.battery {
            _ if self.is_busy(device) => (fl!("panel-hub-bt-disconnecting"), kit.quiet_color()),
            _ if self.hub.device.as_ref() == Some(&device.path) => {
                (fl!("panel-hub-bt-disconnect"), kit.quiet_color())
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
            None => kit.words(fl!("panel-hub-bt-no-battery"), SMALL, kit.quiet_color()),
        };
        let content = row![Element::from(sign), column![top, below].width(Length::Fill)]
            .spacing(12)
            .align_y(Alignment::Center);
        let press = Press::new(
            container(content).center_y(CONNECTED),
            Message::Change(Change::Device(device.clone())),
        );
        pointed(press, device)
    }

    fn known(&self, kit: Colors, device: &Device) -> Element<'_, Message> {
        let say = if self.is_busy(device) {
            fl!("panel-hub-bt-connecting")
        } else if self.hub.device.as_ref() == Some(&device.path) {
            fl!("panel-hub-bt-connect")
        } else {
            String::new()
        };
        let room = (self.panel.hub.room().width - APART) * (1.0 - LEFT) - REACH - 26.0;
        let room = room - kit.width(&say, SMALL) - 10.0;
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
    wide_button(kit, content, (KNOWN, REACH), message).into()
}

/// Tells when the pointer is on this device.
fn pointed<'a>(content: impl Into<Element<'a, Message>>, device: &Device) -> Element<'a, Message> {
    mouse_area(content)
        .on_enter(Message::PointDevice(Some(device.path.clone())))
        .on_exit(Message::PointDevice(None))
        .into()
}
