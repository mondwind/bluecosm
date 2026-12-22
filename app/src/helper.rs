// SPDX-License-Identifier: GPL-3.0-only
//! Runs a fixed list of system actions as root, for the Bluecosm app.
//!
//! The app starts it through pkexec. The polkit policy in data/ decides which of
//! these actions need a password. Anything that isn't on the list is refused.

use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

const BOOTC: &str = "/usr/bin/bootc";
const SYSTEMCTL: &str = "/usr/bin/systemctl";

fn action(name: &str) -> Option<(&'static str, &'static [&'static str])> {
    Some(match name {
        "status" => (BOOTC, &["status", "--format=json", "--format-version=1"]),
        "check" => (BOOTC, &["upgrade", "--check"]),
        "rollback" => (BOOTC, &["rollback"]),
        "updates-on" => (SYSTEMCTL, &["enable", "--now", "uupd.timer"]),
        "updates-off" => (SYSTEMCTL, &["disable", "--now", "uupd.timer"]),
        _ => return None,
    })
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [name] = args.as_slice() else {
        eprintln!("bluecosm-helper takes one action");
        return ExitCode::from(2);
    };
    let Some((program, arguments)) = action(name) else {
        eprintln!("bluecosm-helper doesn't know the action {name:?}");
        return ExitCode::from(2);
    };
    // Only returns when the program could not be started
    let error = Command::new(program).args(arguments).exec();
    eprintln!("{program}: {error}");
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::action;

    #[test]
    fn refuses_anything_else() {
        for name in ["", "upgrade", "status ", "../bootc", "--help", "switch"] {
            assert!(action(name).is_none(), "{name:?} was accepted");
        }
        assert!(action("rollback").is_some());
    }
}
