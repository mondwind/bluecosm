// SPDX-License-Identifier: GPL-3.0-only
//! Lets an account in without a password when the computer starts: `bluecosm-auto-login jo`.
//! Without a name, nobody gets in like that. It needs the rights of an administrator, which the
//! settings get for it through `pkexec`.

#![forbid(unsafe_code)]

use std::{
    env, fs,
    io::{self, Write as _},
    process::{Command, ExitCode},
};

use bluecosm_helpers::auto_login::{FILE, is_username, with_user};

fn main() -> ExitCode {
    match choose(env::args().nth(1).as_deref()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("The login screen's file wasn't changed: {why}");
            ExitCode::FAILURE
        }
    }
}

fn choose(user: Option<&str>) -> io::Result<()> {
    if let Some(user) = user
        && !(is_username(user) && is_person(user)?)
    {
        return Err(io::Error::other(format!(
            "{user} isn't the account of a person"
        )));
    }
    let file = with_user(&fs::read_to_string(FILE)?, user).map_err(io::Error::other)?;
    // Under another name until it is whole, since nobody could log in with half of it
    let new = format!("{FILE}.new");
    let mut whole = fs::File::create(&new)?;
    whole.set_permissions(fs::metadata(FILE)?.permissions())?;
    whole.write_all(file.as_bytes())?;
    // On the disk before it has its name, in case the power goes
    whole.sync_all()?;
    fs::rename(new, FILE)
}

/// Whether there is such an account, and it isn't one of the system's own
fn is_person(user: &str) -> io::Result<bool> {
    const FIRST: u32 = 1000;
    const NOBODY: u32 = 65534;
    let found = Command::new("/usr/bin/id")
        .args(["-u", "--", user])
        .output()?;
    let id = String::from_utf8_lossy(&found.stdout).trim().parse();
    Ok(id.is_ok_and(|id: u32| id >= FIRST && id != NOBODY))
}
