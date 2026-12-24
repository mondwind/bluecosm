//! Logging in without a password when the computer starts. The login screen's service, greetd, can
//! do it for one account. Only an administrator may change its file, so `bluecosm-auto-login` does.

use std::{fs, io, path::Path, process::Stdio};

use tokio::process::Command;

/// How COSMIC's login screen is set up
pub const FILE: &str = "/etc/greetd/cosmic-greeter.toml";
const HELPER: &str = "/usr/libexec/bluecosm-auto-login";
const SECTION: &str = "[initial_session]";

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

fn is_section(line: &str) -> bool {
    line.trim_start().starts_with('[')
}

fn user_in(file: &str) -> Option<String> {
    let mut lines = file.lines().skip_while(|line| line.trim() != SECTION);
    lines.next()?;
    let mut lines = lines.take_while(|line| !is_section(line));
    lines.find_map(|line| {
        let (key, value) = line.split_once('=')?;
        let value = value.trim().trim_matches(['"', '\'']);
        (key.trim() == "user").then(|| value.to_owned())
    })
}

/// The same file, so that it lets in this account or none. Everything else in it stays.
pub fn with_user(file: &str, user: Option<&str>) -> String {
    let mut inside = false;
    let kept = file.lines().filter(|line| {
        if is_section(line) {
            inside = line.trim() == SECTION;
        }
        !inside
    });
    let kept = kept.collect::<Vec<_>>().join("\n");
    let kept = kept.trim_end();
    match user {
        Some(user) => format!(
            "{kept}\n\n{SECTION}\ncommand = \"start-cosmic\"\nuser = \"{user}\"\nservice = \"cosmic-greeter\"\n"
        ),
        None => format!("{kept}\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const USUAL: &str = "[terminal]\nvt = \"1\"\n\n[default_session]\nuser = \"cosmic-greeter\"\n";

    #[test]
    fn changes_only_its_own_part() {
        assert_eq!(user_in(USUAL), None);
        let one = with_user(USUAL, Some("jo"));
        assert!(one.starts_with(USUAL));
        assert_eq!(user_in(&one).as_deref(), Some("jo"));
        let other = with_user(&one, Some("sam"));
        assert_eq!(user_in(&other).as_deref(), Some("sam"));
        assert_eq!(other.matches(SECTION).count(), 1);
        assert_eq!(with_user(&other, None), USUAL);
    }

    #[test]
    fn keeps_what_comes_after_it() {
        let file = "[initial_session]\nuser = \"jo\"\n\n[general]\nservice = \"x\"\n";
        assert_eq!(with_user(file, None), "[general]\nservice = \"x\"\n");
    }
}
