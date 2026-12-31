//! Languages and regions: their names, which ones are in use, and how each writes dates and numbers.

use std::{collections::HashMap, env, fs};

use icu_calendar::week::{WeekInformation, WeekPreferences};
use icu_datetime::{
    DateTimeFormatter, NoCalendarFormatter,
    fieldsets::{E, M, MD, MDE, T, YM, YMD},
    input::{Date, DateTime as IcuDateTime, Time},
    preferences::HourCycle,
};
use icu_decimal::{DecimalFormatter, input::Decimal};
use icu_locale_core::Locale;
use jiff::civil::DateTime;
use serde::Deserialize;
use zbus::{Connection, OwnedObjectPath, Proxy};

use crate::config;

const SETTINGS: &str = "com.system76.CosmicSettings";
const LANGUAGES: &str = "system_locales";
const CODES: &str = "/usr/share/iso-codes/json";
const LOCALES_DIR: &str = "/usr/share/locale";

/// A language as it is in one country, which also stands for the region
#[derive(Debug, Clone, PartialEq)]
pub struct Language {
    /// What the system calls it, such as "de_DE.utf8"
    pub code: String,
    /// Native language name (autonym), e.g. "Deutsch" or "日本語"
    pub native: String,
    /// e.g. "Deutsch (Deutschland)" or "日本語 — Japanisch (Japan)"
    pub name: String,
    /// "Deutschland", or "Schweiz (Deutsch)" if a country has several
    pub region: String,
}

/// What there is, and what is in use
#[derive(Debug, Clone, Default)]
pub struct Languages {
    /// By their names
    pub all: Vec<Language>,
    /// The codes of those to use, the most liked one first
    pub chosen: Vec<String>,
    /// The code of the region
    pub region: String,
}

impl Languages {
    pub fn find(&self, code: &str) -> Option<&Language> {
        let code = plain(code);
        self.all
            .iter()
            .find(|language| plain(&language.code) == code)
    }

    /// The language that this session started with
    pub fn in_use(&self) -> Option<&Language> {
        let variables = ["LC_ALL", "LC_MESSAGES", "LANG"];
        let mut values = variables.into_iter().filter_map(|name| env::var(name).ok());
        self.find(&values.find(|value| !value.is_empty())?)
    }

    pub async fn read() -> Self {
        let (list, system) = tokio::join!(list(), locale());
        let system = system.unwrap_or_else(|why| {
            eprintln!("The language can't be read: {why}");
            Vec::new()
        });
        let value = |name: &str| {
            let mut values = system.iter().filter_map(|line| line.split_once('='));
            let found = values.find(|(known, value)| *known == name && !value.is_empty());
            found.map(|(_, value)| value.to_owned())
        };
        let language = value("LANG").unwrap_or_else(|| "en_US.UTF-8".to_owned());
        let chosen = config::read(SETTINGS, LANGUAGES).filter(|codes: &Vec<_>| !codes.is_empty());
        Self {
            all: list,
            chosen: chosen.unwrap_or_else(|| vec![language.clone()]),
            region: value("LC_TIME").unwrap_or(language),
        }
    }
}

/// The code without the name of its letters, which the system writes in several ways
fn plain(code: &str) -> String {
    let (code, variant) = code.split_once('@').unwrap_or((code, ""));
    let code = code.split('.').next().unwrap_or(code);
    if variant.is_empty() {
        code.to_owned()
    } else {
        format!("{code}@{variant}")
    }
}

#[derive(Deserialize)]
struct Code {
    #[serde(default)]
    alpha_2: String,
    #[serde(default)]
    alpha_3: String,
    name: String,
    #[serde(default)]
    common_name: String,
}

/// Minimal bounds-checked GNU gettext `.mo` catalog reader (supports LE and BE).
#[derive(Debug, Clone)]
struct MoCatalog {
    bytes: Vec<u8>,
    big_endian: bool,
    count: usize,
    orig_offset: usize,
    trans_offset: usize,
}

impl MoCatalog {
    fn parse(bytes: Vec<u8>) -> Option<Self> {
        if bytes.len() < 28 {
            return None;
        }
        let magic = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
        let big_endian = match magic {
            0x9504_12de => false,
            0xde12_0495 => true,
            _ => return None,
        };
        let read_u32 = |offset: usize| -> Option<u32> {
            let slice: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
            Some(if big_endian {
                u32::from_be_bytes(slice)
            } else {
                u32::from_le_bytes(slice)
            })
        };
        let count = usize::try_from(read_u32(8)?).ok()?;
        let orig_offset = usize::try_from(read_u32(12)?).ok()?;
        let trans_offset = usize::try_from(read_u32(16)?).ok()?;
        let table_bytes = count.checked_mul(8)?;
        let orig_end = orig_offset.checked_add(table_bytes)?;
        let trans_end = trans_offset.checked_add(table_bytes)?;
        if orig_end > bytes.len() || trans_end > bytes.len() {
            return None;
        }
        Some(Self {
            bytes,
            big_endian,
            count,
            orig_offset,
            trans_offset,
        })
    }

    fn load_file(path: &std::path::Path) -> Option<Self> {
        Self::parse(fs::read(path).ok()?)
    }

    fn read_u32(&self, offset: usize) -> Option<u32> {
        let slice: [u8; 4] = self.bytes.get(offset..offset + 4)?.try_into().ok()?;
        Some(if self.big_endian {
            u32::from_be_bytes(slice)
        } else {
            u32::from_le_bytes(slice)
        })
    }

    fn entry_str(&self, table_offset: usize, index: usize) -> Option<&str> {
        let entry = table_offset.checked_add(index.checked_mul(8)?)?;
        let len = usize::try_from(self.read_u32(entry)?).ok()?;
        let offset = usize::try_from(self.read_u32(entry + 4)?).ok()?;
        let end = offset.checked_add(len)?;
        std::str::from_utf8(self.bytes.get(offset..end)?).ok()
    }

    fn get(&self, msgid: &str) -> Option<&str> {
        if msgid.is_empty() {
            return None;
        }
        let target = msgid.as_bytes();
        let (mut lo, mut hi) = (0usize, self.count);
        let mut sorted = true;
        let mut prev: Option<&[u8]> = None;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let Some(cand) = self.entry_str(self.orig_offset, mid).map(str::as_bytes) else {
                sorted = false;
                break;
            };
            if let Some(p) = prev
                && cand == p
            {
                sorted = false;
                break;
            }
            prev = Some(cand);
            match cand.cmp(target) {
                std::cmp::Ordering::Equal => {
                    let translated = self.entry_str(self.trans_offset, mid)?;
                    return (!translated.is_empty()).then_some(translated);
                }
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        if !sorted {
            for index in 0..self.count {
                if self.entry_str(self.orig_offset, index) == Some(msgid) {
                    let translated = self.entry_str(self.trans_offset, index)?;
                    return (!translated.is_empty()).then_some(translated);
                }
            }
        }
        None
    }
}

/// Expands a POSIX or BCP-47 locale string (e.g. `zh_CN.UTF-8`, `de-DE`, or `sr_RS@latin`)
/// into `/usr/share/locale/` candidates.
fn locale_dir_candidates(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let plain = plain(trimmed);
    let (place, variant) = plain.split_once('@').unwrap_or((&plain, ""));
    if place.eq_ignore_ascii_case("C") || place.eq_ignore_ascii_case("POSIX") {
        return Vec::new();
    }
    let (lang, region) = place.split_once(['_', '-']).unwrap_or((place, ""));
    let mut out = Vec::new();
    let mut push = |cand: String| {
        if !cand.is_empty() && !out.contains(&cand) {
            out.push(cand);
        }
    };
    if !region.is_empty() && !variant.is_empty() {
        push(format!("{lang}_{region}@{variant}"));
    }
    if !variant.is_empty() {
        push(format!("{lang}@{variant}"));
    }
    if !region.is_empty() {
        push(format!("{lang}_{region}"));
    }
    push(lang.to_owned());
    out
}

/// True when a locale string names English, such as `en`, `en_US.UTF-8`, or `en-GB`.
fn is_english(raw: &str) -> bool {
    let base = raw.trim().split(['.', '@']).next().unwrap_or(raw);
    base.split(['_', '-'])
        .next()
        .is_some_and(|lang| lang.eq_ignore_ascii_case("en"))
}

/// Resolves active UI locale directory candidates following Bluecosm's env precedence.
fn ui_locale_candidates() -> Vec<String> {
    ui_locale_candidates_from(|key| env::var(key).ok())
}

fn ui_locale_candidates_from(get: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut push_all = |raw: &str| {
        for cand in locale_dir_candidates(raw) {
            if !out.contains(&cand) {
                out.push(cand);
            }
        }
    };
    if let Some(override_lang) = get("BLUECOSM_LANG") {
        let trimmed = override_lang.trim();
        if !trimmed.is_empty() {
            if trimmed.eq_ignore_ascii_case("qps-ploc") {
                return Vec::new();
            }
            push_all(trimmed);
            return out;
        }
    }
    if let Some(lc_all) = get("LC_ALL") {
        let trimmed = lc_all.trim();
        if !trimmed.is_empty() {
            let base = trimmed.split('.').next().unwrap_or(trimmed);
            if base.eq_ignore_ascii_case("C") || base.eq_ignore_ascii_case("POSIX") {
                return Vec::new();
            }
            push_all(trimmed);
            return out;
        }
    }
    if let Some(languages) = get("LANGUAGE") {
        for part in languages.split(':') {
            let base = part.trim().split('.').next().unwrap_or(part);
            if base.eq_ignore_ascii_case("C") || base.eq_ignore_ascii_case("POSIX") {
                return out;
            }
            push_all(part);
            if is_english(part) {
                return out;
            }
        }
    }
    for var in ["LC_MESSAGES", "LANG"] {
        if let Some(val) = get(var) {
            push_all(&val);
            if is_english(&val) {
                return out;
            }
        }
    }
    out
}

/// Shortens an iso-codes name like `"Spanish; Castilian"` or `"Greek, Modern (1453-)"`.
fn shorten_iso_name(name: &str) -> String {
    name.split([';', '(', ','])
        .next()
        .unwrap_or(name)
        .trim()
        .to_owned()
}

/// Loads the first available `.mo` catalog for `domain` across `candidates` with caching.
fn load_iso_catalog<'a>(
    cache: &'a mut HashMap<(String, String), Option<MoCatalog>>,
    candidates: &[String],
    domain: &str,
) -> Option<&'a MoCatalog> {
    let mut found_dir: Option<String> = None;
    for dir in candidates {
        let key = (dir.clone(), domain.to_owned());
        let exists = cache
            .entry(key)
            .or_insert_with(|| {
                let path = std::path::Path::new(LOCALES_DIR)
                    .join(dir)
                    .join("LC_MESSAGES")
                    .join(format!("{domain}.mo"));
                MoCatalog::load_file(&path)
            })
            .is_some();
        if exists {
            found_dir = Some(dir.clone());
            break;
        }
    }
    let dir = found_dir?;
    cache.get(&(dir, domain.to_owned()))?.as_ref()
}

/// Reads raw English iso-codes names keyed by both alpha-2 and alpha-3 codes.
fn raw_names(table: &str) -> HashMap<String, String> {
    let read = || -> Option<HashMap<String, Vec<Code>>> {
        let words = fs::read_to_string(format!("{CODES}/iso_{table}.json")).ok()?;
        serde_json::from_str(&words)
            .inspect_err(|why| eprintln!("The names of languages can't be read: {why}"))
            .ok()
    };
    let codes = read().unwrap_or_default().into_values().flatten();
    let mut names = HashMap::new();
    for code in codes {
        let name = if code.common_name.is_empty() {
            code.name
        } else {
            code.common_name
        };
        for key in [code.alpha_2, code.alpha_3] {
            if !key.is_empty() {
                names.insert(key, name.clone());
            }
        }
    }
    names
}

/// Translates raw iso-codes entries using the active UI locale's `.mo` catalog, falling back to `domains`.
fn translate_table(
    raw: &HashMap<String, String>,
    cache: &mut HashMap<(String, String), Option<MoCatalog>>,
    candidates: &[String],
    domains: &[&str],
) -> HashMap<String, String> {
    raw.iter()
        .map(|(code, msgid)| {
            let mut translated = None;
            for domain in domains {
                if let Some(hit) =
                    load_iso_catalog(cache, candidates, domain).and_then(|cat| cat.get(msgid))
                {
                    translated = Some(shorten_iso_name(hit));
                    break;
                }
            }
            (
                code.clone(),
                translated.unwrap_or_else(|| shorten_iso_name(msgid)),
            )
        })
        .collect()
}

async fn list() -> Vec<Language> {
    let list = tokio::process::Command::new("locale")
        .arg("-a")
        .output()
        .await;
    let list = list
        .inspect_err(|why| eprintln!("The languages can't be listed: {why}"))
        .map(|list| String::from_utf8_lossy(&list.stdout).into_owned());
    // The tables are large
    let named = tokio::task::spawn_blocking(move || {
        let list = list.unwrap_or_default();
        let raw_languages = raw_names("639-3");
        let raw_countries = raw_names("3166-1");
        let ui_candidates = ui_locale_candidates();
        let mut cache = HashMap::new();
        let languages = translate_table(
            &raw_languages,
            &mut cache,
            &ui_candidates,
            &["iso_639-3", "iso_639-2"],
        );
        let countries =
            translate_table(&raw_countries, &mut cache, &ui_candidates, &["iso_3166-1"]);
        let mut autonyms = HashMap::new();
        for line in list.lines().map(str::trim) {
            let letters = line.split('@').next().and_then(|c| c.split_once('.'));
            let is_modern = letters.is_some_and(|(_, letters)| {
                letters.eq_ignore_ascii_case("utf8") || letters.eq_ignore_ascii_case("utf-8")
            });
            if !is_modern {
                continue;
            }
            let p = plain(line);
            let place = p.split('@').next().unwrap_or(&p);
            let Some((lang_code, _)) = place.split_once('_') else {
                continue;
            };
            let Some(msgid) = raw_languages.get(lang_code) else {
                continue;
            };
            let cands = locale_dir_candidates(line);
            let native = ["iso_639-3", "iso_639-2"].into_iter().find_map(|domain| {
                load_iso_catalog(&mut cache, &cands, domain)
                    .and_then(|cat| cat.get(msgid))
                    .map(shorten_iso_name)
            });
            if let Some(native) = native {
                autonyms.insert(p, native);
            }
        }
        name_all_with_autonyms(&list, &languages, &countries, &autonyms)
    });
    named.await.unwrap_or_default()
}

#[cfg(test)]
fn name_all(
    list: &str,
    languages: &HashMap<String, String>,
    countries: &HashMap<String, String>,
) -> Vec<Language> {
    name_all_with_autonyms(list, languages, countries, &HashMap::new())
}

fn name_all_with_autonyms(
    list: &str,
    languages: &HashMap<String, String>,
    countries: &HashMap<String, String>,
    autonyms: &HashMap<String, String>,
) -> Vec<Language> {
    // One language can be there with several names for its letters
    let mut codes: HashMap<String, &str> = HashMap::new();
    for code in list.lines().map(str::trim) {
        let letters = code.split('@').next().and_then(|code| code.split_once('.'));
        let is_modern = letters.is_some_and(|(_, letters)| {
            letters.eq_ignore_ascii_case("utf8") || letters.eq_ignore_ascii_case("utf-8")
        });
        if is_modern {
            codes.insert(plain(code), code);
        }
    }
    let known: Vec<_> = codes
        .iter()
        .filter_map(|(plain, code)| {
            let (place, variant) = plain.split_once('@').unwrap_or((plain, ""));
            let (language, country) = place.split_once('_')?;
            let language = languages.get(language)?.clone();
            let native = autonyms.get(plain).cloned().unwrap_or_default();
            let language = match variant.chars().next() {
                Some(first) => {
                    let rest = &variant[first.len_utf8()..];
                    format!("{language}, {}{rest}", first.to_uppercase())
                }
                None => language,
            };
            Some((*code, native, language, countries.get(country)?))
        })
        .collect();
    let mut all: Vec<Language> = known
        .iter()
        .map(|(code, native, language, country)| {
            let several = known.iter().filter(|(.., other)| other == country).count() > 1;
            let show_native = !native.is_empty() && !native.eq_ignore_ascii_case(language);
            let name = if show_native {
                format!("{native} — {language} ({country})")
            } else {
                format!("{language} ({country})")
            };
            Language {
                code: (*code).to_owned(),
                native: native.clone(),
                name,
                region: if several {
                    format!("{country} ({language})")
                } else {
                    (*country).clone()
                },
            }
        })
        .collect();
    all.sort_by(|one, other| one.name.cmp(&other.name));
    all
}

const LOCALE: &str = "org.freedesktop.locale1";

async fn locale() -> zbus::Result<Vec<String>> {
    let system = Connection::system().await?;
    let service = Proxy::new(&system, LOCALE, "/org/freedesktop/locale1", LOCALE).await?;
    service.get_property("Locale").await
}

/// Uses this language and this region for everybody from the next login on.
pub async fn set_locale(language: &str, region: &str) -> zbus::Result<()> {
    let mut settings = vec![format!("LANG={language}")];
    let parts = [
        "ADDRESS",
        "IDENTIFICATION",
        "MEASUREMENT",
        "MONETARY",
        "NAME",
        "NUMERIC",
        "PAPER",
        "TELEPHONE",
        "TIME",
    ];
    settings.extend(parts.map(|part| format!("LC_{part}={region}")));
    let system = Connection::system().await?;
    let service = Proxy::new(&system, LOCALE, "/org/freedesktop/locale1", LOCALE).await?;
    service.call("SetLocale", &(settings, true)).await
}

/// Uses these languages, the most liked one first.
pub async fn set_languages(codes: Vec<String>, region: String) -> zbus::Result<()> {
    config::write(SETTINGS, LANGUAGES, &codes)
        .map_err(|why| zbus::Error::Failure(why.to_string()))?;
    if let Some(first) = codes.first() {
        set_locale(first, &region).await?;
    }
    follow_up(&fallbacks(&codes))?;

    // For others that ask what somebody speaks, such as the login screen
    let system = Connection::system().await?;
    let service = "org.freedesktop.Accounts";
    let accounts = Proxy::new(&system, service, "/org/freedesktop/Accounts", service).await?;
    let id = fs::metadata("/proc/self").map(|own| std::os::unix::fs::MetadataExt::uid(&own))?;
    let user: OwnedObjectPath = accounts.call("FindUserById", &(i64::from(id),)).await?;
    let user = Proxy::new(&system, service, user, "org.freedesktop.Accounts.User").await?;
    user.call("SetLanguages", &(codes,)).await
}

/// Has apps look for these languages in turn where they lack a translation. Fedora reads this file
/// at login. The accounts service keeps such a list as well, but nothing tells apps about it.
fn follow_up(languages: &str) -> std::io::Result<()> {
    let Some(home) = std::env::home_dir() else {
        return Ok(());
    };
    let file = home.join(".i18n");
    let old = match fs::read_to_string(&file) {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => return Err(why),
        old => old.unwrap_or_default(),
    };
    fs::write(file, with_languages(&old, languages))
}

/// The same settings with these languages. The other lines may be somebody's own.
fn with_languages(old: &str, languages: &str) -> String {
    let kept = old
        .lines()
        .filter(|line| !line.trim_start().starts_with("LANGUAGE="));
    let kept: String = kept.map(|line| format!("{line}\n")).collect();
    format!("{kept}LANGUAGE={languages}\n")
}

/// "de_DE:de:en_US:en". Everything is in English already, so nothing comes after that.
fn fallbacks(codes: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for code in codes {
        let code = code.split(['.', '@']).next().unwrap_or(code);
        let language = code.split('_').next().unwrap_or(code);
        for part in [code, language] {
            if !parts.iter().any(|known| known == part) {
                parts.push(part.to_owned());
            }
        }
        if language == "en" {
            break;
        }
    }
    parts.join(":")
}

/// Ends the session, as COSMIC's own question about that does
pub async fn log_out() -> zbus::Result<()> {
    let session = Connection::session().await?;
    let name = "com.system76.CosmicSession";
    let service = Proxy::new(&session, name, "/com/system76/CosmicSession", name).await?;
    service.call("Exit", &()).await
}

/// How a region writes dates, times and numbers
#[derive(Debug, Clone)]
pub struct Formats {
    locale: Locale,
    has_24_hours: bool,
}

/// Regional measurement units preference (localized by UI layer via Fluent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasurementUnits {
    /// Kilometres, °C
    Metric,
    /// Miles, °F
    Imperial,
    /// Miles, °C
    Uk,
}

impl MeasurementUnits {
    pub const fn uses_fahrenheit(self) -> bool {
        matches!(self, Self::Imperial)
    }

    pub const fn uses_miles(self) -> bool {
        matches!(self, Self::Imperial | Self::Uk)
    }
}

/// Regional paper size preference (localized by UI layer via Fluent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperSize {
    A4,
    Letter,
}

impl Formats {
    /// Formats for the current process locale environment.
    pub fn of_env() -> Self {
        let code = ["LC_ALL", "LC_TIME", "LANG"]
            .into_iter()
            .filter_map(|name| env::var(name).ok())
            .find(|value| !value.is_empty())
            .unwrap_or_else(|| "en_US.UTF-8".to_owned());
        Self::of(&code, None)
    }

    /// The usual ones there, unless somebody prefers another clock
    pub fn of(code: &str, has_24_hours: Option<bool>) -> Self {
        let mut formats = Self {
            locale: tag(code),
            has_24_hours: true,
        };
        formats.has_24_hours = has_24_hours.unwrap_or_else(|| formats.usually_24_hours());
        formats
    }

    pub fn has_24_hours(&self) -> bool {
        self.has_24_hours
    }

    /// Whether one in the afternoon is 13 there
    pub fn usually_24_hours(&self) -> bool {
        let one = Time::try_new(13, 0, 0, 0).expect("the time exists");
        let clock = NoCalendarFormatter::try_new((&self.locale).into(), T::hm());
        clock.is_ok_and(|clock| {
            // It may write other digits, but there are never letters or a 1 on their own
            let afternoon = clock.format(&one).to_string();
            let morning = Time::try_new(1, 0, 0, 0).expect("the time exists");
            let same = |text: &str| {
                text.chars()
                    .filter(|sign| sign.is_numeric())
                    .collect::<String>()
            };
            same(&afternoon).trim_start_matches('0')
                != same(&clock.format(&morning).to_string()).trim_start_matches('0')
        })
    }

    /// How many days after Monday the week starts there
    pub fn usual_first_day(&self) -> usize {
        let week = WeekInformation::try_new(WeekPreferences::from(&self.locale));
        week.map_or(6, |week| week.first_weekday as usize - 1)
    }

    fn date<F>(&self, time: DateTime, fields: F) -> String
    where
        F: Fields,
    {
        let day = Date::try_new_gregorian(time.year().into(), time.month() as u8, time.day() as u8);
        day.map(|day| fields.write(&self.locale, day))
            .unwrap_or_default()
    }

    /// "24.12.2026"
    pub fn day(&self, time: DateTime) -> String {
        self.date(time, YMD::medium())
    }

    /// "24. Dezember 2026"
    pub fn long_day(&self, time: DateTime) -> String {
        self.date(time, YMD::long())
    }

    /// "24. Dez."
    pub fn short_day(&self, time: DateTime) -> String {
        self.date(time, MD::medium())
    }

    /// "Donnerstag, 24. Dezember"
    pub fn day_of_week(&self, time: DateTime) -> String {
        self.date(time, MDE::long())
    }

    /// "Do"
    pub fn short_weekday(&self, time: DateTime) -> String {
        self.date(time, E::short())
    }

    /// "Dezember"
    pub fn month(&self, date: jiff::civil::Date) -> String {
        self.date(date.at(0, 0, 0, 0), M::long())
    }

    /// "Dezember 2026"
    pub fn month_year(&self, date: jiff::civil::Date) -> String {
        self.date(date.at(0, 0, 0, 0), YM::long())
    }

    /// "24. Dezember"
    pub fn long_month_day(&self, date: jiff::civil::Date) -> String {
        self.date(date.at(0, 0, 0, 0), MD::long())
    }

    /// "24. Dezember 2026, 13:21" (respects 12h/24h preference)
    pub fn day_time(&self, time: DateTime) -> String {
        let mut wishes = icu_datetime::DateTimeFormatterPreferences::from(&self.locale);
        wishes.hour_cycle = Some(if self.has_24_hours {
            HourCycle::H23
        } else {
            HourCycle::H12
        });
        let date =
            Date::try_new_gregorian(time.year().into(), time.month() as u8, time.day() as u8).ok();
        let clock = Time::try_new(
            time.hour() as u8,
            time.minute() as u8,
            time.second() as u8,
            0,
        )
        .ok();
        let fmt = DateTimeFormatter::try_new(wishes, YMD::long().with_time_hm()).ok();
        fmt.zip(date.zip(clock))
            .map(|(fmt, (date, time))| fmt.format(&IcuDateTime { date, time }).to_string())
            .unwrap_or_default()
    }

    /// Seven localized short weekday names starting at `first_day` (0 = Monday .. 6 = Sunday).
    pub fn short_weekdays(&self, first_day: usize) -> [String; 7] {
        // 2026-01-05 is a Monday.
        std::array::from_fn(|index| {
            let day = 5 + ((first_day + index) % 7) as i8;
            let date = jiff::civil::date(2026, 1, day);
            self.short_weekday(date.at(0, 0, 0, 0))
        })
    }

    /// Localized full weekday name for `day` (0 = Monday .. 6 = Sunday).
    pub fn long_weekday(&self, day: usize) -> String {
        let date = jiff::civil::date(2026, 1, 5 + (day % 7) as i8);
        self.date(date.at(0, 0, 0, 0), E::long())
    }

    /// "01:21"
    pub fn time(&self, time: DateTime, seconds: bool) -> String {
        let mut wishes = icu_datetime::DateTimeFormatterPreferences::from(&self.locale);
        wishes.hour_cycle = Some(if self.has_24_hours {
            HourCycle::H23
        } else {
            HourCycle::H12
        });
        let fields = if seconds { T::hms() } else { T::hm() };
        let (hour, minute, second) = (time.hour() as u8, time.minute() as u8, time.second() as u8);
        let clock = NoCalendarFormatter::try_new(wishes, fields).ok();
        let time = Time::try_new(hour, minute, second, 0).ok();
        let written = clock
            .zip(time)
            .map(|(clock, time)| clock.format(&time).to_string());
        written.unwrap_or_default()
    }

    /// A number with this many digits after the point
    pub fn number(&self, digits: i64, after: i16) -> String {
        let mut number = Decimal::from(digits);
        number.multiply_pow10(-after);
        let numbers = DecimalFormatter::try_new((&self.locale).into(), Default::default());
        numbers.map_or_else(
            |_| number.to_string(),
            |numbers| numbers.format(&number).to_string(),
        )
    }

    fn country(&self) -> &str {
        self.locale
            .id
            .region
            .as_ref()
            .map_or("", |region| region.as_str())
    }

    /// The units for distances and temperatures
    pub fn units(&self) -> MeasurementUnits {
        match self.country() {
            "US" | "PR" | "LR" => MeasurementUnits::Imperial,
            "GB" => MeasurementUnits::Uk,
            _ => MeasurementUnits::Metric,
        }
    }

    pub fn paper(&self) -> PaperSize {
        match self.country() {
            "US" | "CA" | "MX" | "PH" | "PR" | "CL" | "CO" | "CR" | "GT" | "NI" | "PA" | "SV"
            | "VE" | "DO" => PaperSize::Letter,
            _ => PaperSize::A4,
        }
    }
}

/// A part of a date that can be written
trait Fields {
    fn write(self, locale: &Locale, day: Date<icu_calendar::Gregorian>) -> String;
}

macro_rules! fields {
    ($($fields:ty),*) => {$(
        impl Fields for $fields {
            fn write(self, locale: &Locale, day: Date<icu_calendar::Gregorian>) -> String {
                let dates = DateTimeFormatter::try_new(locale.into(), self);
                dates.map(|dates| dates.format(&day).to_string()).unwrap_or_default()
            }
        }
    )*};
}

fields!(YMD, YM, M, MD, MDE, E);

/// "de-DE" for "de_DE.utf8"
fn tag(code: &str) -> Locale {
    let plain = plain(code);
    let (place, variant) = plain.split_once('@').unwrap_or((&plain, ""));
    let (language, country) = place.split_once('_').unwrap_or((place, ""));
    let letters = match variant {
        "latin" => "-Latn",
        "cyrillic" => "-Cyrl",
        "devanagari" => "-Deva",
        _ => "",
    };
    let tag = format!("{language}{letters}-{country}");
    let tag = tag.trim_end_matches('-');
    tag.parse()
        .or_else(|_| "en-US".parse())
        .expect("English is a language")
}

/// What an app would ask before it closes, in a few languages
pub struct Words {
    pub ask: &'static str,
    pub saved: &'static str,
    pub words: &'static str,
    pub discard: &'static str,
    pub cancel: &'static str,
    pub save: &'static str,
}

/// The same question in this language, or in English
pub fn words(code: &str) -> Words {
    let [ask, saved, words, discard, cancel, save] = match code.split('_').next().unwrap_or(code) {
        "de" => [
            "Änderungen an „Notizen“ speichern?",
            "Zuletzt gespeichert",
            "Wörter",
            "Verwerfen",
            "Abbrechen",
            "Speichern",
        ],
        "fr" => [
            "Enregistrer les modifications de « Notes » ?",
            "Enregistré le",
            "mots",
            "Abandonner",
            "Annuler",
            "Enregistrer",
        ],
        "ja" => [
            "「メモ」への変更を保存しますか？",
            "最終保存",
            "語",
            "破棄",
            "キャンセル",
            "保存",
        ],
        "nb" | "nn" => [
            "Lagre endringene i «Notater»?",
            "Sist lagret",
            "ord",
            "Forkast",
            "Avbryt",
            "Lagre",
        ],
        "es" => [
            "¿Guardar los cambios de «Notas»?",
            "Guardado",
            "palabras",
            "Descartar",
            "Cancelar",
            "Guardar",
        ],
        "it" => [
            "Salvare le modifiche a «Note»?",
            "Ultimo salvataggio",
            "parole",
            "Non salvare",
            "Annulla",
            "Salva",
        ],
        "nl" => [
            "Wijzigingen in ‘Notities’ opslaan?",
            "Laatst opgeslagen",
            "woorden",
            "Verwerpen",
            "Annuleren",
            "Opslaan",
        ],
        "sv" => [
            "Spara ändringarna i ”Anteckningar”?",
            "Senast sparad",
            "ord",
            "Förkasta",
            "Avbryt",
            "Spara",
        ],
        "da" => [
            "Gem ændringerne i »Noter«?",
            "Sidst gemt",
            "ord",
            "Kassér",
            "Annuller",
            "Gem",
        ],
        _ => [
            "Save changes to “Notes”?",
            "Last saved",
            "words",
            "Discard",
            "Cancel",
            "Save",
        ],
    };
    Words {
        ask,
        saved,
        words,
        discard,
        cancel,
        save,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time() -> DateTime {
        jiff::civil::date(2026, 12, 24).at(13, 21, 5, 0)
    }

    #[test]
    fn writes_like_the_region() {
        let german = Formats::of("de_DE.utf8", None);
        assert_eq!(german.day(time()), "24.12.2026");
        assert_eq!(german.day_of_week(time()), "Donnerstag, 24. Dezember");
        assert_eq!(german.time(time(), false), "13:21");
        assert_eq!(german.number(123_456_789, 2), "1.234.567,89");
        assert_eq!(
            (german.usually_24_hours(), german.usual_first_day()),
            (true, 0)
        );
        assert_eq!(
            (german.units(), german.paper()),
            (MeasurementUnits::Metric, PaperSize::A4)
        );
        assert_eq!(german.month(time().date()), "Dezember");
        assert_eq!(german.month_year(time().date()), "Dezember 2026");
        assert_eq!(german.long_month_day(time().date()), "24. Dezember");
        assert!(german.day_time(time()).contains("13:21"));
        assert_eq!(german.short_weekdays(0).len(), 7);
        assert_eq!(german.long_weekday(0), "Montag");

        let american = Formats::of("en_US.UTF-8", None);
        assert_eq!(american.long_day(time()), "December 24, 2026");
        assert_eq!(
            american.time(time(), true).replace('\u{202f}', " "),
            "1:21:05 PM"
        );
        assert_eq!(
            (american.usually_24_hours(), american.usual_first_day()),
            (false, 6)
        );
        assert_eq!(
            Formats::of("en_US", Some(true)).time(time(), false),
            "13:21"
        );
        assert_eq!(tag("sr_RS.utf8@latin").to_string(), "sr-Latn-RS");
    }

    #[test]
    fn names_languages_once() {
        let table = |pairs: &[(&str, &str)]| {
            let pairs = pairs.iter();
            pairs
                .map(|(code, name)| ((*code).to_owned(), (*name).to_owned()))
                .collect()
        };
        let languages = table(&[("de", "German"), ("fr", "French"), ("sr", "Serbian")]);
        let countries = table(&[("CH", "Switzerland"), ("AT", "Austria"), ("RS", "Serbia")]);
        let list = "C\nC.utf8\nde_AT\nde_AT.utf8\nde_AT.UTF-8\nde_CH.utf8\nfr_CH.utf8\n\
                    fr_CH.iso88591\nsr_RS.utf8@latin\nxx_AT.utf8\n";
        let all = name_all(list, &languages, &countries);
        let names: Vec<_> = all.iter().map(|one| (&*one.name, &*one.region)).collect();
        assert_eq!(
            names,
            [
                ("French (Switzerland)", "Switzerland (French)"),
                ("German (Austria)", "Austria"),
                ("German (Switzerland)", "Switzerland (German)"),
                ("Serbian, Latin (Serbia)", "Serbia"),
            ]
        );
    }

    #[test]
    fn keeps_the_other_settings_for_login() {
        let old = "LC_TIME=sv_SE.UTF-8\nLANGUAGE=en_US:en\n";
        let new = super::with_languages(old, "de_DE:de");
        assert_eq!(new, "LC_TIME=sv_SE.UTF-8\nLANGUAGE=de_DE:de\n");
    }

    #[test]
    fn falls_back_to_the_next_language() {
        let codes = ["de_AT.utf8", "de_DE.utf8", "en_US.utf8", "fr_FR.utf8"];
        assert_eq!(
            fallbacks(&codes.map(str::to_owned)),
            "de_AT:de:de_DE:en_US:en"
        );
    }

    #[test]
    fn normalizes_hyphenated_locales_and_stops_at_english() {
        assert_eq!(locale_dir_candidates("de-DE"), vec!["de_DE", "de"]);
        assert_eq!(
            locale_dir_candidates("sr-RS@latin"),
            vec!["sr_RS@latin", "sr@latin", "sr_RS", "sr"]
        );

        let from = |pairs: &[(&str, &str)]| {
            let map: HashMap<_, _> = pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            ui_locale_candidates_from(|key| map.get(key).cloned())
        };
        assert_eq!(
            from(&[("LANGUAGE", "en_US.UTF-8"), ("LANG", "de_DE.UTF-8")]),
            vec!["en_US", "en"]
        );
        assert_eq!(
            from(&[("LANGUAGE", "de:en"), ("LANG", "fr_FR.UTF-8")]),
            vec!["de", "en"]
        );
        assert_eq!(
            from(&[("LC_MESSAGES", "en_GB"), ("LANG", "de_DE.UTF-8")]),
            vec!["en_GB", "en"]
        );
        assert_eq!(from(&[("BLUECOSM_LANG", "de-DE")]), vec!["de_DE", "de"]);
    }

    fn build_mo(pairs: &[(&str, &str)], big_endian: bool) -> Vec<u8> {
        let mut sorted: Vec<_> = pairs.to_vec();
        sorted.sort_by_key(|(k, _)| *k);
        let count = sorted.len() as u32;
        let orig_offset = 28u32;
        let trans_offset = orig_offset + count * 8;
        let mut data_offset = trans_offset + count * 8;
        let mut out = Vec::new();
        let push_u32 = |buf: &mut Vec<u8>, v: u32| {
            buf.extend_from_slice(&if big_endian {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            });
        };
        push_u32(&mut out, 0x9504_12de);
        push_u32(&mut out, 0);
        push_u32(&mut out, count);
        push_u32(&mut out, orig_offset);
        push_u32(&mut out, trans_offset);
        push_u32(&mut out, 0);
        push_u32(&mut out, 0);
        let mut strings = Vec::new();
        for (orig, _) in &sorted {
            push_u32(&mut out, orig.len() as u32);
            push_u32(&mut out, data_offset);
            data_offset += orig.len() as u32 + 1;
            strings.extend_from_slice(orig.as_bytes());
            strings.push(0);
        }
        for (_, trans) in &sorted {
            push_u32(&mut out, trans.len() as u32);
            push_u32(&mut out, data_offset);
            data_offset += trans.len() as u32 + 1;
            strings.extend_from_slice(trans.as_bytes());
            strings.push(0);
        }
        out.extend_from_slice(&strings);
        out
    }

    #[test]
    fn parses_mo_catalogs_and_pairs_autonyms() {
        for be in [false, true] {
            let bytes = build_mo(
                &[("", "meta"), ("German", "Deutsch"), ("Japan", "Japan")],
                be,
            );
            let cat = MoCatalog::parse(bytes).expect("valid mo");
            assert_eq!(cat.get("German"), Some("Deutsch"));
            assert_eq!(cat.get("Japan"), Some("Japan"));
            assert_eq!(cat.get(""), None);
            assert_eq!(cat.get("Missing"), None);
        }
        assert!(MoCatalog::parse(vec![0; 10]).is_none());
        assert!(MoCatalog::parse(vec![0; 40]).is_none());

        let languages = HashMap::from([
            ("de".to_owned(), "German".to_owned()),
            ("ja".to_owned(), "Japanese".to_owned()),
        ]);
        let countries = HashMap::from([
            ("DE".to_owned(), "Germany".to_owned()),
            ("JP".to_owned(), "Japan".to_owned()),
        ]);
        let autonyms = HashMap::from([
            ("de_DE".to_owned(), "Deutsch".to_owned()),
            ("ja_JP".to_owned(), "日本語".to_owned()),
        ]);
        let all = name_all_with_autonyms(
            "de_DE.utf8\nja_JP.utf8\n",
            &languages,
            &countries,
            &autonyms,
        );
        assert_eq!(all[0].name, "Deutsch — German (Germany)");
        assert_eq!(all[0].native, "Deutsch");
        assert_eq!(all[1].name, "日本語 — Japanese (Japan)");
        assert_eq!(all[1].native, "日本語");

        // When translated name already matches autonym, do not duplicate it.
        let same_langs = HashMap::from([("de".to_owned(), "Deutsch".to_owned())]);
        let same = name_all_with_autonyms("de_DE.utf8\n", &same_langs, &countries, &autonyms);
        assert_eq!(same[0].name, "Deutsch (Germany)");

        // Smoke-check system iso-codes catalogs when installed.
        let path = std::path::Path::new(LOCALES_DIR).join("de/LC_MESSAGES/iso_639-3.mo");
        if path.is_file() {
            let cat = MoCatalog::load_file(&path).expect("system iso_639-3.mo");
            assert_eq!(cat.get("German"), Some("Deutsch"));
            let cpath = std::path::Path::new(LOCALES_DIR).join("de/LC_MESSAGES/iso_3166-1.mo");
            let ccat = MoCatalog::load_file(&cpath).expect("system iso_3166-1.mo");
            assert_eq!(ccat.get("Germany"), Some("Deutschland"));
        }
    }
}
