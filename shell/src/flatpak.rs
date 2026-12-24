//! Apps that came as a Flatpak: their size, what they may use, and removing them.

use std::{collections::HashMap, io};

use tokio::process::Command;

/// An app that is installed
#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    pub size: String,
    /// Whether only this user has it
    is_own: bool,
}

/// Something that an app may use or not
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Right {
    Files,
    Camera,
    Sound,
    Network,
}

impl Right {
    pub const ALL: [Self; 4] = [Self::Files, Self::Camera, Self::Sound, Self::Network];

    pub fn name(self) -> &'static str {
        match self {
            Self::Files => "Your files",
            Self::Camera => "Camera",
            // Flatpak has only one switch for both
            Self::Sound => "Sound and microphone",
            Self::Network => "Network",
        }
    }
}

/// What an app may use
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rights {
    pub files: bool,
    pub camera: bool,
    pub sound: bool,
    pub network: bool,
}

impl Rights {
    pub fn has(self, right: Right) -> bool {
        match right {
            Right::Files => self.files,
            Right::Camera => self.camera,
            Right::Sound => self.sound,
            Right::Network => self.network,
        }
    }

    pub fn set(&mut self, right: Right, on: bool) {
        match right {
            Right::Files => self.files = on,
            Right::Camera => self.camera = on,
            Right::Sound => self.sound = on,
            Right::Network => self.network = on,
        }
    }

    /// What an app's description allows
    fn read(words: &str) -> Self {
        let has = |key: &str, values: &[&str]| {
            let mut lines = words.lines().filter_map(|line| line.split_once('='));
            let found = lines.find(|(name, _)| *name == key);
            found.is_some_and(|(_, all)| {
                // Such as "home:ro", which may only read
                let all = all
                    .split(';')
                    .map(|one| one.split(':').next().unwrap_or(one));
                all.into_iter().any(|one| values.contains(&one))
            })
        };
        Self {
            files: has("filesystems", &["home", "host"]),
            camera: has("devices", &["all"]),
            sound: has("sockets", &["pulseaudio"]),
            network: has("shared", &["network"]),
        }
    }
}

async fn run(arguments: &[&str]) -> io::Result<String> {
    let output = Command::new("flatpak")
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .stdin(std::process::Stdio::null())
        .output()
        .await?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let why = String::from_utf8_lossy(&output.stderr);
        Err(io::Error::other(why.trim().to_owned()))
    }
}

/// The Flatpaks that are apps, by their names
pub async fn packages() -> HashMap<String, Package> {
    let columns = "--columns=application,size,installation";
    match run(&["list", "--app", columns]).await {
        Ok(list) => read_packages(&list),
        Err(why) => {
            eprintln!("The Flatpaks can't be listed: {why}");
            HashMap::new()
        }
    }
}

fn read_packages(list: &str) -> HashMap<String, Package> {
    let packages = list.lines().filter_map(|line| {
        let mut parts = line.split('\t');
        let (name, size, place) = (parts.next()?, parts.next()?, parts.next()?);
        let package = Package {
            size: size.replace('\u{a0}', " "),
            is_own: place == "user",
        };
        Some((name.to_owned(), package))
    });
    packages.collect()
}

/// What an app may use right now
pub async fn rights(app: String) -> Option<Rights> {
    let show = ["info", "--show-permissions", &app];
    let (rights, asked) = tokio::join!(run(&show), run(&["permissions", "devices", "camera"]),);
    let rights = rights
        .inspect_err(|why| eprintln!("What {app} may use can't be read: {why}"))
        .ok()?;
    let mut rights = Rights::read(&rights);
    // Apps can also ask for the camera, and the answer is kept elsewhere
    rights.camera |= asked.is_ok_and(|asked| may_use_camera(&asked, &app));
    Some(rights)
}

fn may_use_camera(answers: &str, app: &str) -> bool {
    answers.lines().any(|line| {
        let mut words = line.split_whitespace();
        words.any(|word| word == app) && words.next() == Some("yes")
    })
}

/// Lets an app use something or not. It counts from the next time that the app starts.
pub async fn allow(app: &str, right: Right, on: bool) -> io::Result<()> {
    let changes: &[&str] = match (right, on) {
        (Right::Files, true) => &["--filesystem=home"],
        (Right::Files, false) => &["--nofilesystem=home", "--nofilesystem=host"],
        (Right::Sound, true) => &["--socket=pulseaudio"],
        (Right::Sound, false) => &["--nosocket=pulseaudio"],
        (Right::Network, true) => &["--share=network"],
        (Right::Network, false) => &["--unshare=network"],
        (Right::Camera, on) => {
            let answer = if on { "yes" } else { "no" };
            run(&["permission-set", "devices", "camera", app, answer]).await?;
            // Some apps use all devices without asking, and then the camera is one of them
            let own = run(&["info", "--show-metadata", app]).await?;
            match (Rights::read(&own).camera, on) {
                (false, _) => return Ok(()),
                (true, true) => &["--device=all"],
                // They still need the graphics card
                (true, false) => &["--nodevice=all", "--device=dri"],
            }
        }
    };
    let mut arguments = vec!["override", "--user"];
    arguments.extend(changes);
    arguments.push(app);
    run(&arguments).await.map(|_| ())
}

/// Uninstalls an app. Its files stay.
pub async fn remove(app: &str, package: &Package) -> io::Result<()> {
    let place = if package.is_own { "--user" } else { "--system" };
    run(&["uninstall", "--noninteractive", "--app", place, app])
        .await
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_an_app_may_use() {
        let words = "[Context]\nshared=network;ipc;\nsockets=x11;wayland;pulseaudio;\ndevices=dri;\n\
                     filesystems=xdg-download;home:ro;!host;\n";
        let rights = Rights::read(words);
        assert!(rights.files && rights.sound && rights.network && !rights.camera);
        let few = Rights::read("[Context]\ndevices=all;\nfilesystems=!home;xdg-music;\n");
        assert!(few.camera && !few.files && !few.sound && !few.network);
    }

    #[test]
    fn reads_the_list() {
        let list = "org.gimp.GIMP\t312.4\u{a0}MB\tsystem\nio.x.Y\t18 MB\tuser\nodd\n";
        let packages = read_packages(list);
        assert_eq!(packages.len(), 2);
        assert_eq!(packages["org.gimp.GIMP"].size, "312.4 MB");
        assert!(packages["io.x.Y"].is_own && !packages["org.gimp.GIMP"].is_own);
    }

    #[test]
    fn reads_answers_about_the_camera() {
        let answers = "Table\tObject\tApp\tPermissions\tData\ndevices\tcamera\torg.a.B\tyes\t0x00\n\
                       devices\tcamera\torg.a.C\tno\t0x00\n";
        assert!(may_use_camera(answers, "org.a.B") && !may_use_camera(answers, "org.a.C"));
        assert!(!may_use_camera(answers, "org.a.D"));
    }
}
