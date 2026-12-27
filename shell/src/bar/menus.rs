//! The menus of the applets.

use std::time::Duration;

use bluecosm_shell::{
    almanac::Month,
    desk::Wish,
    kit::{Colors, End, Icon},
    panel::{Applet, Edge, Place},
    power::{Battery, Flow, Mode},
    quick_menu::{List, WIDTH},
    quiet,
    sound::Direction,
};
use iced::{Element, widget::space};
use jiff::ToSpan as _;

use super::{Bar, Message};

pub const DAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
/// Between a menu and the edge of its island
const PAD: f32 = 6.0;

impl Bar {
    /// The menu of an applet and how wide it is. None if it has none.
    pub fn menu(&self, applet: Applet) -> Option<(Element<'_, Message>, f32)> {
        let kit = self.kit;
        let of_quick = |list| {
            let list = self.quick.only(kit, list)?.map(Message::Quick);
            Some((self.framed(kit, vec![list]), 300.0))
        };
        match applet {
            Applet::QuickMenu => Some((self.quick.view(kit).map(Message::Quick), WIDTH)),
            // It has more than a menu, see `hub`
            Applet::Centre => None,
            Applet::DateTime => Some((self.calendar(kit), 300.0)),
            Applet::Network => of_quick(List::Wifi),
            Applet::Bluetooth => of_quick(List::Bluetooth),
            Applet::Sound => {
                let volume = self.quick.sound.volume()?;
                let is_muted = self.quick.sound.muted(Direction::Output) == Some(true);
                let slider = kit.slider(volume, 100, !is_muted, |volume| {
                    Message::Quick(bluecosm_shell::quick_menu::Message::Volume(volume))
                });
                let icon = if is_muted { Icon::Muted } else { Icon::Volume };
                let line = kit.line(icon, Some(Message::Mute), slider, None);
                let devices = self.quick.only(kit, List::Outputs)?.map(Message::Quick);
                Some((
                    self.framed(kit, vec![line, kit.separator(), devices]),
                    360.0,
                ))
            }
            Applet::StatusArea => Some((self.program_menu(), 280.0)),
            Applet::Tiling => Some((self.tiling(), 300.0)),
            Applet::InputSource => {
                let rows = self.sources.iter().enumerate().map(|(index, source)| {
                    let known = self.layouts.iter().find(|layout| layout.source == *source);
                    // Its short name if nobody knows a better one
                    let name = known.map_or(&source.layout, |layout| &layout.name);
                    let choose = Message::ChooseSource(index);
                    kit.choice(name, index == self.source, End::Empty, choose)
                });
                let settings = Message::Settings("keyboard");
                let list = kit.list(rows.collect(), "Keyboard settings", settings, None);
                Some((self.framed(kit, vec![list]), 260.0))
            }
            Applet::Notifications => Some((self.notifications(), 340.0)),
            Applet::Clipboard => Some((self.clipboard(), 320.0)),
            Applet::Battery => Some((self.battery(self.batteries.own.as_ref()?), 300.0)),
            Applet::Power => Some((self.power(), 240.0)),
            Applet::WindowName => {
                let window = self.desk.windows.iter().find(|window| window.is_active)?;
                let close = Message::Wish(Wish::Close(window.id.clone()));
                let rows = vec![kit.menu_row(Icon::Close, "Close this window", None, close)];
                Some((self.framed(kit, rows), 240.0))
            }
            Applet::SystemLoad => {
                let load = &self.load;
                let gigabytes = |bytes: u64| bytes as f64 / f64::from(1 << 30);
                let used = gigabytes(load.memory_used);
                let memory = format!("{used:.1} of {:.1} GB", gigabytes(load.memory_all));
                let processor = format!("{:.0} %", load.processor * 100.0);
                let rows = vec![
                    kit.menu_told(Icon::Activity, "Processor", processor),
                    kit.menu_part(load.processor),
                    kit.menu_told(Icon::Layers, "Memory", memory),
                    kit.menu_part(load.memory),
                ];
                Some((self.framed(kit, rows), 300.0))
            }
            _ => None,
        }
    }

    /// The rows of a menu. In the middle a line sets them apart from the applets. Elsewhere the shape of
    /// the island does.
    pub fn framed<'a>(
        &self,
        kit: Colors,
        mut rows: Vec<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let place = match self.panel.edge {
            Edge::Top => 0,
            Edge::Bottom => rows.len(),
        };
        let mut open = self.screens.iter().filter_map(|screen| screen.menu);
        let apart = if open.any(|menu| menu.place == Place::Middle) {
            kit.separator()
        } else {
            space().height(PAD).into()
        };
        rows.insert(place, apart);
        kit.menu(rows, self.panel.edge)
    }

    fn calendar(&self, kit: Colors) -> Element<'_, Message> {
        let today = self.time.date();
        let first = today.first_of_month();
        let first = first.checked_add(self.months.months()).unwrap_or(first);
        let before = first.weekday().to_monday_zero_offset() as usize;
        let month = kit.month(Month {
            name: first.strftime("%B %Y").to_string(),
            days: std::array::from_fn(|index| DAYS[(self.first_day + index) % 7]),
            before: (before + 7 - self.first_day) % 7,
            length: first.days_in_month() as usize,
            chosen: (self.months == 0).then_some(today.day() as usize),
            earlier: Message::Month(-1),
            later: Message::Month(1),
            // A click on a day goes back to today
            pick: |_| Message::Month(0),
        });
        let day = self.formats.day_of_week(self.time.datetime());
        let settings = Message::Settings("time");
        let settings = kit.menu_row(Icon::Settings, "Time settings", None, settings);
        let rows = vec![kit.menu_title(day), month, kit.separator(), settings];
        self.framed(kit, rows)
    }

    fn tiling(&self) -> Element<'_, Message> {
        let kit = self.kit;
        let mut rows = vec![kit.menu_title("Tile windows")];
        for space in &self.desk.workspaces {
            let tile = Message::Wish(Wish::Tile(space.id.clone(), !space.is_tiled));
            let name = format!("Workspace {}", space.name);
            let icon = if space.is_tiled {
                Icon::Tiled
            } else {
                Icon::Window
            };
            rows.push(kit.menu_row(icon, name, Some(kit.switch(space.is_tiled)), tile));
        }
        self.framed(kit, rows)
    }

    fn notifications(&self) -> Element<'_, Message> {
        let kit = self.kit;
        let is_on = self.quiet.is_on;
        let turn = Message::Quiet((!is_on).then_some(quiet::Length::Open));
        let switch = Some(kit.switch(is_on));
        let mut rows = vec![kit.menu_row(Icon::DoNotDisturb, "Do Not Disturb", switch, turn)];
        if is_on {
            let until = match self.quiet.until {
                Some(until) => format!("Until {}", quiet::clock(until)),
                None => "Until you turn it off".to_owned(),
            };
            rows.push(kit.menu_remark(until));
        } else {
            for (name, length) in [
                ("For an hour", quiet::Length::Hour),
                ("Until the morning", quiet::Length::Morning),
            ] {
                let turn = Message::Quiet(Some(length));
                rows.push(kit.menu_row(Icon::Clock, name, None, turn));
            }
        }
        rows.push(kit.separator());
        rows.extend(self.note_rows());
        let settings = Message::Settings("notifications");
        rows.push(kit.menu_row(Icon::Settings, "Notification settings", None, settings));
        self.framed(kit, rows)
    }

    fn battery(&self, battery: &Battery) -> Element<'_, Message> {
        let kit = self.kit;
        let words = match (battery.flow, battery.left) {
            (Flow::Discharging, Some(left)) => format!("{} left", length(left)),
            (Flow::Discharging, None) => "On battery".to_owned(),
            (Flow::Charging, Some(left)) => format!("Full in {}", length(left)),
            (Flow::Charging, None) => "Charging".to_owned(),
            (Flow::Full, _) => "Full".to_owned(),
            (Flow::Waiting, _) => "Plugged in, not charging".to_owned(),
        };
        let percent = format!("{:.0} %", battery.percent);
        let mut rows = vec![
            kit.menu_told(Icon::Battery, words, percent),
            kit.menu_part(battery.percent as f32 / 100.0),
        ];
        if let Some(power) = &self.quick.system.power
            && power.modes.len() > 1
        {
            let steps = power.modes.iter().map(|mode| {
                let name = match mode {
                    Mode::Saver => "Saver",
                    Mode::Balanced => "Balanced",
                    Mode::Performance => "Fast",
                };
                kit.step(name, *mode == power.mode, Message::PowerMode(*mode))
            });
            rows.push(kit.arranging_steps(steps.collect()));
        }
        for gadget in &self.batteries.gadgets {
            let percent = format!("{:.0} %", gadget.percent);
            rows.push(kit.menu_told(gadget.icon, gadget.name.as_str(), percent));
        }
        rows.push(kit.separator());
        let settings = Message::Settings("power");
        rows.push(kit.menu_row(Icon::Settings, "Power settings", None, settings));
        self.framed(kit, rows)
    }

    fn power(&self) -> Element<'_, Message> {
        let kit = self.kit;
        let row = |icon, name, command| kit.menu_row(icon, name, None, Message::Start(command));
        self.framed(
            kit,
            vec![
                row(Icon::Lock, "Lock", &["loginctl", "lock-session"]),
                row(Icon::Dark, "Sleep", &["systemctl", "suspend"]),
                kit.separator(),
                // COSMIC asks before it does any of these
                row(Icon::LogOut, "Log out…", &["cosmic-osd", "log-out"]),
                row(Icon::Restart, "Restart…", &["cosmic-osd", "restart"]),
                row(Icon::Power, "Shut down…", &["cosmic-osd", "shutdown"]),
            ],
        )
    }
}

/// "3 h 20 min"
fn length(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}
