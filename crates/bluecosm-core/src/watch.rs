//! The files with settings, watched. A program hears of a change right away, and until then it
//! neither looks at them nor wakes up.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use futures::{Stream, StreamExt as _, channel::mpsc as told};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::{
    sync::mpsc,
    time::{Instant, timeout_at},
};

use crate::config::{self, MINIMIZE_BUTTON};
use crate::desktop::dock;
use crate::desktop::panel;
use crate::desktop::pointing;
use crate::desktop::title_bar::STYLE;
use crate::hardware::keyboard;
use crate::hardware::wallpapers;
use crate::locale::clock;
use crate::locale::quiet;
use crate::theme::palette;

/// A theme is many files. This is how long none of them may change until it counts as whole, and
/// how long that may take at most.
const PAUSE: Duration = Duration::from_millis(60);
const LONGEST: Duration = Duration::from_millis(500);

/// What settings are about
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Panel,
    /// The themes, and dark mode
    Look,
    /// Do Not Disturb
    Quiet,
    /// How the clock looks, and the time zone
    Clock,
    /// The keyboard layouts
    Typing,
    /// Whether its key turned the touchpad off
    Touchpad,
    ScreenKeyboard,
    /// The dock, and the apps that are pinned to it
    Dock,
    /// What the displays show behind everything
    Wallpaper,
    /// The title bars of windows, and the buttons in them
    TitleBars,
    /// Whether GNOME's apps should wear Bluecosm's stylesheet
    GnomeApps,
}

/// Where the settings are, and the name of the file if the others there are about something else
type Place = (PathBuf, Option<&'static str>);

impl Part {
    /// All that the panel is about
    pub const ALL: [Self; 7] = [
        Self::Panel,
        Self::Look,
        Self::Quiet,
        Self::Clock,
        Self::Typing,
        Self::Touchpad,
        Self::ScreenKeyboard,
    ];

    fn places(self) -> Vec<Place> {
        let whole = |folders: Vec<PathBuf>| folders.into_iter().map(|folder| (folder, None));
        match self {
            Self::Panel => {
                let file = panel::file();
                let folder = file.parent().map(Path::to_owned).unwrap_or_default();
                vec![(folder, Some(panel::FILE))]
            }
            Self::Look => whole(palette::folders()).collect(),
            Self::Quiet => whole(quiet::folders()).collect(),
            Self::Clock => whole(clock::folders()).collect(),
            Self::Dock => whole(dock::folders()).collect(),
            Self::Wallpaper => whole(wallpapers::folders()).collect(),
            Self::Typing => vec![keyboard::place()],
            Self::Touchpad => vec![pointing::key_place()],
            Self::ScreenKeyboard => whole(vec![config::SCREEN_KEYBOARD_ALWAYS.folder()]).collect(),
            Self::TitleBars => whole(vec![STYLE.folder(), MINIMIZE_BUTTON.folder()]).collect(),
            Self::GnomeApps => vec![crate::theme::gnome::place()],
        }
    }
}

/// Says which of these has changed, whenever one does. It starts with all of them, for what
/// happened before it watched.
pub fn follow(parts: &&'static [Part]) -> impl Stream<Item = Part> + use<> {
    let watches_zone = parts.contains(&Part::Clock);
    let places = parts.iter().flat_map(|part| {
        let places = part.places().into_iter();
        places.map(|(folder, file)| (*part, folder, file))
    });
    let files = watch(places.collect());
    let zone = if watches_zone {
        futures::StreamExt::map(clock::zone_changes(), |()| Part::Clock).boxed()
    } else {
        futures::stream::empty().boxed()
    };
    futures::stream::select(files, zone)
}

type Places = Vec<(Part, PathBuf, Option<&'static str>)>;

fn watch(places: Places) -> impl Stream<Item = Part> {
    let (sender, receiver) = told::unbounded();
    let work = futures::stream::once(async move {
        if let Err(why) = listen(places, sender).await {
            eprintln!("Changed settings only count after the next start: {why}");
        }
    });
    // The work itself has nothing to tell
    let work = futures::StreamExt::filter_map(work, async |()| None);
    futures::stream::select(receiver, work)
}

/// The parts that a change of this file is about
fn about<'a>(places: &'a Places, path: &'a Path) -> impl Iterator<Item = Part> + 'a {
    let its = places.iter().filter(move |(_, folder, file)| match file {
        Some(file) => path.parent() == Some(folder) && path.file_name() == Some(file.as_ref()),
        // Files are written under another name first, which isn't a change yet
        None => path.parent() == Some(folder) && !config::is_unfinished(path) || path == folder,
    });
    its.map(|(part, ..)| *part)
}

async fn listen(places: Places, sender: told::UnboundedSender<Part>) -> io::Result<()> {
    let (send, mut news) = mpsc::unbounded_channel();
    let known = places.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else {
            return;
        };
        if event.kind.is_access() {
            return;
        }
        let is_gone = matches!(event.kind, EventKind::Remove(_));
        for path in &event.paths {
            // With a folder that is gone, nobody watches any more
            let again = is_gone && known.iter().any(|(_, folder, _)| path == folder);
            for part in about(&known, path) {
                // Without anybody who listens there is nothing to do
                let _ = send.send((part, again));
            }
        }
    })
    .map_err(io::Error::other)?;
    watch_all(&mut watcher, &places);
    let mut parts: Vec<Part> = Vec::new();
    for (part, ..) in &places {
        if !parts.contains(part) {
            parts.push(*part);
        }
    }
    loop {
        for part in parts.drain(..) {
            if sender.unbounded_send(part).is_err() {
                return Ok(());
            }
        }
        let Some(first) = news.recv().await else {
            return Ok(());
        };
        let end = Instant::now() + LONGEST;
        let mut next = Some(first);
        let mut again = false;
        while let Some((part, is_gone)) = next {
            again |= is_gone;
            if !parts.contains(&part) {
                parts.push(part);
            }
            let pause = end.min(Instant::now() + PAUSE);
            next = timeout_at(pause, news.recv()).await.ok().flatten();
        }
        if again {
            watch_all(&mut watcher, &places);
        }
    }
}

fn watch_all(watcher: &mut RecommendedWatcher, places: &Places) {
    for (_, folder, _) in places {
        // Only what exists can be watched
        let exists = fs::create_dir_all(folder).map_err(notify::Error::io);
        let watching = exists.and_then(|()| watcher.watch(folder, RecursiveMode::NonRecursive));
        if let Err(why) = watching {
            eprintln!("{} isn't watched: {why}", folder.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use futures::StreamExt;
    use tokio::time::timeout;

    use super::*;

    #[tokio::test]
    async fn says_what_changed_and_nothing_else() {
        let root = std::env::temp_dir().join(format!("bluecosm-watch-{}", std::process::id()));
        let (own, shared) = (root.join("own"), root.join("shared"));
        let places = vec![
            (Part::Look, own.clone(), None),
            (Part::Typing, shared.clone(), Some("xkb_config")),
        ];
        let mut parts = Box::pin(watch(places));
        let mut next = async || timeout(Duration::from_secs(1), parts.next()).await.ok();
        assert_eq!(next().await, Some(Some(Part::Look)), "all of them first");
        assert_eq!(next().await, Some(Some(Part::Typing)));

        config::write_whole(shared.join("workspaces"), "1").unwrap();
        assert_eq!(next().await, None, "that file is about something else");
        config::write_whole(shared.join("xkb_config"), "1").unwrap();
        assert_eq!(next().await, Some(Some(Part::Typing)));

        for number in 0..30 {
            config::write_whole(own.join(number.to_string()), "1").unwrap();
        }
        assert_eq!(next().await, Some(Some(Part::Look)));
        assert_eq!(next().await, None, "many files are one change");

        fs::remove_dir_all(&own).unwrap();
        assert_eq!(next().await, Some(Some(Part::Look)));
        config::write_whole(own.join("accent"), "1").unwrap();
        assert_eq!(next().await, Some(Some(Part::Look)), "also a new folder");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn clock_does_not_watch_etc_directory() {
        let etc = Path::new("/etc");
        assert!(
            Part::Clock.places().iter().all(|(folder, _)| folder != etc),
            "Part::Clock must use D-Bus timedate1 instead of watching /etc"
        );
    }
}
