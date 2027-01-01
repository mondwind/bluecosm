//! The menus of the applets.

use std::time::Duration;

use bluecosm_core::desktop::panel::{Applet, Edge};
use bluecosm_core::hardware::power::{Battery, Flow, Mode};
use bluecosm_core::locale::quiet;
use bluecosm_shell::fl;
use bluecosm_ui::kit::{Colors, End, Icon};
use bluecosm_ui::services::desk::Wish;
use bluecosm_ui::services::quick_menu::{List, WIDTH};
use bluecosm_ui::services::sound::Direction;
use bluecosm_ui::widgets::almanac::Month;
use iced::{Element, widget::space};
use jiff::ToSpan as _;

use super::{Bar, Message};

/// Between a menu and the edge of its island
const PAD: f32 = 6.0;

impl Bar {
    /// The menu of an applet and how wide it is. None if it has none.
    pub fn menu(&self, applet: Applet) -> Option<(Element<'_, Message>, f32)> {
        let kit = self.menu_kit;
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
                    Message::Quick(bluecosm_ui::services::quick_menu::Message::Volume(volume))
                });
                let icon = Icon::of_volume(volume, is_muted);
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
                let list = kit.list(
                    rows.collect(),
                    fl!("panel-keyboard-settings"),
                    settings,
                    None,
                );
                Some((self.framed(kit, vec![list]), 260.0))
            }
            Applet::Notifications => Some((self.notifications(), 340.0)),
            Applet::Clipboard => Some((self.clipboard(), 320.0)),
            Applet::Battery => Some((self.battery(self.batteries.own.as_ref()?), 300.0)),
            Applet::Power => Some((self.power(), 240.0)),
            Applet::WindowName => {
                let window = self.desk.windows.iter().find(|window| window.is_active)?;
                let close = Message::Wish(Wish::Close(window.id.clone()));
                let rows = vec![kit.menu_row(Icon::Close, fl!("panel-close-window"), None, close)];
                Some((self.framed(kit, rows), 240.0))
            }
            Applet::SystemLoad => {
                let load = &self.load;
                let gigabytes = |bytes: u64| bytes as f64 / f64::from(1 << 30);
                let used = self
                    .formats
                    .number((gigabytes(load.memory_used) * 10.0).round() as i64, 1);
                let total = self
                    .formats
                    .number((gigabytes(load.memory_all) * 10.0).round() as i64, 1);
                let memory = fl!(
                    "panel-load-memory-value",
                    used = used.as_str(),
                    total = total.as_str()
                );
                let processor = format!(
                    "{} %",
                    self.formats
                        .number((load.processor * 100.0).round() as i64, 0)
                );
                let rows = vec![
                    kit.menu_told(Icon::Processor, fl!("panel-load-processor"), processor),
                    kit.menu_part(load.processor),
                    kit.menu_told(Icon::Memory, fl!("panel-load-memory"), memory),
                    kit.menu_part(load.memory),
                ];
                Some((self.framed(kit, rows), 300.0))
            }
            _ => None,
        }
    }

    /// The rows of a menu. The shape of the island sets them apart from the applets.
    pub fn framed<'a>(
        &self,
        kit: Colors,
        mut rows: Vec<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let place = match self.panel.edge {
            Edge::Top => 0,
            Edge::Bottom => rows.len(),
        };
        rows.insert(place, space().height(PAD).into());
        kit.menu(rows, self.panel.edge)
    }

    fn calendar(&self, kit: Colors) -> Element<'_, Message> {
        let today = self.time.date();
        let first = today.first_of_month();
        let first = first.checked_add(self.months.months()).unwrap_or(first);
        let before = first.weekday().to_monday_zero_offset() as usize;
        let month = kit.month(Month {
            name: self.formats.month_year(first),
            days: self.formats.short_weekdays(self.first_day),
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
        let settings = kit.menu_row(Icon::Settings, fl!("panel-time-settings"), None, settings);
        let rows = vec![kit.menu_title(day), month, kit.separator(), settings];
        self.framed(kit, rows)
    }

    fn tiling(&self) -> Element<'_, Message> {
        let kit = self.menu_kit;
        let mut rows = vec![kit.menu_title(fl!("panel-tiling-title"))];
        for space in &self.desk.workspaces {
            let tile = Message::Wish(Wish::Tile(space.id.clone(), !space.is_tiled));
            let name = fl!("panel-workspace-name", name = space.name.as_str());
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
        let kit = self.menu_kit;
        let is_on = self.quiet.is_on;
        let turn = Message::Quiet((!is_on).then_some(quiet::Length::Open));
        let switch = Some(kit.switch(is_on));
        let mut rows = vec![kit.menu_row(Icon::DoNotDisturb, fl!("panel-dnd"), switch, turn)];
        if is_on {
            let until = match self.quiet.until {
                Some(until) => {
                    let time = quiet::clock(until, &self.formats);
                    fl!("panel-dnd-until", time = time.as_str())
                }
                None => fl!("panel-dnd-until-off"),
            };
            rows.push(kit.menu_remark(until));
        } else {
            for (name, length) in [
                (fl!("panel-dnd-for-hour"), quiet::Length::Hour),
                (fl!("panel-dnd-until-morning"), quiet::Length::Morning),
            ] {
                let turn = Message::Quiet(Some(length));
                rows.push(kit.menu_row(Icon::Clock, name, None, turn));
            }
        }
        rows.push(kit.separator());
        rows.extend(self.note_rows());
        let settings = Message::Settings("notifications");
        rows.push(kit.menu_row(
            Icon::Settings,
            fl!("panel-notification-settings"),
            None,
            settings,
        ));
        self.framed(kit, rows)
    }

    fn battery(&self, battery: &Battery) -> Element<'_, Message> {
        let kit = self.menu_kit;
        let words = match (battery.flow, battery.left) {
            (Flow::Discharging, Some(left)) => {
                let duration = length(left, &self.formats);
                fl!("panel-battery-left", duration = duration.as_str())
            }
            (Flow::Discharging, None) => fl!("panel-battery-discharging"),
            (Flow::Charging, Some(left)) => {
                let duration = length(left, &self.formats);
                fl!("panel-battery-full-in", duration = duration.as_str())
            }
            (Flow::Charging, None) => fl!("panel-battery-charging"),
            (Flow::Full, _) => fl!("panel-battery-full"),
            (Flow::Waiting, _) => fl!("panel-battery-not-charging"),
        };
        let percent = format!(
            "{} %",
            self.formats.number(battery.percent.round() as i64, 0)
        );
        let mut rows = vec![
            kit.menu_told(battery.icon(), words, percent),
            kit.menu_part(battery.percent as f32 / 100.0),
        ];
        if let Some(power) = &self.quick.system.power
            && power.modes.len() > 1
        {
            let steps = power.modes.iter().map(|mode| {
                let name = match mode {
                    Mode::Saver => fl!("panel-power-mode-saver"),
                    Mode::Balanced => fl!("panel-power-mode-balanced"),
                    Mode::Performance => fl!("panel-power-mode-fast"),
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
        rows.push(kit.menu_row(Icon::Settings, fl!("panel-power-settings"), None, settings));
        self.framed(kit, rows)
    }

    fn power(&self) -> Element<'_, Message> {
        let kit = self.menu_kit;
        let row = |icon, name, command| kit.menu_row(icon, name, None, Message::Start(command));
        self.framed(
            kit,
            vec![
                row(
                    Icon::Lock,
                    fl!("panel-power-lock"),
                    &["loginctl", "lock-session"],
                ),
                row(
                    Icon::Dark,
                    fl!("panel-power-sleep"),
                    &["systemctl", "suspend"],
                ),
                kit.separator(),
                // COSMIC asks before it does any of these
                row(
                    Icon::LogOut,
                    fl!("panel-power-logout"),
                    &["cosmic-osd", "log-out"],
                ),
                row(
                    Icon::Restart,
                    fl!("panel-power-restart"),
                    &["cosmic-osd", "restart"],
                ),
                row(
                    Icon::Power,
                    fl!("panel-power-shutdown"),
                    &["cosmic-osd", "shutdown"],
                ),
            ],
        )
    }
}

/// "3 h 20 min"
fn length(time: Duration, formats: &bluecosm_core::locale::region::Formats) -> String {
    let minutes = time.as_secs() / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => {
            let shown = formats.number(minutes as i64, 0);
            fl!("panel-duration-min", minutes = shown.as_str())
        }
        (hours, minutes) => {
            let h = formats.number(hours as i64, 0);
            let m = formats.number(minutes as i64, 0);
            fl!(
                "panel-duration-hours-min",
                hours = h.as_str(),
                minutes = m.as_str()
            )
        }
    }
}
