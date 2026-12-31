// SPDX-License-Identifier: GPL-3.0-only
//! Automated CI checks for Bluecosm's localization infrastructure.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use bluecosm_ui::i18n::{pseudolocalize, requested_languages};
use fluent_syntax::{
    ast::{Entry, Expression, InlineExpression, Pattern, PatternElement},
    parser,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crate lives under crates/<name>")
        .to_path_buf()
}

fn collect_placeholders(pattern: &Pattern<String>, out: &mut BTreeSet<String>) {
    for element in &pattern.elements {
        if let PatternElement::Placeable { expression } = element {
            collect_expr_placeholders(expression, out);
        }
    }
}

fn collect_expr_placeholders(expr: &Expression<String>, out: &mut BTreeSet<String>) {
    match expr {
        Expression::Select { selector, variants } => {
            collect_inline_placeholders(selector, out);
            for variant in variants {
                collect_placeholders(&variant.value, out);
            }
        }
        Expression::Inline(inline) => collect_inline_placeholders(inline, out),
    }
}

fn collect_inline_placeholders(inline: &InlineExpression<String>, out: &mut BTreeSet<String>) {
    match inline {
        InlineExpression::VariableReference { id } => {
            out.insert(id.name.clone());
        }
        InlineExpression::FunctionReference { arguments, .. } => {
            for pos in &arguments.positional {
                collect_inline_placeholders(pos, out);
            }
            for named in &arguments.named {
                collect_inline_placeholders(&named.value, out);
            }
        }
        InlineExpression::Placeable { expression } => collect_expr_placeholders(expression, out),
        _ => {}
    }
}

fn parse_ftl_file(path: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let content = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let resource = match parser::parse(content) {
        Ok(res) => res,
        Err((_partial, errors)) => {
            panic!("Fluent syntax errors in {}:\n{errors:#?}", path.display());
        }
    };
    let mut entries = BTreeMap::new();
    for entry in resource.body {
        let message = match entry {
            Entry::Message(msg) => msg,
            _ => continue,
        };
        let key = message.id.name;
        let mut vars = BTreeSet::new();
        if let Some(value) = &message.value {
            collect_placeholders(value, &mut vars);
        }
        entries.insert(key.clone(), vars);
        for attr in &message.attributes {
            let mut attr_vars = BTreeSet::new();
            collect_placeholders(&attr.value, &mut attr_vars);
            entries.insert(format!("{key}.{}", attr.id.name), attr_vars);
        }
    }
    entries
}

fn domain_dirs() -> Vec<PathBuf> {
    let crates_dir = repo_root().join("crates");
    let mut dirs = Vec::new();
    for entry in fs::read_dir(&crates_dir).expect("read crates/") {
        let path = entry.expect("dir entry").path().join("i18n");
        if path.is_dir() {
            dirs.push(path);
        }
    }
    dirs.sort();
    assert!(!dirs.is_empty(), "expected at least one i18n directory");
    dirs
}

fn ftl_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            ftl_files_under(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "ftl") {
            out.push(path);
        }
    }
}

/// 1. Fluent syntax parse validation across all locales.
#[test]
fn fluent_files_parse_cleanly() {
    let mut count = 0;
    for domain_dir in domain_dirs() {
        let mut files = Vec::new();
        ftl_files_under(&domain_dir, &mut files);
        for file in files {
            let _ = parse_ftl_file(&file);
            count += 1;
        }
    }
    assert!(
        count >= 6,
        "expected en+de catalogs across 3 domains, got {count}"
    );
}

/// 2. Placeholder parity and 3. Orphan key detection (`de` vs `en`).
#[test]
fn german_keys_and_placeholders_match_english() {
    for domain_dir in domain_dirs() {
        let en_dir = domain_dir.join("en");
        let de_dir = domain_dir.join("de");
        let mut en_files = Vec::new();
        ftl_files_under(&en_dir, &mut en_files);
        for en_file in en_files {
            let name = en_file.file_name().expect("file name");
            let de_file = de_dir.join(name);
            assert!(
                de_file.is_file(),
                "missing German catalog {}",
                de_file.display()
            );
            let en_keys = parse_ftl_file(&en_file);
            let de_keys = parse_ftl_file(&de_file);

            // Missing keys in `de`
            for key in en_keys.keys() {
                assert!(
                    de_keys.contains_key(key),
                    "missing German key `{key}` in {} (present in {})",
                    de_file.display(),
                    en_file.display()
                );
            }

            // Orphan keys in `de`
            for key in de_keys.keys() {
                assert!(
                    en_keys.contains_key(key),
                    "orphan key `{key}` in {} is missing from {}",
                    de_file.display(),
                    en_file.display()
                );
            }

            // Placeholder parity
            for (key, de_vars) in &de_keys {
                let en_vars = &en_keys[key];
                assert_eq!(
                    de_vars,
                    en_vars,
                    "placeholder mismatch for `{key}` in {}: de={de_vars:?}, en={en_vars:?}",
                    de_file.display()
                );
            }
        }
    }
}

/// Splits text into exact case-sensitive word tokens (Unicode alphabetic runs).
fn contains_formal_german_pronoun(text: &str) -> Option<&'static str> {
    const FORBIDDEN: &[&str] = &[
        "Sie", "Ihnen", "Ihr", "Ihre", "Ihren", "Ihrem", "Ihrer", "Ihres",
    ];
    for word in text.split(|ch: char| !ch.is_alphabetic()) {
        if let Some(&hit) = FORBIDDEN.iter().find(|&&f| f == word) {
            return Some(hit);
        }
    }
    None
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if matches!(name, "target" | ".git" | "output") {
            continue;
        }
        if path.is_dir() {
            walk_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// 4. German voice guardrail across `de/*.ftl`, `.desktop`, and `.policy` files.
#[test]
fn german_strings_never_use_formal_sie() {
    let mut all = Vec::new();
    walk_files(&repo_root(), &mut all);
    for path in all {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let is_de_ftl = ext == "ftl"
            && path
                .parent()
                .and_then(|p| p.file_name())
                .is_some_and(|n| n == "de");
        if is_de_ftl {
            let content = fs::read_to_string(&path).expect("read ftl");
            for (idx, line) in content.lines().enumerate() {
                if line.trim_start().starts_with('#') {
                    continue;
                }
                if let Some(hit) = contains_formal_german_pronoun(line) {
                    panic!(
                        "formal German pronoun `{hit}` in {}:{}: {line}",
                        path.display(),
                        idx + 1
                    );
                }
            }
        } else if ext == "desktop" {
            let content = fs::read_to_string(&path).expect("read desktop");
            for (idx, line) in content.lines().enumerate() {
                if line.contains("[de]=")
                    && let Some((_, value)) = line.split_once('=')
                    && let Some(hit) = contains_formal_german_pronoun(value)
                {
                    panic!(
                        "formal German pronoun `{hit}` in {}:{}: {line}",
                        path.display(),
                        idx + 1
                    );
                }
            }
        } else if ext == "policy" {
            let content = fs::read_to_string(&path).expect("read policy");
            for (idx, line) in content.lines().enumerate() {
                if line.contains("xml:lang=\"de\"")
                    && let Some(hit) = contains_formal_german_pronoun(line)
                {
                    panic!(
                        "formal German pronoun `{hit}` in {}:{}: {line}",
                        path.display(),
                        idx + 1
                    );
                }
            }
        }
    }
}

/// 5. Locale fallback & pseudo-locale unit tests.
#[test]
fn locale_fallback_and_pseudo_locale() {
    let lookup = |pairs: &[(&str, &str)]| {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |key: &str| map.get(key).cloned()
    };
    let tags = |pairs: &[(&str, &str)]| -> Vec<String> {
        requested_languages(lookup(pairs))
            .into_iter()
            .map(|id| id.to_string())
            .collect()
    };

    assert_eq!(tags(&[("BLUECOSM_LANG", "de")]), vec!["de", "en"]);
    assert_eq!(tags(&[("BLUECOSM_LANG", "qps-ploc")]), vec!["en"]);
    assert_eq!(
        tags(&[("LANGUAGE", "de_AT:de:en_US:en")]),
        vec!["de-AT", "de", "en-US", "en"]
    );
    assert_eq!(tags(&[("LC_ALL", "C"), ("LANGUAGE", "de:fr")]), vec!["en"]);
    assert_eq!(
        tags(&[("LC_ALL", "POSIX"), ("LANGUAGE", "de:fr")]),
        vec!["en"]
    );
    assert_eq!(tags(&[("LANG", "not_a_valid_locale!!!")]), vec!["en"]);
    assert_eq!(
        tags(&[("BLUECOSM_LANG", "fr"), ("LC_ALL", "de_DE.UTF-8")]),
        vec!["fr", "en"]
    );

    let pseudo = pseudolocalize("Settings");
    assert!(pseudo.starts_with('[') && pseudo.ends_with(']'));
    assert!(pseudo.contains('~'));
    assert_eq!(pseudo, "[Şḗŧŧīƞɠş ~~~]");
}

/// 6. Regression guard against reintroducing raw English `strftime("%B` / `strftime("%A` in UI/core code.
#[test]
fn no_raw_english_month_or_weekday_strftime() {
    let banned = [
        "strftime(\"%B",
        "strftime(\"%A",
        ".format(\"%B",
        ".format(\"%A",
    ];
    let mut files = Vec::new();
    walk_files(&repo_root().join("crates"), &mut files);
    for path in files {
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        // Skip test files (including this one)
        if path.components().any(|c| c.as_os_str() == "tests") {
            continue;
        }
        let content = fs::read_to_string(&path).expect("read rs");
        for (idx, line) in content.lines().enumerate() {
            for pat in banned {
                assert!(
                    !line.contains(pat),
                    "raw English date format `{pat}` found in {}:{}: {line}\nUse bluecosm_core::locale::region::Formats (ICU4X) instead.",
                    path.display(),
                    idx + 1
                );
            }
        }
    }
}

/// 7. Fail if any Fluent message key in `en/*.ftl` is not referenced in Rust source.
#[test]
fn no_unused_fluent_keys() {
    let mut rs_files = Vec::new();
    walk_files(&repo_root().join("crates"), &mut rs_files);
    let mut sources = String::new();
    for path in rs_files {
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        if path.components().any(|c| c.as_os_str() == "tests") {
            continue;
        }
        sources.push_str(&fs::read_to_string(&path).expect("read rs"));
        sources.push('\n');
    }

    let mut unused = Vec::new();
    for domain_dir in domain_dirs() {
        let mut en_files = Vec::new();
        ftl_files_under(&domain_dir.join("en"), &mut en_files);
        for en_file in en_files {
            let content = fs::read_to_string(&en_file).expect("read ftl");
            let resource = parser::parse(content).expect("valid ftl");
            for entry in resource.body {
                if let Entry::Message(msg) = entry {
                    let needle = format!("\"{}\"", msg.id.name);
                    if !sources.contains(&needle) {
                        unused.push(format!("{} ({})", msg.id.name, en_file.display()));
                    }
                }
            }
        }
    }
    assert!(
        unused.is_empty(),
        "unused Fluent keys found:\n{}",
        unused.join("\n")
    );
}
