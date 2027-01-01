//! How each applet looks in the panel, and the islands that they are in.

use bluecosm_core::desktop::panel::{Applet, Place};
use bluecosm_core::hardware::power::Battery;
use bluecosm_shell::{
    fl,
    i18n::{applet_label, spot_label},
};
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::services::sound::Direction;
use bluecosm_ui::widgets::applets::{Sign, Space, with_wheel};
use bluecosm_ui::widgets::hub::{Spot, Tab};
use bluecosm_ui::widgets::islands::{HEIGHT, Island, Item, Open};
use bluecosm_ui::widgets::window_lines::Line;
use iced::{Element, Rectangle, widget::row};

use super::{Bar, Message, Screen};

/// The islands, and which side of the screen they are on
const PLACES: [Place; 5] = [
    Place::FarLeft,
    Place::LeftOfCentre,
    Place::Middle,
    Place::RightOfCentre,
    Place::FarRight,
];

impl Bar {
    pub fn islands(&self, screen: &Screen) -> Vec<Island<'_, Message>> {
        let islands = PLACES.map(|place| {
            let menu = screen.menu_at(place, self.now);
            let open = menu.map_or(Open::default(), |(_, open)| open);
            let menu = menu.map(|(menu, _)| menu);
            // Above a window in full screen, there is only what is new
            let mut items = if screen.is_raised && place != Place::Middle {
                Vec::new()
            } else {
                self.items(screen, place, place)
            };
            for (index, item) in items.iter_mut().enumerate() {
                item.is_apart = match item.applet {
                    Applet::QuickMenu => index > 0,
                    _ => index == 1 && place == Place::FarLeft,
                };
            }
            // They come along with the quick menu, so the other island has room for a name
            let quick_menu = self.panel.place_of(Applet::QuickMenu);
            let quick_menu = quick_menu.filter(|place| *place != Place::WithMenu);
            let has_extras =
                place != Place::Middle && quick_menu.is_none_or(|quick_menu| quick_menu == place);
            let extras = match menu {
                Some(_) if has_extras => self.items(screen, Place::WithMenu, place),
                _ => Vec::new(),
            };
            let name = match menu {
                Some(menu) if place != Place::Middle => applet_label(menu.applet),
                _ => String::new(),
            };
            let cover = self.panel.opacity as f32 / 100.0;
            let radius = if place == Place::Middle { 22.0 } else { 20.0 };
            let paint = self.kit.paint(self.menu_kit, cover, radius);
            Island {
                place,
                name,
                items,
                extras,
                menu: menu.and_then(|menu| {
                    let note = self.pops.opened.as_ref();
                    let (content, width) = match (menu.applet, note) {
                        (Applet::Centre, Some(note)) => self.note_menu(note),
                        (Applet::Centre, None) => self.hub(open.wide),
                        (applet, _) => self.menu(applet)?,
                    };
                    let several = match menu.applet {
                        Applet::Centre => usize::from(note.is_some()),
                        Applet::StatusArea => self.tray.menus,
                        _ => 0,
                    };
                    Some((content, (menu.applet, several), width))
                }),
                shared: (place == Place::Middle && self.pops.opened.is_none())
                    .then(|| self.panel.hub.row_width()),
                open,
                follows: self.quick.is_moving()
                    || self.tray.is_moving(self.now)
                    || self.notes.is_moving(self.now),
                paint,
            }
        });
        islands.into()
    }

    /// The applets of a place, whose menus open in the island at `host`
    pub fn items(&self, screen: &Screen, place: Place, host: Place) -> Vec<Item<'_, Message>> {
        let applets = self.panel.at(place).iter();
        let items = applets.filter_map(|applet| {
            let content = self.face(screen, *applet, host)?;
            let content = if self.arranges && !applet.is_fixed() {
                let is_chosen = self.chosen == Some(*applet);
                self.kit.draggable(content, is_chosen)
            } else {
                content
            };
            Some(Item {
                applet: *applet,
                content,
                is_apart: false,
            })
        });
        items.collect()
    }

    /// None if there is nothing to show, such as the battery of a computer that has none
    fn face(&self, screen: &Screen, applet: Applet, host: Place) -> Option<Element<'_, Message>> {
        let window = screen.window;
        let is_open = screen
            .menu
            .is_some_and(|menu| menu.applet == applet && !self.arranges)
            && screen.open.at(self.now).is_out();
        let press = Message::Open(window, host, applet);
        let plain = |signs| {
            let ink = self.kit.accent_ink(is_open);
            Some(self.kit.applet(signs, ink, is_open, press.clone()))
        };
        let starts = |command: &'static [&'static str]| {
            let press = if self.arranges {
                press.clone()
            } else {
                Message::Start(command)
            };
            let signs = vec![Sign::Icon(applet.icon())];
            Some(self.kit.applet(signs, self.kit.text(), false, press))
        };
        let with_text = |icon: Icon, words: String| {
            let mut signs = vec![Sign::Icon(icon)];
            if self.panel.shows_text(applet) && !words.is_empty() {
                signs.push(Sign::Words(words));
            }
            signs
        };
        let system = &self.quick.system;
        match applet {
            Applet::Workspaces => Some(self.spaces(screen)),
            Applet::Centre => Some(self.middle(screen)),
            Applet::QuickMenu => {
                let mut signs = Vec::new();
                if let Some(icon) = system.network_icon() {
                    signs.push(Sign::Icon(icon));
                }
                if let Some(icon) = self.volume_icon() {
                    signs.push(Sign::Icon(icon));
                }
                if let Some(battery) = &self.batteries.own {
                    signs.push(battery_sign(battery));
                }
                if signs.is_empty() {
                    signs.push(Sign::Icon(Icon::Sliders));
                }
                plain(signs)
            }
            Applet::Applications => starts(&["cosmic-app-library"]),
            Applet::Launcher => starts(&["cosmic-launcher"]),
            Applet::Overview => starts(&["cosmic-workspaces"]),
            Applet::AppList => self.windows(false),
            Applet::Minimized => self.windows(true),
            Applet::Tiling => {
                let space = self.desk.active_on(&screen.display)?;
                let (icon, words) = if space.is_tiled {
                    (Icon::Tiled, fl!("panel-tiling-tiled"))
                } else {
                    (Icon::Window, fl!("panel-tiling-floating"))
                };
                plain(with_text(icon, words))
            }
            Applet::InputSource => {
                // With one there is nothing to choose
                if self.sources.len() < 2 && !self.arranges {
                    return None;
                }
                let source = self.sources.get(self.source)?;
                let name = source.layout.chars().take(2).collect::<String>();
                plain(vec![Sign::Words(name.to_uppercase())])
            }
            Applet::DateTime => plain(vec![Sign::Words(self.date_and_time())]),
            Applet::Notifications => {
                let icon = if self.quiet.is_on {
                    Icon::DoNotDisturb
                } else {
                    Icon::Bell
                };
                let held = self.quiet.held;
                let words = if held > 0 {
                    held.to_string()
                } else {
                    String::new()
                };
                let mut signs = with_text(icon, words);
                if !self.notes.inbox.is_empty() {
                    signs[0] = Sign::New(icon);
                }
                plain(signs)
            }
            Applet::Network => {
                let wifi = system.wifi.as_ref();
                let name = wifi.and_then(|wifi| wifi.connected.clone().filter(|_| wifi.on));
                let icon = system.network_icon().unwrap_or(Icon::Ethernet);
                plain(with_text(icon, name.unwrap_or_default()))
            }
            Applet::Bluetooth => {
                let bluetooth = system.bluetooth.as_ref()?;
                if bluetooth.adapters.is_empty() {
                    return None;
                }
                let connected = bluetooth.paired().find(|device| device.connected);
                let name = connected.map(|device| device.name.clone());
                let icon = match &name {
                    _ if !bluetooth.is_on() => Icon::BluetoothOff,
                    Some(_) => Icon::BluetoothConnected,
                    None => Icon::Bluetooth,
                };
                plain(with_text(icon, name.unwrap_or_default()))
            }
            Applet::Sound => {
                let words = format!("{} %", self.quick.sound.volume()?);
                let face = plain(with_text(self.volume_icon()?, words))?;
                let turn = |by: f32| Message::Volume((by * 5.0).round() as i32);
                Some(with_wheel(face, turn))
            }
            Applet::Battery => {
                let battery = self.batteries.own.as_ref()?;
                let mut signs = with_text(battery.icon(), format!("{:.0} %", battery.percent));
                signs[0] = battery_sign(battery);
                plain(signs)
            }
            Applet::Power => plain(vec![Sign::Icon(Icon::Power)]),
            Applet::WindowName => {
                let window = self.desk.windows.iter().find(|window| window.is_active)?;
                let title = self.kit.shortened(&window.title, 190.0);
                let mut signs = Vec::new();
                if let Some(Some(picture)) = self.pictures.get(&window.app) {
                    signs.push(Sign::Picture(picture));
                }
                signs.push(Sign::Words(title));
                plain(signs)
            }
            Applet::SystemLoad => {
                let words = format!("{:.0} %", self.load.processor * 100.0);
                plain(with_text(Icon::Activity, words))
            }
            Applet::StayAwake => {
                let is_on = self.awake.is_some();
                let press = if self.arranges { press } else { Message::Awake };
                let words = if is_on {
                    fl!("panel-awake-on")
                } else {
                    String::new()
                };
                let signs = with_text(Icon::Coffee, words);
                let ink = self.kit.accent_ink(is_on);
                Some(self.kit.applet(signs, ink, is_on, press))
            }
            Applet::Accessibility => {
                let press = if self.arranges {
                    press
                } else {
                    Message::Settings("accessibility")
                };
                let signs = vec![Sign::Icon(Icon::Accessibility)];
                Some(self.kit.applet(signs, self.kit.text(), false, press))
            }
            Applet::StatusArea => self.status_area(window, host, is_open),
            Applet::Clipboard => plain(vec![Sign::Icon(applet.icon())]),
            Applet::ScreenKeyboard => {
                let is_on = self.has_keyboard;
                let press = if self.arranges {
                    press
                } else {
                    Message::ScreenKeyboard
                };
                let signs = vec![Sign::Icon(applet.icon())];
                let ink = self.kit.accent_ink(is_on);
                Some(self.kit.applet(signs, ink, is_on, press))
            }
        }
    }

    fn spaces(&self, screen: &Screen) -> Element<'_, Message> {
        let spaces = self.desk.on(&screen.display).map(|space| {
            let windows: Vec<_> = self.desk.windows_on(&space.id).collect();
            let (width, height) = (screen.size.width, screen.size.height);
            // Windows never reach into the panel, so the map leaves it out
            let taken = screen.zone as f32;
            let top = match self.panel.edge {
                bluecosm_core::desktop::panel::Edge::Top => taken,
                bluecosm_core::desktop::panel::Edge::Bottom => 0.0,
            };
            let room = (height - taken).max(1.0);
            let lines = windows.iter().filter_map(|window| {
                let area = window.areas.get(&screen.display)?;
                let part = |at: f32| at.clamp(0.0, 1.0);
                let (left, right) = (part(area.x / width), part((area.x + area.width) / width));
                let start = part((area.y - top) / room);
                let end = part((area.y + area.height - top) / room);
                Some(Line {
                    area: Rectangle {
                        x: left,
                        y: start,
                        width: right - left,
                        height: end - start,
                    },
                    is_active: window.is_active,
                    press: Message::Wish(bluecosm_ui::services::desk::Wish::Show(
                        window.id.clone(),
                    )),
                })
            });
            let shows_lines = self.panel.window_lines && space.is_active;
            Space {
                name: space.name.clone(),
                is_active: space.is_active,
                is_urgent: space.is_urgent,
                is_empty: windows.is_empty(),
                lines: if shows_lines {
                    lines.collect()
                } else {
                    Vec::new()
                },
                press: Message::Wish(bluecosm_ui::services::desk::Wish::Go(space.id.clone())),
            }
        });
        let window = screen.window;
        with_wheel(self.kit.spaces(spaces.collect()), move |by| {
            Message::Turn(window, by)
        })
    }

    /// What the closed hub shows. While it opens, all but the date and the time goes.
    pub fn clock(&self, kit: Colors, screen: &Screen) -> Element<'_, Message> {
        let hub = &self.hub;
        let setup = &self.panel.hub;
        let menu = screen.menu_at(Place::Middle, self.now);
        let menu = menu.filter(|_| self.pops.opened.is_none());
        let open = menu.map_or(0.0, |(_, open)| open.wide);
        let playing = hub.song.as_ref().filter(|song| song.is_playing);
        let song = playing.filter(|_| setup.song && setup.has(Tab::Music));
        let shows = (1.0 - 2.0 * open).max(0.0);
        let song = song.map(|song| kit.hub_song(&song.title, shows));
        let shows_timer = setup.timer && setup.has(Tab::Timer);
        let left = hub.glance().filter(|_| shows_timer);
        let has_other = setup.date || song.is_some() || left.is_some();
        let left = left.map(|left| kit.hub_left(&left, shows));

        let time = self.time.datetime();
        let mut date = self.formats.short_day(time);
        if self.extras.weekday {
            date = format!("{}  {date}", self.formats.short_weekday(time));
        }
        // The clock itself opens the calendar, and has no need to say so
        let spot = hub.spot.filter(|spot| *spot != Spot::Tab(Tab::Calendar));
        let name = spot.filter(|_| open > 0.0).map(spot_label);
        let chosen = open * hub.shows(Tab::Calendar, self.now);
        let date = kit.hub_date(date, name, (setup.date, open, chosen));
        let shows_time = setup.time || !has_other || open > 0.0;
        let time = self.formats.time(time, self.extras.seconds);
        let time = shows_time.then(|| kit.hub_time(time, chosen));
        row![]
            .push(song)
            .push(date)
            .push(time)
            .push(left)
            .align_y(iced::Alignment::Center)
            .height(HEIGHT)
            .padding([0, 12])
            .into()
    }

    fn date_and_time(&self) -> String {
        let time = self.time.datetime();
        let mut parts = Vec::new();
        if self.extras.weekday {
            parts.push(self.formats.short_weekday(time));
        }
        if self.extras.date {
            parts.push(self.formats.short_day(time));
        }
        parts.push(self.formats.time(time, self.extras.seconds));
        parts.join("  ")
    }

    /// A picture for every window, or for those that are minimized
    fn windows(&self, only_minimized: bool) -> Option<Element<'_, Message>> {
        let windows = self.desk.windows.iter();
        let mut windows = windows
            .filter(|window| window.is_minimized || !only_minimized)
            .peekable();
        windows.peek()?;
        let windows = windows.take(12).map(|window| {
            let picture = self.pictures.get(&window.app).and_then(Option::as_ref);
            let sign = picture.map_or(Sign::Icon(Icon::Window), Sign::Picture);
            let press = Message::Wish(bluecosm_ui::services::desk::Wish::Show(window.id.clone()));
            let ink = self.kit.text();
            self.kit.applet(vec![sign], ink, window.is_active, press)
        });
        Some(row(windows).spacing(1).into())
    }

    fn volume_icon(&self) -> Option<Icon> {
        let volume = self.quick.sound.volume()?;
        let is_muted = self.quick.sound.muted(Direction::Output) == Some(true);
        Some(Icon::of_volume(volume, is_muted))
    }
}

/// It stands out once the battery is low.
fn battery_sign(battery: &Battery) -> Sign<'static> {
    if battery.is_low() {
        Sign::Alert(battery.icon())
    } else {
        Sign::Icon(battery.icon())
    }
}
