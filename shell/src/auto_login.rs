//! Logging in without a password when the computer starts. The login screen's service, greetd, can
//! do it for one account. Only an administrator may change its file, so `bluecosm-auto-login` does.

use std::{fs, io, path::Path, process::Stdio};

use tokio::process::Command;
use toml_edit::{DocumentMut, Table, TomlError, value};

/// How COSMIC's login screen is set up
pub const FILE: &str = "/etc/greetd/cosmic-greeter.toml";
const HELPER: &str = "/usr/libexec/bluecosm-auto-login";
const SECTION: &str = "initial_session";

/// Whether this computer can do it
pub fn is_possible() -> bool {
    Path::new(HELPER).exists() && Path::new(FILE).exists()
}

/// The username of the account that needs no password at start-up
pub fn who() -> Option<String> {
    user_in(&fs::read_to_string(FILE).ok()?)
}

/// Asks for an administrator's password if needed, and lets this account in, or none.
pub async fn choose(user: Option<&str>) -> io::Result<()> {
    let mut command = Command::new("pkexec");
    command.arg(HELPER).stdin(Stdio::null());
    let ended = command.args(user).status().await?;
    if ended.success() {
        return Ok(());
    }
    /// What `pkexec` says if nobody gave the password
    const REFUSED: [Option<i32>; 2] = [Some(126), Some(127)];
    Err(if REFUSED.contains(&ended.code()) {
        io::ErrorKind::PermissionDenied.into()
    } else {
        io::Error::other(format!("{HELPER} ended with {ended}"))
    })
}

fn user_in(file: &str) -> Option<String> {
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
    session["command"] = value("start-cosmic");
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
}
