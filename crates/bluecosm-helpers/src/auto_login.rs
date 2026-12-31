// SPDX-License-Identifier: GPL-3.0-only
//! Shared logic for configuring passwordless login in `/etc/greetd/cosmic-greeter.toml`.

use std::{fs, path::Path};

use toml_edit::{DocumentMut, Table, TomlError, value};

/// How COSMIC's login screen is set up.
pub const FILE: &str = "/etc/greetd/cosmic-greeter.toml";
/// Installed path of the privileged auto-login helper binary.
pub const HELPER: &str = "/usr/libexec/bluecosm-auto-login";
const SECTION: &str = "initial_session";
/// How long a username can be.
const LONGEST_USERNAME: usize = 31;

/// Whether a username matches Bluecosm's allowed account name syntax: starts with a lowercase
/// ASCII letter or `_`, followed by lowercase ASCII letters, digits, `-`, `_`, or `.`, up to 31
/// bytes.
pub fn is_username(name: &str) -> bool {
    let mut signs = name.chars();
    name.len() <= LONGEST_USERNAME
        && signs
            .next()
            .is_some_and(|sign| sign.is_ascii_lowercase() || sign == '_')
        && signs.all(|sign| {
            sign.is_ascii_lowercase() || sign.is_ascii_digit() || matches!(sign, '-' | '_' | '.')
        })
}

/// Whether this computer can configure automatic login.
pub fn is_possible() -> bool {
    Path::new(HELPER).exists() && Path::new(FILE).exists()
}

/// The username of the account that needs no password at start-up.
pub fn who() -> Option<String> {
    user_in(&fs::read_to_string(FILE).ok()?)
}

pub fn user_in(file: &str) -> Option<String> {
    let file: DocumentMut = file.parse().ok()?;
    let user = file.get(SECTION)?.as_table_like()?.get("user")?;
    user.as_str().map(str::to_owned)
}

/// The same file, so that it lets in this account or none. Everything else in it stays, but not a
/// comment right above that part. Fails if the file is broken already.
pub fn with_user(file: &str, user: Option<&str>) -> Result<String, TomlError> {
    let mut file: DocumentMut = file.parse()?;
    file.remove(SECTION);
    let kept = file.to_string();
    let kept = kept.trim();
    let Some(user) = user else {
        return Ok(format!("{kept}\n"));
    };
    let mut session = Table::new();
    session["command"] = value("/usr/libexec/bluecosm/bluecosm-session");
    session["user"] = value(user);
    session["service"] = value("cosmic-greeter");
    Ok(format!("{kept}\n\n[{SECTION}]\n{session}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const USUAL: &str = "[terminal]\nvt = \"1\"\n\n[default_session]\nuser = \"cosmic-greeter\"\n";

    #[test]
    fn changes_only_its_own_part() {
        assert_eq!(user_in(USUAL), None);
        let one = with_user(USUAL, Some("jo")).unwrap();
        assert!(one.starts_with(USUAL));
        assert!(one.contains("/usr/libexec/bluecosm/bluecosm-session"));
        assert_eq!(user_in(&one).as_deref(), Some("jo"));
        let other = with_user(&one, Some("sam")).unwrap();
        assert_eq!(user_in(&other).as_deref(), Some("sam"));
        assert_eq!(other.matches(SECTION).count(), 1);
        assert_eq!(with_user(&other, None).unwrap(), USUAL);
    }

    #[test]
    fn keeps_what_comes_after_it() {
        let file = "[initial_session]\nuser = \"jo\"\n\n[general]\nservice = \"x\"\n";
        let none = with_user(file, None).unwrap();
        assert_eq!(none, "[general]\nservice = \"x\"\n");
    }

    #[test]
    fn finds_it_however_it_is_written() {
        for section in [
            "[initial_session] # mine\nuser = \"jo\"\n",
            "[ initial_session ]\nuser = 'jo' # me\n",
            "[\"initial_session\"]\nuser = \"jo\"\n",
        ] {
            let file = format!("{USUAL}\n{section}");
            assert_eq!(user_in(&file).as_deref(), Some("jo"));
            let other = with_user(&file, Some("sam")).unwrap();
            assert_eq!(other, with_user(USUAL, Some("sam")).unwrap());
            assert_eq!(with_user(&file, None).unwrap(), USUAL);
        }
        let inline = format!("initial_session = {{ user = \"jo\" }}\n{USUAL}");
        assert_eq!(user_in(&inline).as_deref(), Some("jo"));
        assert_eq!(with_user(&inline, None).unwrap(), USUAL);
        // Half a file isn't made worse
        assert!(with_user("[terminal\n", Some("jo")).is_err());
    }

    #[test]
    fn validates_usernames_with_underscores_and_dots() {
        for valid in ["john.doe", "alice_b", "_admin", "sam-2", "j.smith_2-a"] {
            assert!(is_username(valid), "{valid:?} should be valid");
        }
        for invalid in [
            "", ".", "..", ".sam", "-sam", "2sam", "Sam", "sam lind", "sam\n",
        ] {
            assert!(!is_username(invalid), "{invalid:?} should be invalid");
        }
        assert!(!is_username(&"a".repeat(32)));
    }
}
