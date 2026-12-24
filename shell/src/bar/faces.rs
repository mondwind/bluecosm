//! How each applet looks in the panel, and the islands that they are in.

use bluecosm_shell::{
    applets::{Sign, Space, with_wheel},
    islands::{Island, Item},
    kit::Icon,
    panel::{Applet, Place},
    sound::Direction,
    window_lines::Line,
};
use iced::{
    Element, Rectangle,
    widget::{container, row},
    window,
};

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
    pub fn islands(&self, screen: &Screen, open: f32) -> Vec<Island<'_, Message>> {
        let islands = PLACES.map(|place| {
            let menu = screen.menu.filter(|menu| menu.place == place);
            let mut items = self.items(screen, place, place);
            for (index, item) in items.iter_mut().enumerate() {
                item.is_apart = match item.applet {
                    Applet::QuickMenu => index > 0,
                    _ => index == 1 && place == Place::FarLeft,
                };
            }
            // What is always there has no need to come along
            let extras = match menu {
                Some(_) if place != Place::Middle => self.items(screen, Place::WithMenu, place),
                _ => Vec::new(),
            };
            let kit = if place == Place::Middle {
                self.kit.on_centre()
            } else {
                self.kit
            };
            let cover = if place == Place::Middle {
                1.0
            } else {
                self.panel.opacity as f32 / 100.0
            };
            let radius = if place == Place::Middle { 26.0 } else { 17.0 };
            Island {
                place,
                items,
                extras,
                menu: menu.and_then(|menu| {
                    let (content, width) = self.menu(menu.applet)?;
                    let several = match menu.applet {
                        Applet::StatusArea => self.tray.menus,
                        _ => 0,
                    };
                    Some((content, (menu.applet, several), width))
                }),
                open: if menu.is_some() { open } else { 0.0 },
                paint: kit.paint(cover, radius),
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
            && screen.open.at(self.now) > 0.0;
        let press = Message::Open(window, host, applet);
        let plain = |signs| {
            let signs = self.kit.signs(signs, self.kit.accent_ink(is_open));
            Some(self.kit.applet(signs, is_open, press.clone()))
        };
        let starts = |command: &'static [&'static str]| {
            let press = if self.arranges {
                press.clone()
            } else {
                Message::Start(command)
            };
            let signs = self
                .kit
                .signs(vec![Sign::Icon(applet.icon())], self.kit.text());
            Some(self.kit.applet(signs, false, press))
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
            Applet::Centre => Some(self.centre(window, is_open)),
            Applet::QuickMenu => {
                let mut signs = Vec::new();
                if let Some(wifi) = &system.wifi {
                    signs.push(Sign::Icon(wifi_icon(wifi.on)));
                } else if system.connections.is_some() {
                    signs.push(Sign::Icon(Icon::Ethernet));
                }
                if let Some(icon) = self.volume_icon() {
                    signs.push(Sign::Icon(icon));
                }
                if let Some(battery) = &self.batteries.own {
                    let icon = battery_icon(battery.percent, battery.is_plugged_in());
                    signs.push(Sign::Icon(icon));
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
                    (Icon::Tiled, "Tiled")
                } else {
                    (Icon::Window, "Floating")
                };
                plain(with_text(icon, words.to_owned()))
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
                let icon = wifi.map_or(Icon::Ethernet, |wifi| wifi_icon(wifi.on));
                plain(with_text(icon, name.unwrap_or_default()))
            }
            Applet::Bluetooth => {
                let bluetooth = system.bluetooth.as_ref()?;
                if bluetooth.adapters.is_empty() {
                    return None;
                }
                let connected = bluetooth.paired().find(|device| device.connected);
                let name = connected.map(|device| device.name.clone());
                plain(with_text(Icon::Bluetooth, name.unwrap_or_default()))
            }
            Applet::Sound => {
                let words = format!("{} %", self.quick.sound.volume()?);
                let face = plain(with_text(self.volume_icon()?, words))?;
                let turn = |by: f32| Message::Volume((by * 5.0).round() as i32);
                Some(with_wheel(face, turn))
            }
            Applet::Battery => {
                let battery = self.batteries.own.as_ref()?;
                let icon = battery_icon(battery.percent, battery.is_plugged_in());
                plain(with_text(icon, format!("{:.0} %", battery.percent)))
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
                let words = if is_on { "Awake" } else { "" };
                let signs = with_text(Icon::Coffee, words.to_owned());
                let signs = self.kit.signs(signs, self.kit.accent_ink(is_on));
                Some(self.kit.applet(signs, is_on, press))
            }
            Applet::Accessibility => {
                let press = if self.arranges {
                    press
                } else {
                    Message::Settings("accessibility")
                };
                let signs = vec![Sign::Icon(Icon::Accessibility)];
                let signs = self.kit.signs(signs, self.kit.text());
                Some(self.kit.applet(signs, false, press))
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
                let signs = self.kit.signs(signs, self.kit.accent_ink(is_on));
                Some(self.kit.applet(signs, is_on, press))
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
                bluecosm_shell::panel::Edge::Top => taken,
                bluecosm_shell::panel::Edge::Bottom => 0.0,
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
                    press: Message::Wish(bluecosm_shell::desk::Wish::Show(window.id.clone())),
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
                press: Message::Wish(bluecosm_shell::desk::Wish::Go(space.id.clone())),
            }
        });
        let window = screen.window;
        with_wheel(self.kit.spaces(spaces.collect()), move |by| {
            Message::Turn(window, by)
        })
    }

    /// Date and time, until Centre is there. The volume shows here for a moment when it changes.
    fn centre(&self, window: window::Id, is_open: bool) -> Element<'_, Message> {
        let kit = self.kit.on_centre();
        let content = match (self.volume_until, self.volume) {
            (Some(_), Some((volume, _))) => {
                kit.amount_in_centre(self.volume_icon().unwrap_or(Icon::Volume), volume)
            }
            _ => kit.signs(vec![Sign::Words(self.date_and_time())], kit.text()),
        };
        let content = container(content).padding([0, 7]);
        let press = Message::Open(window, Place::Middle, Applet::Centre);
        kit.applet(content, is_open, press)
    }

    fn date_and_time(&self) -> String {
        let time = self.time.datetime();
        let mut parts = Vec::new();
        if bluecosm_shell::clock::WEEKDAY.read() {
            parts.push(self.formats.short_weekday(time));
        }
        if bluecosm_shell::clock::DATE.read() {
            parts.push(self.formats.short_day(time));
        }
        let seconds = bluecosm_shell::clock::SECONDS.read();
        parts.push(self.formats.time(time, seconds));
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
            let press = Message::Wish(bluecosm_shell::desk::Wish::Show(window.id.clone()));
            let signs = self.kit.signs(vec![sign], self.kit.text());
            self.kit.applet(signs, window.is_active, press)
        });
        Some(row(windows).spacing(1).into())
    }

    fn volume_icon(&self) -> Option<Icon> {
        let volume = self.quick.sound.volume()?;
        let is_muted = self.quick.sound.muted(Direction::Output) == Some(true);
        Some(match volume {
            _ if is_muted => Icon::Muted,
            0 => Icon::Muted,
            1..=33 => Icon::VolumeLow,
            _ => Icon::Volume,
        })
    }
}

fn wifi_icon(is_on: bool) -> Icon {
    if is_on { Icon::Wifi } else { Icon::WifiOff }
}

fn battery_icon(percent: f64, is_plugged_in: bool) -> Icon {
    if is_plugged_in {
        Icon::BatteryCharging
    } else if percent <= bluecosm_shell::power::LOW {
        Icon::BatteryLow
    } else {
        Icon::Battery
    }
}
