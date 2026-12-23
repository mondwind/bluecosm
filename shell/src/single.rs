//! Each of these programs runs once. A second start tells the first one to close.

use std::{env, fs, io, os::unix::net as unix, path::PathBuf};

fn socket(name: &str) -> PathBuf {
    PathBuf::from(env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into()))
        .join(format!("{name}.sock"))
}

/// Closes this program where it already runs. False if it doesn't.
pub fn close_running(name: &str) -> bool {
    // It closes as soon as someone connects to it
    unix::UnixStream::connect(socket(name)).is_ok()
}

/// Waits until a second start asks this one to close. Fails if it can't be asked.
pub async fn asked_to_close(name: &str) -> io::Result<()> {
    // Nobody else needs a file that is still there: it is from one that crashed or is closing
    match fs::remove_file(socket(name)) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
        _ => {}
    }
    tokio::net::UnixListener::bind(socket(name))?
        .accept()
        .await?;
    Ok(())
}
