//! The weather now, in the next hours and days.

use bluecosm_shell::{
    hour_line::HourLine,
    hub::HubSize,
    kit::{Colors, Icon},
    weather::{self, Forecast, Moment, Outlook, Place},
};
use iced::{
    Alignment, Element, Font, Length, Task, Theme, border, font,
    widget::{button, column, container, row, space, text},
};
use jiff::Timestamp;

use super::{BODY, FIELD, Message, SMALL, Tab, nothing, strong, word_button};
use crate::Bar;

const ROW: f32 = 32.0;
const BUTTON: (f32, f32) = (24.0, 8.0);

#[derive(Default)]
pub struct Weather {
    forecast: Option<Forecast>,
    /// Whether it waits for an answer
    asks: bool,
    /// Whether it didn't work. It is tried again when the hub opens the next time.
    failed: bool,
    /// The hour that the pointer is on. 0 is now.
    pub hour: usize,
    /// Whether another place is being chosen
    pub chooses: bool,
    pub words: String,
    /// None until a name was looked up
    places: Option<Vec<Place>>,
}

impl Weather {
    pub fn closed(&mut self) {
        self.hour = 0;
        self.failed = false;
        self.chooses = false;
        self.words.clear();
        self.places = None;
    }
}

impl Bar {
    /// Asks for the weather, if somebody looks at it and what is known is old.
    pub fn look_outside(&mut self) -> Task<crate::Message> {
        let weather = &mut self.hub.weather;
        let is_seen = self.hub.at.is_some() && self.hub.tab == Tab::Weather;
        if !is_seen || weather.asks || weather.failed {
            return Task::none();
        }
        let Some(place) = &self.panel.hub.place else {
            return Task::none();
        };
        let forecast = weather.forecast.as_ref();
        if forecast.is_some_and(|it| it.is_fresh(place, Timestamp::now())) {
            return Task::none();
        }
        weather.asks = true;
        Task::perform(weather::forecast(place.clone()), |answer| {
            crate::Message::Hub(Message::Forecast(answer))
        })
    }

    pub fn take_forecast(&mut self, answer: Result<Forecast, String>) {
        let weather = &mut self.hub.weather;
        weather.asks = false;
        match answer {
            Ok(forecast) => weather.forecast = Some(forecast),
            Err(why) => {
                eprintln!("The weather can't be read: {why}");
                weather.failed = true;
            }
        }
    }

    pub fn find_place(&mut self) -> Task<crate::Message> {
        let weather = &mut self.hub.weather;
        let name = weather.words.trim().to_owned();
        if name.is_empty() || weather.asks {
            return Task::none();
        }
        weather.asks = true;
        weather.failed = false;
        let language = self.languages.region.split(['_', '.']).next();
        let language = language.unwrap_or("en").to_owned();
        Task::perform(weather::find(name, language), |answer| {
            crate::Message::Hub(Message::Places(answer))
        })
    }

    pub fn take_places(&mut self, answer: Result<Vec<Place>, String>) {
        let weather = &mut self.hub.weather;
        weather.asks = false;
        match answer {
            Ok(places) => weather.places = Some(places),
            Err(why) => {
                eprintln!("Places can't be looked up: {why}");
                weather.failed = true;
            }
        }
    }

    pub fn choose_place(&mut self, index: usize) {
        let places = self.hub.weather.places.take();
        let Some(place) = places.and_then(|places| places.into_iter().nth(index)) else {
            return;
        };
        self.hub.weather.closed();
        self.panel.hub.place = Some(place);
        if let Err(why) = self.panel.write() {
            eprintln!("The panel wasn't saved: {why}");
        }
    }

    pub fn weather(&self, kit: Colors) -> Element<'_, Message> {
        let weather = &self.hub.weather;
        let Some(place) = self.panel.hub.place.as_ref().filter(|_| !weather.chooses) else {
            return self.places(kit);
        };
        let forecast = weather.forecast.as_ref();
        let Some(forecast) = forecast.filter(|forecast| forecast.place == *place) else {
            if weather.failed {
                let words = "It can’t be reached. Open the hub again to try once more.";
                return nothing(kit, "No weather", words);
            }
            return container(kit.words("Looking outside…", BODY, kit.quiet_color()))
                .center(Length::Fill)
                .into();
        };
        let Some(hour) = forecast.hours.get(weather.hour).or(forecast.hours.first()) else {
            return space().into();
        };

        let light = Font {
            weight: font::Weight::Light,
            ..kit.font()
        };
        let degrees = text(self.degrees(hour.degrees)).size(54).font(light);
        let degrees = degrees.color(kit.text()).line_height(1.0);
        let degrees = degrees.wrapping(text::Wrapping::None);
        // There is less room for words in a small hub, and for the days
        let size = self.panel.hub.size;
        let (days_apart, room) = match size {
            HubSize::Small => (16.0, 176.0),
            HubSize::Medium => (18.0, 220.0),
            HubSize::Large => (24.0, 300.0),
        };
        let feels = format!("Feels like {}", self.degrees(hour.feels));
        let more = if size == HubSize::Large {
            format!("{feels}, wind {}", self.wind(hour.wind))
        } else {
            feels
        };
        let room = room - kit.width(&more, BODY) - 2.0 * BUTTON.1;
        let more = kit.words(more, BODY, kit.quiet_color());
        let change = || {
            let name = kit.fit_in(&place.name, SMALL, room, kit.font());
            word_button(kit, name, false, BUTTON, Message::ChangePlace)
        };
        let more = row![more]
            .push((weather.hour == 0).then(change))
            .height(24)
            .align_y(Alignment::Center);
        let words = column![strong(kit, self.outlook(forecast, hour), 15.0), more];
        let days = forecast.days.iter().map(|day| {
            let name = self.formats.short_weekday(day.time);
            let icon = kit.sized(day.sky.icon(true), kit.quiet_color(), 18.0);
            let high = kit.words(self.degrees(day.high), SMALL, kit.text());
            column![kit.words(name, SMALL, kit.quiet_color()), icon, high]
                .spacing(3)
                .align_x(Alignment::Center)
                .into()
        });
        let top = row![
            container(degrees),
            container(words).width(Length::Fill).clip(true),
            row(days).spacing(days_apart)
        ]
        .spacing(18)
        .height(60)
        .align_y(Alignment::Center);

        let names = forecast.hours.iter().enumerate();
        let names = names.map(|(index, hour)| match index {
            0 => "Now".to_owned(),
            _ if self.formats.has_24_hours() => hour.time.hour().to_string(),
            _ => match hour.time.hour() {
                // The hours around it say which half of the day it is
                0 | 12 if size == HubSize::Small => "12".to_owned(),
                0 => "12 AM".to_owned(),
                12 => "12 PM".to_owned(),
                hour => (hour % 12).to_string(),
            },
        });
        let line = HourLine {
            kit,
            hours: &forecast.hours,
            names: names.collect(),
            chosen: weather.hour,
            on: Message::Hour,
        };
        let gap = space().height(Length::Fill);
        column![top, gap, Element::from(line)].into()
    }

    /// "Rain until 17:00", or how it is at the hour that is chosen
    fn outlook(&self, forecast: &Forecast, hour: &Moment) -> String {
        let time = |time| self.formats.time(time, false);
        if self.hub.weather.hour > 0 {
            return format!("{} at {}", hour.sky.name(), time(hour.time));
        }
        match forecast.outlook() {
            Some(Outlook::Until(sky, end)) => format!("{} until {}", sky.name(), time(end)),
            Some(Outlook::From(sky, start)) => format!("{} from {}", sky.name(), time(start)),
            Some(Outlook::Stays(sky)) => sky.name().to_owned(),
            None => String::new(),
        }
    }

    fn degrees(&self, celsius: f32) -> String {
        let region = || self.formats.units().ends_with("°F");
        let degrees = if self.panel.hub.fahrenheit.unwrap_or_else(region) {
            celsius * 1.8 + 32.0
        } else {
            celsius
        };
        let degrees = degrees.round() as i32;
        let minus = if degrees < 0 { "−" } else { "" };
        format!("{minus}{}°", degrees.abs())
    }

    fn wind(&self, metres: f32) -> String {
        if self.formats.units().starts_with("Miles") {
            format!("{:.0} mph", metres * 2.237)
        } else {
            format!("{metres:.0} m/s")
        }
    }

    /// Where the weather is wanted from
    fn places(&self, kit: Colors) -> Element<'_, Message> {
        let weather = &self.hub.weather;
        let field = kit
            .input("Which town?", &weather.words)
            .id(FIELD)
            .on_input(Message::TypePlace)
            .on_submit(Message::FindPlace)
            .padding([9, 0]);
        let icon = kit.sized(Icon::Search, kit.accent_color(), 16.0);
        let back = || word_button(kit, "Cancel", false, BUTTON, Message::KeepPlace);
        let top = row![icon, field]
            .push(self.panel.hub.place.is_some().then(back))
            .spacing(12)
            .height(36)
            .align_y(Alignment::Center);
        let line = container(space().width(Length::Fill).height(1))
            .style(move |_: &Theme| container::Style::default().background(kit.line_color()));
        let line = container(line).padding(iced::padding::left(28).bottom(5));

        let say = |words| {
            let words = container(kit.words(words, BODY, kit.quiet_color()));
            words.padding(iced::padding::left(28)).center_y(ROW).into()
        };
        let found: Element<'_, Message> = match &weather.places {
            _ if weather.asks => say("Looking it up…"),
            _ if weather.failed => say("That didn’t work. Is the computer online?"),
            None => say("Press Enter to look. Only the town goes to Open-Meteo.com."),
            Some(places) if places.is_empty() => say("There is no place with that name."),
            Some(places) => {
                let rows = places.iter().enumerate().map(|(index, place)| {
                    let name = kit.words(&*place.name, BODY, kit.text());
                    let region = kit.words(&*place.region, SMALL, kit.quiet_color());
                    let words = row![name, region].spacing(8).align_y(Alignment::Center);
                    button(container(words).center_y(Length::Fill))
                        .on_press(Message::ChoosePlace(index))
                        .padding(iced::padding::left(28))
                        .width(Length::Fill)
                        .height(ROW)
                        .style(move |_: &Theme, status| button::Style {
                            background: (status != button::Status::Active)
                                .then(|| kit.hover_color().into()),
                            border: border::rounded(12),
                            ..button::Style::default()
                        })
                        .into()
                });
                column(rows).into()
            }
        };
        column![top, line, found].into()
    }
}
