//! Each of these programs runs once. A second start tells the first one to close.

use std::{env, ffi::OsString, fs, io, os::unix::net as unix, path::PathBuf, time::Duration};

use futures::{Stream, StreamExt, stream};
use tokio::{io::AsyncReadExt as _, net::UnixListener};

/// Only in the folder that nobody else can write to. Elsewhere, another account could take its place.
fn socket(name: &str) -> io::Result<PathBuf> {
    socket_in(env::var_os("XDG_RUNTIME_DIR"), name)
}

fn socket_in(dir: Option<OsString>, name: &str) -> io::Result<PathBuf> {
    let folder = dir.filter(|folder| !folder.is_empty());
    let folder = folder.ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR isn't set"))?;
    Ok(PathBuf::from(folder).join(format!("{name}.sock")))
}

/// Closes this program where it already runs. False if it doesn't.
pub fn close_running(name: &str) -> bool {
    // It closes as soon as someone connects to it
    socket(name).and_then(unix::UnixStream::connect).is_ok()
}

/// Asks this program for something where it already runs. False if it doesn't.
pub fn ask(name: &str, wish: &str) -> bool {
    use io::Write as _;
    let stream = socket(name).and_then(unix::UnixStream::connect);
    stream.is_ok_and(|mut stream| stream.write_all(wish.as_bytes()).is_ok())
}

/// Waits until a second start asks this one to close. Fails if it can't be asked.
pub async fn asked_to_close(name: &str) -> io::Result<()> {
    listen(name)?.accept().await?;
    Ok(())
}

fn listen(name: &str) -> io::Result<UnixListener> {
    // Nobody else needs a file that is still there: it is from one that crashed or is closing
    let socket = socket(name)?;
    match fs::remove_file(&socket) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
        _ => {}
    }
    UnixListener::bind(socket)
}

/// What other starts of this program ask it for. A start that asks for nothing wants it to close.
pub fn wishes(name: &'static str) -> impl Stream<Item = io::Result<String>> {
    let listener = stream::once(async move { listen(name) });
    listener.flat_map(|listener| match listener {
        Ok(listener) => stream::unfold(listener, |listener| async move {
            Some((wish(&listener).await, listener))
        })
        .boxed(),
        Err(why) => stream::once(async { Err(why) }).boxed(),
    })
}

/// The longest wish, and how long one may take
const MOST: u64 = 32;
const SOON: Duration = Duration::from_secs(1);

async fn wish(listener: &UnixListener) -> io::Result<String> {
    let (stream, _) = listener.accept().await?;
    let mut wish = String::new();
    let mut stream = stream.take(MOST);
    tokio::time::timeout(SOON, stream.read_to_string(&mut wish)).await??;
    Ok(wish)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_missing_runtime_dir_without_tmp_fallback() {
        assert!(socket_in(None, "bluecosm-panel").is_err());
        assert!(socket_in(Some(OsString::new()), "bluecosm-panel").is_err());
        assert_eq!(
            socket_in(Some(OsString::from("/run/user/1000")), "bluecosm-panel").unwrap(),
            PathBuf::from("/run/user/1000/bluecosm-panel.sock")
        );
    }
}
