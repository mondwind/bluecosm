// SPDX-License-Identifier: GPL-3.0-only
//! Logging in without a password when the computer starts. The login screen's service, greetd, can
//! do it for one account. Only an administrator may change its file, so `bluecosm-auto-login` does.

use std::{io, process::Stdio};

use tokio::process::Command;

pub use bluecosm_helpers::auto_login::{
    FILE, HELPER, is_possible, is_username, user_in, who, with_user,
};

/// Asks for an administrator's password if needed, and lets this account in, or none.
pub async fn choose(user: Option<&str>) -> io::Result<()> {
    let mut command = Command::new("pkexec");
    command.arg(HELPER).stdin(Stdio::null());
    let ended = command.args(user).status().await?;
    if ended.success() {
        return Ok(());
    }
    /// What `pkexec` says if nobody gave the password.
    const REFUSED: [Option<i32>; 2] = [Some(126), Some(127)];
    Err(if REFUSED.contains(&ended.code()) {
        io::ErrorKind::PermissionDenied.into()
    } else {
        io::Error::other(format!("{HELPER} ended with {ended}"))
    })
}
