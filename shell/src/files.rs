//! The system's own window for choosing a file.

use std::{collections::HashMap, path::PathBuf};

use futures::StreamExt as _;
use zbus::{Connection, OwnedVariant, Proxy, Variant};

/// Which files to show: what to call them, and patterns such as `*.zip`
pub type Kind = (&'static str, &'static [&'static str]);

/// Asks for a file to open. None if the window was closed.
pub async fn open(title: &str, (name, patterns): Kind) -> zbus::Result<Option<PathBuf>> {
    let patterns: Vec<(u32, &str)> = patterns.iter().map(|pattern| (0, *pattern)).collect();
    let options = HashMap::from([("filters", vec![(name, patterns)].into())]);
    ask("OpenFile", title, options).await
}

/// Asks where to save a file. None if the window was closed.
pub async fn save(title: &str, name: &str) -> zbus::Result<Option<PathBuf>> {
    let options = HashMap::from([("current_name", name.into())]);
    ask("SaveFile", title, options).await
}

async fn ask(
    what: &str,
    title: &str,
    mut options: HashMap<&str, Variant<'_>>,
) -> zbus::Result<Option<PathBuf>> {
    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    const TOKEN: &str = "bluecosm";
    let bus = Connection::session().await?;
    // The answer comes on an object whose name is known before, so that it can't be missed
    let sender = bus.unique_name().map(ToString::to_string);
    let sender = sender.unwrap_or_default();
    let sender = sender.trim_start_matches(':').replace('.', "_");
    let request = format!("/org/freedesktop/portal/desktop/request/{sender}/{TOKEN}");
    let request = Proxy::new(&bus, PORTAL, request, "org.freedesktop.portal.Request").await?;
    let mut responses = request.receive_signal("Response").await?;

    let path = "/org/freedesktop/portal/desktop";
    let chooser = "org.freedesktop.portal.FileChooser";
    let chooser = Proxy::new(&bus, PORTAL, path, chooser).await?;
    options.insert("handle_token", TOKEN.into());
    chooser.call_method(what, &("", title, options)).await?;
    let Some(response) = responses.next().await else {
        return Ok(None);
    };
    let body = response.body();
    let (_, mut results): (u32, HashMap<String, OwnedVariant>) = body.deserialize()?;
    let files: Vec<String> = match results.remove("uris") {
        Some(files) => files.try_into()?,
        None => return Ok(None),
    };
    Ok(files.first().and_then(|file| path_of(file)))
}

/// The path in a `file://` address
fn path_of(address: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut bytes = address.strip_prefix("file://")?.bytes();
    let mut path = Vec::new();
    while let Some(byte) = bytes.next() {
        path.push(if byte == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
        } else {
            byte
        });
    }
    Some(std::ffi::OsString::from_vec(path).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_file_addresses() {
        let path = path_of("file:///home/jo/My%20VPN%C3%A9.conf").unwrap();
        assert_eq!(path, PathBuf::from("/home/jo/My VPNé.conf"));
        assert_eq!(path_of("https://example.com/a.conf"), None);
    }
}
