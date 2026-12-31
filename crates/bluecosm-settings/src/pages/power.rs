//! The Power & battery page: the charge, power modes, and when the computer rests.

use std::time::{Duration, Instant};

use bluecosm_core::hardware::power::{
    self, Batteries, ButtonLight, LightAt, MINUTE, Mode, Power, SLOTS,
};
use bluecosm_core::locale::region::Formats;
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::widgets::charge::{self, Away, ModeRow, PowerSource};
use bluecosm_ui::widgets::gallery::Offer;
use bluecosm_ui::widgets::page::Group;
use iced::{Element, Subscription, Task, widget::column};
use zbus::Connection;

use crate::{Page, SearchItem};

/// What the search finds
pub const SETTINGS: &[SearchItem] = &[
    SearchItem {
        page: Page::Power,
        en_name: "Battery",
        localized: || crate::fl!("settings-power-battery"),
    },
    SearchItem {
        page: Page::Power,
        en_name: "Battery health",
        localized: || crate::fl!("settings-power-health"),
    },
    SearchItem {
        page: Page::Power,
        en_name: "Power mode",
        localized: || crate::fl!("settings-power-mode"),
    },
    SearchItem {
        page: Page::Power,
        en_name: "Save power when the battery is low",
        localized: || crate::fl!("settings-power-save-low"),
    },
    SearchItem {
        page: Page::Power,
        en_name: "Turn off the screen after",
        localized: || crate::fl!("settings-power-screen-off"),
    },
    SearchItem {
        page: Page::Power,
        en_name: "Automatic suspend",
        localized: || crate::fl!("settings-power-suspend"),
    },
];
/// How often the page looks at the battery, and every how many times at its past
const AGAIN: Duration = Duration::from_secs(2);
const PAST: u32 = 30;
/// A light is saved once nobody has moved its line for this long
const QUIET: Duration = Duration::from_millis(500);

#[derive(Debug, Clone)]
pub enum Message {
    Look,
    /// What was read after this many changes
    Read(u64, Box<Reading>),
    Lights(Vec<(LightAt, ButtonLight)>),
    /// The pointer is on this part of the past
    Point(Option<usize>),
    Mode(Mode),
    SaveWhenLow,
    /// From the pill: saves power until the computer is plugged in
    Save,
    Dismiss,
    /// Something is done, so it can be read again
    Done,
    Toggle(List),
    /// A time that was picked under its row
    Pick(List, Option<u32>),
    Away(Away),
    Brightness(LightAt, u32),
    Pulse(bool),
    /// Nobody has changed a light since this change
    Quiet(u64),
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Power(message)
    }
}

/// Everything that is read again and again
#[derive(Debug, Clone)]
pub struct Reading {
    batteries: Batteries,
    power: Option<Power>,
    before: Option<Mode>,
}

/// What slides open under a row
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum List {
    Screen,
    PluggedIn,
    OnBattery,
    Light,
}

/// What the pill says
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pill {
    /// The battery is low, at this many percent
    Low(u32),
    /// Power is saved, instead of this mode
    Saves(Mode),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Times {
    screen: Option<u32>,
    plugged_in: Option<u32>,
    on_battery: Option<u32>,
}

pub struct State {
    formats: Formats,
    here: bool,
    /// None until it has been read for the first time
    reading: Option<Reading>,
    looks: u32,
    changes: u64,
    save_when_low: bool,
    /// Whether the mode from before the battery was low is back
    is_back: bool,
    times: Times,
    lights: Vec<(LightAt, ButtonLight)>,
    light_changes: u64,
    pointed: Option<usize>,
    open: Shown<List>,
    pill: Option<Pill>,
    pill_shown: Motion,
    dismissed: bool,
}

/// Does something about the power mode, and says so when it is done.
fn work(work: impl Future<Output = zbus::Result<()>> + Send + 'static) -> Task<Message> {
    let work = async move {
        if let Err(why) = work.await {
            eprintln!("The power mode didn't change: {why}");
        }
    };
    Task::perform(work, |()| Message::Done)
}

async fn read(past: bool) -> Reading {
    // The service for this may not run, but on this page it always works
    power::look_after().await;
    let mode = async {
        let bus = Connection::system().await.ok()?;
        power::read_mode(&bus).await
    };
    let (batteries, power) = tokio::join!(power::read(past), mode);
    Reading {
        batteries,
        power,
        before: power::BEFORE.read(),
    }
}

impl Times {
    fn read() -> Self {
        Self {
            screen: power::SCREEN_OFF.read(),
            plugged_in: power::SLEEP_PLUGGED_IN.read(),
            on_battery: power::SLEEP_ON_BATTERY.read(),
        }
    }
}

impl State {
    pub fn new() -> Self {
        Self {
            formats: Formats::of_env(),
            here: false,
            reading: None,
            looks: 0,
            changes: 0,
            save_when_low: power::SAVE_WHEN_LOW.read(),
            is_back: false,
            times: Times::read(),
            lights: Vec::new(),
            light_changes: 0,
            pointed: None,
            open: Shown::new(260),
            pill: None,
            pill_shown: Motion::new(0.0, 220),
            dismissed: false,
        }
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        let here = page == Page::Power;
        if here == self.here {
            return Task::none();
        }
        self.here = here;
        self.pointed = None;
        self.open.show(None, now);
        if !here {
            self.pill = None;
            return Task::none();
        }
        self.looks = 0;
        let lights = Task::perform(power::read_lights(), Message::Lights);
        Task::batch([self.look(), lights])
    }

    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
        self.dismiss(now);
    }

    pub fn refresh(&mut self) {
        self.save_when_low = power::SAVE_WHEN_LOW.read();
        self.times = Times::read();
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "only while this page is open, until it follows the batteries"
    )]
    pub fn subscription(&self) -> Subscription<Message> {
        if self.here {
            iced::time::every(AGAIN).map(|_| Message::Look)
        } else {
            Subscription::none()
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.open.is_moving(now) || self.pill_shown.is_moving(now)
    }

    /// Whether something slides open right now
    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.current().is_some() && self.open.is_moving(now)
    }

    fn look(&mut self) -> Task<Message> {
        let past = self.looks.is_multiple_of(PAST);
        self.looks = self.looks.wrapping_add(1);
        let changes = self.changes;
        Task::perform(read(past), move |reading| {
            Message::Read(changes, Box::new(reading))
        })
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Look => return self.look(),
            Message::Read(changes, reading) if changes == self.changes => {
                self.take(*reading, now);
            }
            Message::Read(..) => {}
            Message::Lights(lights) => self.lights = lights,
            Message::Point(pointed) => self.pointed = pointed,
            Message::Mode(mode) => {
                self.is_back = false;
                self.expect(mode, None, now);
                return work(
                    async move { power::choose(&Connection::system().await?, mode).await },
                );
            }
            Message::SaveWhenLow => {
                self.changes += 1;
                self.save_when_low = !self.save_when_low;
                self.dismissed = false;
                return work(power::save_when_low(self.save_when_low));
            }
            Message::Save => {
                if let Some(mode) = self.mode() {
                    self.expect(Mode::Saver, Some(mode), now);
                    return work(power::save_power(mode));
                }
            }
            Message::Dismiss => self.dismiss(now),
            Message::Done => return self.look(),
            Message::Toggle(list) => {
                let open = self.open.current() != Some(&list);
                self.open.show(open.then_some(list), now);
            }
            Message::Pick(list, time) => {
                let mut times = self.times;
                match list {
                    List::Screen => times.screen = time,
                    List::PluggedIn => times.plugged_in = time,
                    List::OnBattery => times.on_battery = time,
                    List::Light => {}
                }
                self.open.show(None, now);
                self.keep(times);
            }
            Message::Away(away) => {
                let mut times = self.times;
                times.screen = away.screen;
                if self.is_on_battery() {
                    times.on_battery = away.sleep;
                } else {
                    times.plugged_in = away.sleep;
                }
                self.keep(times);
            }
            Message::Brightness(at, brightness) => {
                let Some((_, light)) = self.lights.iter_mut().find(|(known, _)| *known == at)
                else {
                    return Task::none();
                };
                light.brightness = u8::try_from(brightness).unwrap_or(u8::MAX);
                let light = *light;
                // Only the light that is on now can show the change at once
                let show = if at == LightAt::On {
                    Task::future(power::set_light(at, light, false)).discard()
                } else {
                    Task::none()
                };
                return Task::batch([show, self.save_light_later()]);
            }
            Message::Pulse(pulse) => {
                for (at, light) in &mut self.lights {
                    if *at == LightAt::Sleep {
                        light.pulse = pulse.into();
                    }
                }
                self.open.show(None, now);
                return self.save_light_later();
            }
            Message::Quiet(change) => {
                if change == self.light_changes {
                    let lights = self.lights.clone();
                    let save = async move {
                        for (at, light) in lights {
                            power::set_light(at, light, true).await;
                        }
                    };
                    return Task::future(save).discard();
                }
            }
        }
        Task::none()
    }

    fn save_light_later(&mut self) -> Task<Message> {
        self.light_changes += 1;
        let change = self.light_changes;
        Task::perform(tokio::time::sleep(QUIET), move |()| Message::Quiet(change))
    }

    /// Saves the times that are different now.
    fn keep(&mut self, times: Times) {
        let before = std::mem::replace(&mut self.times, times);
        let all = [
            (power::SCREEN_OFF, before.screen, times.screen),
            (power::SLEEP_PLUGGED_IN, before.plugged_in, times.plugged_in),
            (power::SLEEP_ON_BATTERY, before.on_battery, times.on_battery),
        ];
        for (setting, before, time) in all {
            if before != time
                && let Err(why) = setting.write(time)
            {
                eprintln!("The time wasn't saved: {why}");
            }
        }
    }

    fn take(&mut self, mut reading: Reading, now: Instant) {
        if let Some(old) = &mut self.reading {
            if reading.batteries.past.is_none() {
                reading.batteries.past = old.batteries.past;
            }
            let was_before = old.before;
            let plugged_in = reading
                .batteries
                .own
                .as_ref()
                .is_some_and(|own| own.is_plugged_in());
            let mode = reading.power.as_ref().map(|power| power.mode);
            if was_before.is_some() && reading.before.is_none() && plugged_in {
                self.is_back = mode == was_before;
            } else if !plugged_in {
                self.is_back = false;
            }
        }
        // The past is read less often than the charge now, which is its last part
        if let (Some(past), Some(own)) = (&mut reading.batteries.past, &reading.batteries.own) {
            past[SLOTS - 1] = Some((own.percent, own.is_plugged_in()));
        }
        self.reading = Some(reading);
        self.settle_pill(now);
    }

    /// Shows a mode right away, and what it takes the place of.
    fn expect(&mut self, mode: Mode, before: Option<Mode>, now: Instant) {
        self.changes += 1;
        if let Some(reading) = &mut self.reading {
            reading.before = before;
            if let Some(power) = &mut reading.power {
                power.mode = mode;
            }
        }
        self.settle_pill(now);
    }

    fn battery(&self) -> Option<&power::Battery> {
        self.reading.as_ref()?.batteries.own.as_ref()
    }

    fn mode(&self) -> Option<Mode> {
        Some(self.reading.as_ref()?.power.as_ref()?.mode)
    }

    fn is_on_battery(&self) -> bool {
        self.battery()
            .is_some_and(|battery| !battery.is_plugged_in())
    }

    /// Brings up the pill if there is something to say, or takes it away.
    fn settle_pill(&mut self, now: Instant) {
        let low = self.battery().filter(|battery| battery.is_low());
        let low = low.map(|battery| battery.percent.round() as u32);
        if low.is_none() {
            // The next time is worth another word
            self.dismissed = false;
        }
        let before = self.reading.as_ref().and_then(|reading| reading.before);
        let on_battery = self.is_on_battery();
        let saver = self.mode().is_none_or(|mode| mode == Mode::Saver);
        let pill = match (before, low) {
            (Some(before), _) if on_battery => Some(Pill::Saves(before)),
            (None, Some(percent)) if !saver => Some(Pill::Low(percent)),
            _ => None,
        };
        let pill = pill.filter(|_| !self.dismissed);
        if pill.is_some() {
            self.pill = pill;
        }
        self.pill_shown.go(f32::from(u8::from(pill.is_some())), now);
    }

    fn dismiss(&mut self, now: Instant) {
        if self.pill_shown.at(now) > 0.0 {
            self.dismissed = true;
            self.pill_shown.go(0.0, now);
        }
    }

    // What shows

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        // It takes a moment to read, and nothing should jump after that
        let Some(reading) = &self.reading else {
            return column![].into();
        };
        let mut groups = Vec::new();
        let mut group = |title: String, rows| {
            groups.push(Group {
                title: Some(title.into()),
                rows,
            });
        };
        let batteries = &reading.batteries;
        if let Some(own) = &batteries.own {
            group(
                crate::fl!("settings-power-battery"),
                vec![kit.battery(own, &self.formats)],
            );
            if let Some(past) = batteries.past {
                let point = |pointed| Message::Point(pointed).into();
                group(
                    crate::fl!(
                        "settings-power-last-12h",
                        hours = self.formats.number(12, 0)
                    ),
                    vec![kit.past(past, self.pointed, &self.formats, point)],
                );
            }
            if let Some(health) = own.health {
                group(
                    crate::fl!("settings-power-health"),
                    vec![kit.health(health, &self.formats)],
                );
            }
        }
        if !batteries.gadgets.is_empty() {
            let rows = batteries
                .gadgets
                .iter()
                .map(|gadget| kit.gadget(gadget, &self.formats));
            group(crate::fl!("settings-power-devices"), rows.collect());
        }
        group(crate::fl!("settings-power-mode"), self.modes(kit, reading));
        group(crate::fl!("settings-power-saving"), self.saving(kit, now));
        if !self.lights.is_empty() {
            group(crate::fl!("settings-power-led"), self.lights(kit, now));
        }
        kit.groups(groups)
    }

    fn modes<'a>(&self, kit: Colors, reading: &Reading) -> Vec<Element<'a, crate::Message>> {
        let Some(power) = &reading.power else {
            return vec![kit.remark(crate::fl!("settings-power-no-backend"))];
        };
        let own = reading.batteries.own.as_ref();
        let left = own
            .filter(|battery| !battery.is_plugged_in())
            .and_then(|battery| battery.left);
        let mut rows: Vec<_> = power
            .modes
            .iter()
            .map(|&mode| {
                let on = mode == power.mode;
                let why = if on && reading.before.is_some() {
                    Some(crate::fl!("settings-power-why-low").into())
                } else if on && self.is_back {
                    Some(crate::fl!("settings-power-why-back").into())
                } else {
                    None
                };
                kit.power_mode(
                    ModeRow {
                        mode,
                        on,
                        why,
                        left: left.map(|left| mode.estimate(power.mode, left)),
                        press: Message::Mode(mode).into(),
                    },
                    &self.formats,
                )
            })
            .collect();
        if own.is_some() && power.modes.contains(&Mode::Saver) {
            rows.push(
                kit.toggle(
                    crate::fl!("settings-power-save-low"),
                    Some(
                        crate::fl!(
                            "settings-power-save-low-note",
                            percent = self.formats.number(20, 0)
                        )
                        .into(),
                    ),
                    self.save_when_low,
                    Message::SaveWhenLow.into(),
                ),
            );
        }
        rows
    }

    fn saving<'a>(&self, kit: Colors, now: Instant) -> Vec<Element<'a, crate::Message>> {
        let has_battery = self.battery().is_some();
        let on_battery = self.is_on_battery();
        let Times {
            screen,
            plugged_in,
            on_battery: sleep_on_battery,
        } = self.times;
        let away = Away {
            screen,
            sleep: if on_battery {
                sleep_on_battery
            } else {
                plugged_in
            },
        };
        let source = match (has_battery, on_battery) {
            (false, _) => PowerSource::Always,
            (true, true) => PowerSource::Battery,
            (true, false) => PowerSource::PluggedIn,
        };
        let set = |away| Message::Away(away).into();
        let mut rows = vec![kit.away(away.words(source, &self.formats), away, set)];
        let suspend = if has_battery {
            crate::fl!("settings-power-suspend-plugged")
        } else {
            crate::fl!("settings-power-suspend")
        };
        let (screen_times, sleep_times) = (&charge::SCREEN_TIMES[..], &charge::SLEEP_TIMES[..]);
        let mut all = vec![
            (
                List::Screen,
                crate::fl!("settings-power-screen-off"),
                screen,
                screen_times,
            ),
            (List::PluggedIn, suspend, plugged_in, sleep_times),
        ];
        if has_battery {
            all.push((
                List::OnBattery,
                crate::fl!("settings-power-suspend-battery"),
                sleep_on_battery,
                sleep_times,
            ));
        }
        for (list, name, time, times) in all {
            let open = self.open.at(&list, now);
            let value = charge::time_name(time, &self.formats);
            rows.push(kit.unfold(name, value, open, Message::Toggle(list).into()));
            if open > 0.0 {
                let chips = times.iter().map(|minutes| {
                    let one = minutes.map(|minutes| minutes * MINUTE);
                    let pick = Message::Pick(list, one).into();
                    (charge::time_name(one, &self.formats), one == time, pick)
                });
                let opens = self.open.current() == Some(&list);
                rows.push(kit.slide(kit.chips(chips), open, opens));
            }
        }
        rows
    }

    fn lights<'a>(&self, kit: Colors, now: Instant) -> Vec<Element<'a, crate::Message>> {
        let mut rows = Vec::new();
        let mut pulses = false;
        for &(at, light) in &self.lights {
            let name = match at {
                LightAt::On => crate::fl!("settings-power-led-on"),
                LightAt::Off => crate::fl!("settings-power-led-off"),
                LightAt::Sleep => crate::fl!("settings-power-led-sleep"),
            };
            if at == LightAt::Sleep {
                pulses = light.pulse != 0;
            }
            let set = move |value| Message::Brightness(at, value).into();
            rows.push(kit.light(name, light.brightness.into(), LightAt::BRIGHTEST, set));
        }
        let modes = [
            (crate::fl!("settings-power-led-continuous"), false),
            (crate::fl!("settings-power-led-pulse"), true),
        ];
        let open = self.open.at(&List::Light, now);
        let value = modes[usize::from(pulses)].0.clone();
        let toggle = Message::Toggle(List::Light).into();
        rows.push(kit.unfold(crate::fl!("settings-power-led-mode"), value, open, toggle));
        if open > 0.0 {
            let modes = modes
                .map(|(name, pulse)| kit.pick(name, pulse == pulses, Message::Pulse(pulse).into()));
            let opens = self.open.current() == Some(&List::Light);
            rows.push(kit.slide(column(modes), open, opens));
        }
        rows
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let shown = self.pill_shown.at(now);
        let pill = self.pill.filter(|_| shown > 0.0)?;
        let (words, action) = match pill {
            Pill::Low(percent) => (
                crate::fl!(
                    "settings-power-pill-low",
                    percent = self.formats.number(i64::from(percent), 0)
                ),
                (
                    crate::fl!("settings-power-pill-switch"),
                    Message::Save.into(),
                ),
            ),
            Pill::Saves(before) => {
                let keep = match before {
                    Mode::Saver => crate::fl!("settings-power-keep-saver"),
                    Mode::Balanced => crate::fl!("settings-power-keep-balanced"),
                    Mode::Performance => crate::fl!("settings-power-keep-fast"),
                };
                let words = crate::fl!("settings-power-pill-saved");
                (words, (keep, Message::Mode(before).into()))
            }
        };
        let offer = Offer {
            words,
            dot: None,
            action: Some((action.0.into(), action.1)),
            close: Some(Message::Dismiss.into()),
            left: None,
        };
        Some(kit.offer(offer, shown))
    }
}
