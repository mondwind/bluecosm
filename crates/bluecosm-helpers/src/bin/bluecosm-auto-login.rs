// SPDX-License-Identifier: GPL-3.0-only
//! Lets an account in without a password when the computer starts: `bluecosm-auto-login jo`.
//! Without a name, nobody gets in like that. It needs the rights of an administrator, which the
//! settings get for it through `pkexec`.

#![forbid(unsafe_code)]

use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write as _},
    os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
    path::Path,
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
    write_atomic(Path::new(FILE), &file)
}

/// Atomically writes `content` with mode `0644`, syncing both the file and its parent directory.
fn write_atomic(path: &Path, content: &str) -> io::Result<()> {
    let temp = path.with_extension("toml.new");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o644)
        .open(&temp)?;
    file.set_permissions(fs::Permissions::from_mode(0o644))?;
    file.write_all(content.as_bytes())?;
    // On the disk before it has its name, in case the power goes
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, path)?;
    if let Some(parent) = path.parent()
        && let Ok(dir) = fs::File::open(parent)
    {
        dir.sync_all()?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_atomically_with_0644_mode() {
        let dir = std::env::temp_dir().join(format!("bluecosm-autologin-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cosmic-greeter.toml");
        write_atomic(&path, "first").unwrap();
        write_atomic(&path, "second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o644
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
