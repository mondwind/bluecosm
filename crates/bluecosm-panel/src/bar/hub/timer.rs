//! The timer and the stopwatch.

use bluecosm_ui::widgets::hub::SetupExt as _;
use std::time::Duration;

use bluecosm_core::locale::timer::{MOST, clock};
use bluecosm_shell::fl;
use bluecosm_ui::kit::Colors;
use bluecosm_ui::widgets::hub::HubSize;
use bluecosm_ui::widgets::press::Press;
use iced::{
    Alignment, Element, Font, Length, font,
    widget::{column, container, row, space, text},
};
use jiff::Timestamp;

use super::{BODY, Message, word_button};
use crate::Bar;

const PRESETS: [u32; 5] = [5, 10, 15, 25, 45];
/// Those for smaller hubs, which have less room beside them
const FEW: [u32; 3] = [5, 15, 25];
const SOME: [u32; 4] = [5, 15, 25, 45];
/// About how much room a lap takes, with that to the next one
const LAP: f32 = 118.0;
const BUTTON: (f32, f32) = (32.0, 13.0);

impl Bar {
    pub fn timer(&self, kit: Colors) -> Element<'_, Message> {
        let now = Timestamp::now();
        let (timer, watch) = (&self.hub.timer, &self.hub.watch);
        let is_watch = self.hub.shows_watch;
        let room = self.panel.hub.room().width;
        let has_run = !watch.passed(now).is_zero();

        let digits = if is_watch {
            clock(watch.passed(now), false)
        } else {
            let left = if self.hub.count.is_moving(self.now) {
                let minutes = self.hub.count.at(self.now).round();
                Duration::from_secs(minutes as u64 * 60)
            } else {
                timer.left(now)
            };
            clock(left, true)
        };
        let note = if is_watch {
            match (watch.runs(), has_run) {
                (true, _) => fl!("panel-hub-timer-running"),
                (false, true) => fl!("panel-hub-timer-paused"),
                (false, false) => fl!("panel-hub-stopwatch"),
            }
        } else {
            match timer.end(now) {
                None => fl!("panel-hub-timer-done"),
                Some(_) if timer.is_on() && !timer.runs() => fl!("panel-hub-timer-paused"),
                Some(end) => {
                    let end = end.to_zoned_datetime(self.time.time_zone().clone());
                    let end = self.formats.time(end.datetime(), false);
                    if timer.runs() {
                        fl!("panel-hub-timer-ends-at", time = end.as_str())
                    } else {
                        fl!("panel-hub-timer-would-end-at", time = end.as_str())
                    }
                }
            }
        };
        let light = Font {
            weight: font::Weight::Light,
            ..kit.font()
        };
        let digits = text(digits).size(50).font(light).color(kit.text());
        let digits = digits.line_height(1.0).wrapping(text::Wrapping::None);
        let digits = column![digits, kit.words(note, BODY, kit.quiet_color())].spacing(4);
        let digits = self.hub.watch_turn.slide(kit, digits, self.now);

        let (say, press) = if is_watch {
            let say = match (watch.runs(), has_run) {
                (true, _) => fl!("panel-hub-timer-pause"),
                (false, true) => fl!("panel-hub-timer-resume"),
                (false, false) => fl!("panel-hub-timer-start"),
            };
            (say, Message::PressWatch)
        } else {
            let say = match (timer.runs(), timer.is_on(), timer.is_done()) {
                (true, ..) => fl!("panel-hub-timer-pause"),
                (_, true, _) => fl!("panel-hub-timer-resume"),
                (.., true) => fl!("panel-hub-timer-again"),
                _ => fl!("panel-hub-timer-start"),
            };
            (say, Message::Press)
        };
        let other = if is_watch {
            let say = if watch.runs() {
                fl!("panel-hub-stopwatch-lap")
            } else {
                fl!("panel-hub-stopwatch-clear")
            };
            has_run.then(|| word_button(kit, say, false, BUTTON, Message::LapOrClear))
        } else {
            let cancel =
                || word_button(kit, fl!("panel-hub-cancel"), false, BUTTON, Message::Cancel);
            timer.is_on().then(cancel)
        };
        let top = row![container(digits).width(Length::Fill)]
            .push(other)
            .push(main_button(kit, say, press))
            .spacing(6)
            .height(72)
            .align_y(Alignment::Center);

        let middle: Element<'_, Message> = if is_watch {
            let start = watch.laps.len().saturating_sub((room / LAP) as usize);
            let laps = watch.laps.iter().enumerate().skip(start);
            let laps = laps.map(|(index, lap)| {
                let number = self.formats.number((index + 1) as i64, 0);
                let name = kit.words(
                    fl!("panel-hub-stopwatch-lap-number", number = number.as_str()),
                    BODY,
                    kit.quiet_color(),
                );
                let lap = kit.words(clock(*lap, false), BODY, kit.text());
                row![name, lap].spacing(8).into()
            });
            let laps: Element<'_, Message> = if watch.laps.is_empty() {
                kit.words(
                    fl!("panel-hub-stopwatch-laps-empty"),
                    BODY,
                    kit.quiet_color(),
                )
            } else {
                row(laps).spacing(28).into()
            };
            container(laps).center_y(28).into()
        } else {
            let left = timer.left(now).as_secs().div_ceil(60);
            let minutes = u32::try_from(left).unwrap_or(MOST);
            kit.slider(minutes, MOST, true, |minutes| {
                Message::Minutes(minutes.max(1))
            })
        };

        let presets = match self.panel.hub.size {
            HubSize::Small => &FEW[..],
            HubSize::Medium => &SOME[..],
            HubSize::Large => &PRESETS[..],
        };
        let presets = presets.iter().map(|minutes| {
            let minutes = *minutes;
            let is_on = !timer.is_on() && timer.minutes == minutes;
            let set = Message::Preset(minutes);
            let shown = self.formats.number(i64::from(minutes), 0);
            word_button(
                kit,
                fl!("panel-duration-min", minutes = shown.as_str()),
                is_on,
                BUTTON,
                set,
            )
        });
        let presets = (!is_watch).then(|| row(presets));
        let bottom = row![]
            .push(presets)
            .push(space().width(Length::Fill))
            .push(word_button(
                kit,
                fl!("panel-hub-timer"),
                !is_watch,
                BUTTON,
                Message::ShowWatch(false),
            ))
            .push(word_button(
                kit,
                fl!("panel-hub-stopwatch"),
                is_watch,
                BUTTON,
                Message::ShowWatch(true),
            ));
        let gap = || space().height(Length::Fill);
        let turn = &self.hub.watch_turn;
        let middle = turn.slide(kit, middle, self.now);
        column![top, gap(), middle, gap(), bottom].into()
    }
}

/// The one button that matters most
fn main_button<'a>(
    kit: Colors,
    words: impl Into<String>,
    message: Message,
) -> Element<'a, Message> {
    let ink = kit.on_accent();
    let words = text(words.into()).size(BODY).font(kit.strong()).color(ink);
    Press::new(container(words).center_y(36).padding([0, 20]), message)
        .back(18.0, kit.accent_color())
        .into()
}
