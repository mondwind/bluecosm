//! The weather in one place, from [Open-Meteo](https://open-meteo.com). It is asked for only while
//! somebody looks at it, and learns nothing but the place. `curl` does the talking.

use std::time::Duration;

use jiff::{Timestamp, civil::DateTime, tz::Offset};
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::icon::Icon;

/// How long a forecast is good for
const FRESH: Duration = Duration::from_secs(30 * 60);
/// How many hours and days it shows
pub const HOURS: usize = 12;
pub const DAYS: usize = 4;
/// Less than this in an hour, in millimetres, is no rain
const DRY: f32 = 0.1;

/// Somewhere to know the weather of
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    /// The region and country, to tell places with the same name from each other
    pub region: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

impl Sky {
    /// From the numbers of the World Meteorological Organization
    fn of(code: u8) -> Self {
        match code {
            0 | 1 => Self::Clear,
            2 => Self::Partly,
            45 | 48 => Self::Fog,
            51..=67 | 80..=82 => Self::Rain,
            71..=77 | 85 | 86 => Self::Snow,
            95.. => Self::Storm,
            _ => Self::Cloudy,
        }
    }

    pub fn icon(self, is_day: bool) -> Icon {
        match self {
            Self::Clear if is_day => Icon::Brightness,
            Self::Clear => Icon::Dark,
            Self::Partly if is_day => Icon::CloudSun,
            Self::Partly => Icon::CloudMoon,
            Self::Cloudy => Icon::Cloud,
            Self::Fog => Icon::CloudFog,
            Self::Rain => Icon::CloudRain,
            Self::Snow => Icon::CloudSnow,
            Self::Storm => Icon::CloudLightning,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Partly => "Partly cloudy",
            Self::Cloudy => "Cloudy",
            Self::Fog => "Fog",
            Self::Rain => "Rain",
            Self::Snow => "Snow",
            Self::Storm => "Thunderstorm",
        }
    }

    fn is_wet(self) -> bool {
        matches!(self, Self::Rain | Self::Snow | Self::Storm)
    }
}

/// The weather at one time. Degrees are Celsius, and wind is in metres a second.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    pub time: DateTime,
    pub degrees: f32,
    pub feels: f32,
    pub wind: f32,
    /// In millimetres
    pub rain: f32,
    pub sky: Sky,
    pub is_day: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub time: DateTime,
    pub sky: Sky,
    pub high: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Forecast {
    pub place: Place,
    asked: Timestamp,
    /// The first is now, and the others start with the next hour
    pub hours: Vec<Moment>,
    /// From tomorrow on
    pub days: Vec<Day>,
}

/// What stays the same for a while, and when it changes
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outlook {
    Stays(Sky),
    Until(Sky, DateTime),
    /// It is dry now
    From(Sky, DateTime),
}

impl Forecast {
    pub fn is_fresh(&self, place: &Place, now: Timestamp) -> bool {
        let age = Duration::try_from(self.asked.duration_until(now));
        self.place == *place && age.is_ok_and(|age| age < FRESH)
    }

    /// What to know first: when rain ends or starts
    pub fn outlook(&self) -> Option<Outlook> {
        let (now, later) = self.hours.split_first()?;
        let is_wet = now.sky.is_wet();
        let change = later.iter().find(|hour| hour.sky.is_wet() != is_wet);
        Some(match change {
            Some(change) if is_wet => Outlook::Until(now.sky, change.time),
            Some(change) => Outlook::From(change.sky, change.time),
            None => Outlook::Stays(now.sky),
        })
    }
}

#[derive(Deserialize)]
struct Answer {
    utc_offset_seconds: i32,
    current: Current,
    hourly: Hourly,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    time: i64,
    temperature_2m: f32,
    apparent_temperature: f32,
    wind_speed_10m: f32,
    precipitation: f32,
    weather_code: u8,
    is_day: u8,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<i64>,
    temperature_2m: Vec<Option<f32>>,
    apparent_temperature: Vec<Option<f32>>,
    wind_speed_10m: Vec<Option<f32>>,
    precipitation: Vec<Option<f32>>,
    weather_code: Vec<Option<u8>>,
    is_day: Vec<Option<u8>>,
}

#[derive(Deserialize)]
struct Daily {
    time: Vec<i64>,
    temperature_2m_max: Vec<Option<f32>>,
    weather_code: Vec<Option<u8>>,
}

#[derive(Deserialize)]
struct Found {
    /// Not there if nothing was found
    #[serde(default)]
    results: Vec<Town>,
}

#[derive(Deserialize)]
struct Town {
    name: String,
    latitude: f64,
    longitude: f64,
    admin1: Option<String>,
    country: Option<String>,
}

fn read(answer: &str, place: Place, asked: Timestamp) -> Result<Forecast, String> {
    let answer: Answer = serde_json::from_str(answer).map_err(|why| why.to_string())?;
    let offset = Offset::from_seconds(answer.utc_offset_seconds).map_err(|why| why.to_string())?;
    let time = |seconds| Some(offset.to_datetime(Timestamp::from_second(seconds).ok()?));

    let now = &answer.current;
    let first = Moment {
        time: time(now.time).ok_or("The forecast has no time")?,
        degrees: now.temperature_2m,
        feels: now.apparent_temperature,
        wind: now.wind_speed_10m,
        rain: now.precipitation,
        sky: Sky::of(now.weather_code),
        is_day: now.is_day == 1,
    };
    let hourly = &answer.hourly;
    let later = hourly
        .time
        .iter()
        .enumerate()
        .filter_map(|(index, seconds)| {
            let number = |list: &[Option<f32>]| list.get(index).copied().flatten();
            (*seconds > now.time).then_some(())?;
            Some(Moment {
                time: time(*seconds)?,
                degrees: number(&hourly.temperature_2m)?,
                feels: number(&hourly.apparent_temperature)?,
                wind: number(&hourly.wind_speed_10m)?,
                rain: number(&hourly.precipitation).unwrap_or_default(),
                sky: Sky::of(hourly.weather_code.get(index).copied().flatten()?),
                is_day: hourly.is_day.get(index).copied().flatten() == Some(1),
            })
        });
    let hours: Vec<_> = std::iter::once(first).chain(later).take(HOURS).collect();
    let today = hours[0].time.date();
    let daily = &answer.daily;
    let days = daily
        .time
        .iter()
        .enumerate()
        .filter_map(|(index, seconds)| {
            Some(Day {
                time: time(*seconds)?,
                sky: Sky::of(daily.weather_code.get(index).copied().flatten()?),
                high: daily.temperature_2m_max.get(index).copied().flatten()?,
            })
        });
    let days = days.filter(|day| day.time.date() > today).take(DAYS);
    Ok(Forecast {
        place,
        asked,
        days: days.collect(),
        hours,
    })
}

fn read_places(answer: &str) -> Result<Vec<Place>, String> {
    let found: Found = serde_json::from_str(answer).map_err(|why| why.to_string())?;
    let places = found.results.into_iter().map(|town| {
        let around = [town.admin1, town.country].into_iter().flatten();
        let around: Vec<_> = around.filter(|name| *name != town.name).collect();
        Place {
            name: town.name,
            region: around.join(", "),
            latitude: town.latitude,
            longitude: town.longitude,
        }
    });
    Ok(places.collect())
}

/// Asks a server. Each part of the question is written the way that addresses want it by `curl`.
async fn ask(address: &str, parts: &[String]) -> Result<String, String> {
    let mut curl = Command::new("curl");
    curl.args(["--silent", "--show-error", "--fail", "--get"])
        .args(["--proto", "=https", "--max-time", "10"])
        .kill_on_drop(true);
    for part in parts {
        curl.arg("--data-urlencode").arg(part);
    }
    let answer = curl.arg(address).output().await;
    let answer = answer.map_err(|why| format!("curl: {why}"))?;
    if answer.status.success() {
        String::from_utf8(answer.stdout).map_err(|why| why.to_string())
    } else {
        Err(String::from_utf8_lossy(&answer.stderr).trim().to_owned())
    }
}

pub async fn forecast(place: Place) -> Result<Forecast, String> {
    const NOW: &str = "temperature_2m,apparent_temperature,wind_speed_10m,precipitation,\
                       weather_code,is_day";
    let parts = [
        // About a kilometre. The server need not know more.
        format!("latitude={:.2}", place.latitude),
        format!("longitude={:.2}", place.longitude),
        format!("current={NOW}"),
        format!("hourly={NOW}"),
        "daily=temperature_2m_max,weather_code".to_owned(),
        "forecast_days=6".to_owned(),
        "wind_speed_unit=ms".to_owned(),
        "timeformat=unixtime".to_owned(),
        "timezone=auto".to_owned(),
    ];
    let answer = ask("https://api.open-meteo.com/v1/forecast", &parts).await?;
    read(&answer, place, Timestamp::now())
}

/// Places with this name
pub async fn find(name: String, language: String) -> Result<Vec<Place>, String> {
    let parts = [
        format!("name={name}"),
        "count=4".to_owned(),
        format!("language={language}"),
    ];
    let answer = ask("https://geocoding-api.open-meteo.com/v1/search", &parts).await?;
    read_places(&answer)
}

/// Whether it rains enough to show it
pub fn is_rain(millimetres: f32) -> bool {
    millimetres >= DRY
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bergen() -> Place {
        Place {
            name: "Bergen".to_owned(),
            region: "Vestland, Norway".to_owned(),
            latitude: 60.39,
            longitude: 5.32,
        }
    }

    /// As the server's documentation describes an answer, with rain for the first hours
    fn answer(rain: i64) -> String {
        const NOON: i64 = 1_798_369_200; // 11:00 UTC, on 27 December 2026
        let hours: Vec<i64> = (0..48).collect();
        let list = |number: &dyn Fn(i64) -> String| {
            let all: Vec<_> = hours.iter().map(|hour| number(*hour)).collect();
            format!("[{}]", all.join(","))
        };
        let time = list(&|hour| (NOON + (hour - 11) * 3600).to_string());
        let code = list(&|hour| if hour < 11 + rain { "61" } else { "3" }.to_owned());
        let same = list(&|hour| format!("{}.5", hour % 7));
        let days = [0, 1, 2, 3, 4, 5].map(|day| (NOON - 12 * 3600 + day * 86400).to_string());
        format!(
            r#"{{"latitude":60.4,"utc_offset_seconds":3600,"timezone":"Europe/Oslo",
            "current":{{"time":{now},"interval":900,"temperature_2m":3.4,"apparent_temperature":-0.2,
              "wind_speed_10m":7.1,"precipitation":0.3,"weather_code":{first},"is_day":1}},
            "hourly":{{"time":{time},"temperature_2m":{same},"apparent_temperature":{same},
              "wind_speed_10m":{same},"precipitation":{same},"weather_code":{code},"is_day":{same2}}},
            "daily":{{"time":[{days}],"temperature_2m_max":[4,5.1,2,-1,null,3],
              "weather_code":[61,2,3,73,0,0]}}}}"#,
            now = NOON + 900,
            first = if rain > 0 { 61 } else { 3 },
            same2 = list(&|_| "1".to_owned()),
            days = days.join(","),
        )
    }

    #[test]
    fn reads_a_forecast() {
        let forecast = read(&answer(5), bergen(), Timestamp::now()).unwrap();
        assert_eq!(forecast.hours.len(), HOURS);
        assert_eq!(
            (forecast.hours[0].degrees, forecast.hours[0].time.hour()),
            (3.4, 12)
        );
        assert_eq!(
            forecast.hours[1].time.hour(),
            13,
            "the next hour, at the place"
        );
        // The day without a number is left out
        let days: Vec<_> = forecast.days.iter().map(|day| day.high).collect();
        assert_eq!(days, [5.1, 2.0, -1.0, 3.0]);
        assert_eq!(forecast.days[2].sky, Sky::Snow);

        let Some(Outlook::Until(Sky::Rain, end)) = forecast.outlook() else {
            panic!("{:?}", forecast.outlook());
        };
        assert_eq!(end.hour(), 17);
        let dry = read(&answer(0), bergen(), Timestamp::now()).unwrap();
        assert_eq!(dry.outlook(), Some(Outlook::Stays(Sky::Cloudy)));
        assert!(read("{}", bergen(), Timestamp::now()).is_err());
    }

    #[test]
    fn a_forecast_gets_old() {
        let forecast = read(&answer(0), bergen(), Timestamp::UNIX_EPOCH).unwrap();
        let later = |seconds| Timestamp::from_second(seconds).unwrap();
        assert!(forecast.is_fresh(&bergen(), later(60)));
        assert!(!forecast.is_fresh(&bergen(), later(1860)));
        let elsewhere = Place {
            latitude: 38.7,
            ..bergen()
        };
        assert!(!forecast.is_fresh(&elsewhere, later(60)));
    }

    #[test]
    fn reads_places() {
        let answer = r#"{"results":[
            {"id":1,"name":"Berlin","latitude":52.52,"longitude":13.41,"country":"Germany","admin1":"Berlin"},
            {"id":2,"name":"Berlin","latitude":44.47,"longitude":-71.18,"country":"United States","admin1":"New Hampshire"}]}"#;
        let places = read_places(answer).unwrap();
        let regions: Vec<_> = places.iter().map(|place| &*place.region).collect();
        assert_eq!(regions, ["Germany", "New Hampshire, United States"]);
        assert!(
            read_places(r#"{"generationtime_ms":0.5}"#)
                .unwrap()
                .is_empty()
        );
    }
}
