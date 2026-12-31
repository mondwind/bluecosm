// SPDX-License-Identifier: GPL-3.0-only
//! Bluecosm localization loader, POSIX locale fallback chain, and dev pseudo-locale (`qps-ploc`).

use std::sync::{LazyLock, OnceLock};

use i18n_embed::{fluent::FluentLanguageLoader, unic_langid::LanguageIdentifier};
use rust_embed::RustEmbed;

const PSEUDO_TAG: &str = "qps-ploc";

static PSEUDO: OnceLock<bool> = OnceLock::new();

/// Whether `BLUECOSM_LANG=qps-ploc` pseudo-localization is active for this process.
pub fn is_pseudo_locale() -> bool {
    *PSEUDO.get_or_init(|| {
        std::env::var("BLUECOSM_LANG")
            .ok()
            .is_some_and(|v| v.trim().eq_ignore_ascii_case(PSEUDO_TAG))
    })
}

/// Parses a POSIX locale string (e.g. `de_AT.UTF-8@euro`) into a [`LanguageIdentifier`].
/// Returns `None` for empty strings, invalid tags, or `C`/`POSIX`.
pub fn parse_posix_locale(raw: &str) -> Option<LanguageIdentifier> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_codeset = trimmed.split('.').next().unwrap_or(trimmed);
    let (base, modifier) = without_codeset
        .split_once('@')
        .unwrap_or((without_codeset, ""));
    let normalized = base.replace('_', "-");
    if normalized.eq_ignore_ascii_case("C") || normalized.eq_ignore_ascii_case("POSIX") {
        return None;
    }
    let tag = match modifier {
        "latin" => {
            if let Some((lang, region)) = normalized.split_once('-') {
                format!("{lang}-Latn-{region}")
            } else {
                format!("{normalized}-Latn")
            }
        }
        _ => normalized,
    };
    tag.parse::<LanguageIdentifier>().ok()
}

/// Resolves preferred UI languages following Bluecosm's precedence order:
/// `BLUECOSM_LANG` -> `LC_ALL` -> `LANGUAGE` (ignored if `LC_ALL` is `C`/`POSIX`)
/// -> `LC_MESSAGES` -> `LANG` -> fallback `en`.
pub fn requested_languages(lookup: impl Fn(&str) -> Option<String>) -> Vec<LanguageIdentifier> {
    let en: LanguageIdentifier = "en".parse().expect("valid langid");
    let mut out = Vec::new();
    let push_unique = |list: &mut Vec<LanguageIdentifier>, id: LanguageIdentifier| {
        if !list.contains(&id) {
            list.push(id);
        }
    };

    // 1. Dev/QA override
    if let Some(override_lang) = lookup("BLUECOSM_LANG") {
        let trimmed = override_lang.trim();
        if !trimmed.is_empty() {
            if trimmed.eq_ignore_ascii_case(PSEUDO_TAG) {
                push_unique(&mut out, en);
                return out;
            }
            if let Some(id) = parse_posix_locale(trimmed) {
                push_unique(&mut out, id);
                push_unique(&mut out, en);
                return out;
            }
        }
    }

    // 2. LC_ALL (if C/POSIX, stop immediately and ignore LANGUAGE)
    if let Some(lc_all) = lookup("LC_ALL") {
        let trimmed = lc_all.trim();
        if !trimmed.is_empty() {
            let base = trimmed.split('.').next().unwrap_or(trimmed);
            if base.eq_ignore_ascii_case("C") || base.eq_ignore_ascii_case("POSIX") {
                return vec![en];
            }
            if let Some(id) = parse_posix_locale(trimmed) {
                push_unique(&mut out, id);
                push_unique(&mut out, en);
                return out;
            }
        }
    }

    // 3. LANGUAGE (colon-separated fallback list from ~/.i18n)
    if let Some(languages) = lookup("LANGUAGE") {
        for part in languages.split(':') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let base = trimmed.split('.').next().unwrap_or(trimmed);
            if base.eq_ignore_ascii_case("C") || base.eq_ignore_ascii_case("POSIX") {
                push_unique(&mut out, en.clone());
                break;
            }
            if let Some(id) = parse_posix_locale(trimmed) {
                push_unique(&mut out, id);
            }
        }
    }

    // 4. LC_MESSAGES
    if let Some(lc_messages) = lookup("LC_MESSAGES")
        && let Some(id) = parse_posix_locale(&lc_messages)
    {
        push_unique(&mut out, id);
    }

    // 5. LANG
    if let Some(lang) = lookup("LANG")
        && let Some(id) = parse_posix_locale(&lang)
    {
        push_unique(&mut out, id);
    }

    // 6. Always fall back to English
    push_unique(&mut out, en);
    out
}

/// Transforms an English message into an accented, ~30%-padded pseudo-localized string
/// (e.g. `"Settings"` → `"[Şḗŧŧīƞɠş ~~~]"`).
pub fn pseudolocalize(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + input.len() / 2 + 4);
    out.push('[');
    let mut letter_count = 0usize;
    for ch in input.chars() {
        let mapped = match ch {
            'a' => 'ȧ',
            'b' => 'ƀ',
            'c' => 'ƈ',
            'd' => 'ḓ',
            'e' => 'ḗ',
            'f' => 'ƒ',
            'g' => 'ɠ',
            'h' => 'ħ',
            'i' => 'ī',
            'j' => 'ĵ',
            'k' => 'ķ',
            'l' => 'ŀ',
            'm' => 'ḿ',
            'n' => 'ƞ',
            'o' => 'ǿ',
            'p' => 'ƥ',
            'q' => 'ɋ',
            'r' => 'ř',
            's' => 'ş',
            't' => 'ŧ',
            'u' => 'ū',
            'v' => 'ṽ',
            'w' => 'ẇ',
            'x' => 'ẋ',
            'y' => 'ẏ',
            'z' => 'ẑ',
            'A' => 'Ȧ',
            'B' => 'Ɓ',
            'C' => 'Ƈ',
            'D' => 'Ḓ',
            'E' => 'Ḗ',
            'F' => 'Ƒ',
            'G' => 'Ɠ',
            'H' => 'Ħ',
            'I' => 'Ī',
            'J' => 'Ĵ',
            'K' => 'Ķ',
            'L' => 'Ŀ',
            'M' => 'Ḿ',
            'N' => 'Ƞ',
            'O' => 'Ǿ',
            'P' => 'Ƥ',
            'Q' => 'Ɋ',
            'R' => 'Ř',
            'S' => 'Ş',
            'T' => 'Ŧ',
            'U' => 'Ū',
            'V' => 'Ṽ',
            'W' => 'Ẇ',
            'X' => 'Ẋ',
            'Y' => 'Ẏ',
            'Z' => 'Ẑ',
            other => other,
        };
        if ch.is_alphabetic() {
            letter_count += 1;
        }
        out.push(mapped);
    }
    let pad = (letter_count * 3).div_ceil(10);
    if pad > 0 {
        out.push(' ');
        for _ in 0..pad {
            out.push('~');
        }
    }
    out.push(']');
    out
}

/// Applies pseudo-localization if `BLUECOSM_LANG=qps-ploc` is set; otherwise returns `text` unchanged.
#[inline]
pub fn maybe_pseudo(text: String) -> String {
    if is_pseudo_locale() {
        pseudolocalize(&text)
    } else {
        text
    }
}

/// Common domain (`common.ftl`) embedded at compile time.
#[derive(RustEmbed)]
#[folder = "i18n/"]
struct Localizations;

pub static LANGUAGE_LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let fallback: LanguageIdentifier = "en".parse().expect("valid langid");
    let loader = FluentLanguageLoader::new("common", fallback);
    let requested = requested_languages(|k| std::env::var(k).ok());
    if let Err(err) = i18n_embed::select(&loader, &Localizations, &requested) {
        eprintln!("i18n(common): failed to select language: {err}");
    }
    // Must be called after `select` loads the bundles; otherwise it is a no-op.
    loader.set_use_isolating(false);
    loader
});

/// Eagerly initializes the `common` loader before any `view()` call so debug builds never read
/// Fluent files from disk during rendering.
pub fn init() {
    let _ = LazyLock::force(&LANGUAGE_LOADER);
}

/// Look up a localized string from the `common` Fluent domain.
#[macro_export]
macro_rules! fl {
    ($message_id:literal) => {
        $crate::i18n::maybe_pseudo(i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id))
    };
    ($message_id:literal, $($args:tt)*) => {
        $crate::i18n::maybe_pseudo(i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id, $($args)*))
    };
}

/// Localized display label for regional measurement units.
pub fn units_label(units: bluecosm_core::locale::region::MeasurementUnits) -> String {
    use bluecosm_core::locale::region::MeasurementUnits;
    match units {
        MeasurementUnits::Metric => crate::fl!("common-units-metric"),
        MeasurementUnits::Imperial => crate::fl!("common-units-imperial"),
        MeasurementUnits::Uk => crate::fl!("common-units-uk"),
    }
}

/// Localized display label for regional paper sizes.
pub fn paper_label(paper: bluecosm_core::locale::region::PaperSize) -> String {
    use bluecosm_core::locale::region::PaperSize;
    match paper {
        PaperSize::A4 => crate::fl!("common-paper-a4"),
        PaperSize::Letter => crate::fl!("common-paper-letter"),
    }
}

/// Formats a structured system/update error using the `common` Fluent catalog.
pub fn format_system_error(error: &bluecosm_core::system::updates::Error) -> String {
    use bluecosm_core::system::updates::Error;
    match error {
        Error::Cancelled => String::new(),
        Error::StatusBusy => crate::fl!("common-error-status-busy"),
        Error::StatusParse(detail) => {
            crate::fl!("common-error-status-parse", detail = detail.as_str())
        }
        Error::UpdateFailed(unit) => {
            crate::fl!("common-error-update-failed", unit = (*unit).to_owned())
        }
        Error::UnitWatchLost(unit) => {
            crate::fl!("common-error-unit-watch-lost", unit = (*unit).to_owned())
        }
        Error::StartFailed { program, detail } => crate::fl!(
            "common-error-start-failed",
            program = program.as_str(),
            detail = detail.as_str()
        ),
        Error::EmptyFailure => crate::fl!("common-error-empty-failure"),
        Error::VirtualMachinesRunning => crate::fl!("common-error-vms-running"),
        Error::InstalledApps(detail) => {
            crate::fl!("common-error-installed-apps", detail = detail.as_str())
        }
        Error::UnusedFlatpaks(detail) => {
            crate::fl!("common-error-unused-flatpaks", detail = detail.as_str())
        }
        Error::Systemd(detail) | Error::Failed(detail) => detail.clone(),
    }
}
