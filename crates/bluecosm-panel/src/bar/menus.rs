//! The menus of the applets.

use std::time::Duration;

use bluecosm_core::desktop::panel::{Applet, Edge};
use bluecosm_core::hardware::power::{Battery, Flow, Mode};
use bluecosm_core::locale::quiet;
use bluecosm_shell::fl;
use bluecosm_ui::kit::{Colors, Density, End, Icon};
use bluecosm_ui::services::desk::Wish;
use bluecosm_ui::services::quick_menu::{self, List};
use bluecosm_ui::services::sound::Direction;
use bluecosm_ui::widgets::almanac::Month;
use bluecosm_ui::widgets::tile::Stadium;
use iced::{
    Alignment, Background, Color, Element, Length, Theme, border,
    widget::{button, column, container, row, space, text},
};
use jiff::ToSpan as _;

use super::{Bar, Message};

/// Between a menu and the edge of its island
const PAD: f32 = 6.0;

#[derive(Debug, Clone, Copy)]
struct SideMetrics {
    left_width: f32,
    notes_width: f32,
    clips_width: f32,
    pad: f32,
    sec_gap: f32,
    row_py: f32,
    tile_w: f32,
    tile_h: f32,
    tile_icon: f32,
}

impl SideMetrics {
    const fn of(density: Density) -> Self {
        match density {
            Density::Compact => Self {
                left_width: 272.0,
                notes_width: 324.0,
                clips_width: 304.0,
                pad: 12.0,
                sec_gap: 10.0,
                row_py: 4.0,
                tile_w: 41.0,
                tile_h: 28.0,
                tile_icon: 14.5,
            },
            Density::Standard => Self {
                left_width: 292.0,
                notes_width: 344.0,
                clips_width: 324.0,
                pad: 14.0,
                sec_gap: 14.0,
                row_py: 6.0,
                tile_w: 46.0,
                tile_h: 32.0,
                tile_icon: 15.0,
            },
            Density::Spacious => Self {
                left_width: 318.0,
                notes_width: 372.0,
                clips_width: 352.0,
                pad: 18.0,
                sec_gap: 18.0,
                row_py: 8.0,
                tile_w: 52.0,
                tile_h: 36.0,
                tile_icon: 16.0,
            },
        }
    }
}

impl Bar {
    /// The menu of an applet and how wide it is. None if it has none.
    pub fn menu(&self, applet: Applet) -> Option<(Element<'_, Message>, f32)> {
        let kit = self.menu_kit;
        let m = SideMetrics::of(kit.density());
        let of_quick = |list| {
            let list = self.quick.only(kit, list)?.map(Message::Quick);
            Some((self.framed(kit, vec![list]), 300.0))
        };
        match applet {
            Applet::QuickMenu => Some((
                self.quick.view(kit).map(Message::Quick),
                quick_menu::width(kit),
            )),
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
            Applet::Tiling => Some((self.tiling(m), m.left_width)),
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
            Applet::Notifications => Some((self.notifications(), m.notes_width)),
            Applet::Clipboard => Some((self.clipboard(), m.clips_width)),
            Applet::Battery => Some((self.battery(self.batteries.own.as_ref()?), 300.0)),
            Applet::Power => Some((self.power(), 240.0)),
            Applet::WindowName => {
                let window = self.desk.windows.iter().find(|window| window.is_active)?;
                let close = Message::Wish(Wish::Close(window.id.clone()));
                let rows = vec![kit.menu_row(Icon::Close, fl!("panel-close-window"), None, close)];
                Some((self.framed(kit, rows), 240.0))
            }
            Applet::SystemLoad => Some((self.system_load(m), m.left_width)),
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

    fn system_load(&self, m: SideMetrics) -> Element<'_, Message> {
        let kit = self.menu_kit;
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
        let block = |icon: Icon, title: String, value: String, part: f32| {
            let header = row![
                kit.sized(icon, kit.text(), 15.0),
                kit.words(title, 12.5, kit.text()),
                space().width(Length::Fill),
                kit.words(value, 12.0, kit.quiet_color()),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            column![header, kit.menu_meter(part)].spacing(8)
        };
        let content = column![
            block(
                Icon::Processor,
                fl!("panel-load-processor"),
                processor,
                load.processor,
            ),
            block(Icon::Memory, fl!("panel-load-memory"), memory, load.memory),
        ]
        .spacing(m.sec_gap);
        container(content).padding(m.pad).width(Length::Fill).into()
    }

    fn tiling(&self, m: SideMetrics) -> Element<'_, Message> {
        let kit = self.menu_kit;
        let spacious = kit.density() == Density::Spacious;
        let mut ws_rows = column![].spacing(m.row_py);
        for ws in &self.desk.workspaces {
            let dot_color = if ws.is_active {
                kit.accent_color()
            } else {
                Color::TRANSPARENT
            };
            let dot =
                container(space().width(6).height(6)).style(move |_: &Theme| container::Style {
                    background: Some(Background::Color(dot_color)),
                    border: border::rounded(3.0),
                    ..container::Style::default()
                });
            let name = fl!("panel-workspace-name", name = ws.name.as_str());
            let title = text(name)
                .size(kit.text_size(12.5))
                .font(if ws.is_active {
                    kit.strong()
                } else {
                    kit.font()
                })
                .color(kit.text())
                .wrapping(text::Wrapping::None);
            let mut label_col = column![title].spacing(2);
            if spacious {
                let mut apps: Vec<&str> = Vec::new();
                for window in self.desk.windows_on(&ws.id) {
                    let app = window.app.trim();
                    if !app.is_empty() && !apps.contains(&app) {
                        apps.push(app);
                        if apps.len() == 3 {
                            break;
                        }
                    }
                }
                let subtitle = if apps.is_empty() {
                    fl!("panel-workspace-empty")
                } else {
                    apps.join(", ")
                };
                let room = (m.left_width - m.pad * 2.0 - m.tile_w - 30.0).max(60.0);
                let subtitle = kit.fit_in(&subtitle, 11.0, room, kit.font());
                label_col = label_col.push(kit.words(subtitle, 11.0, kit.quiet_color()));
            }
            let go = button(row![dot, label_col].spacing(10).align_y(Alignment::Center))
                .on_press(Message::Wish(Wish::Go(ws.id.clone())))
                .padding([4, 4])
                .width(Length::Fill)
                .style(move |_: &Theme, status| button::Style {
                    background: (status != button::Status::Active)
                        .then(|| Background::Color(kit.hover_color())),
                    border: border::rounded(8.0),
                    text_color: kit.text(),
                    ..button::Style::default()
                });

            let toggle = Stadium {
                kit,
                icon: if ws.is_tiled {
                    Icon::Tiled
                } else {
                    Icon::Window
                },
                is_on: ws.is_tiled,
                use_accent: true,
                width: m.tile_w,
                height: m.tile_h,
                icon_size: m.tile_icon,
                active_radius: 10.0,
                label: None,
                press: Message::Wish(Wish::Tile(ws.id.clone(), !ws.is_tiled)),
                secondary: None,
                removes: false,
            };

            ws_rows = ws_rows.push(row![go, toggle].spacing(10).align_y(Alignment::Center));
        }

        let mut content = column![ws_rows].spacing((m.sec_gap - 4.0).max(8.0));
        if self.desk.workspaces.len() > 1 {
            let line = container(space().width(Length::Fill).height(1))
                .style(move |_: &Theme| container::Style::default().background(kit.line_color()));
            let action = |label: String, strong: bool, tiled: bool| {
                let color = if strong {
                    kit.text()
                } else {
                    kit.quiet_color()
                };
                button(kit.words(label, 12.0, color))
                    .on_press(Message::TileAll(tiled))
                    .padding([4, 6])
                    .style(move |_: &Theme, status| button::Style {
                        background: (status != button::Status::Active)
                            .then(|| Background::Color(kit.hover_color())),
                        border: border::rounded(6.0),
                        text_color: color,
                        ..button::Style::default()
                    })
            };
            let footer = row![
                action(fl!("panel-tiling-tile-all"), true, true),
                space().width(Length::Fill),
                action(fl!("panel-tiling-float-all"), false, false),
            ]
            .align_y(Alignment::Center);
            content = content.push(line).push(footer);
        }
        container(content).padding(m.pad).width(Length::Fill).into()
    }

    fn notifications(&self) -> Element<'_, Message> {
        let kit = self.menu_kit;
        let is_on = self.quiet.is_on;
        let turn = Message::Quiet((!is_on).then_some(quiet::Length::Open));
        let toggle_label = if is_on {
            fl!("panel-dnd-on")
        } else {
            fl!("panel-dnd-off")
        };
        let pill = Some(kit.menu_pill_toggle(toggle_label, is_on, turn.clone()));
        let icon = if is_on {
            Icon::DoNotDisturb
        } else {
            Icon::Bell
        };
        let mut rows = vec![kit.menu_row(icon, fl!("panel-dnd"), pill, turn)];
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
