//! What this computer is made of, what runs on it, and its name.

use std::{env, fs, path::Path, process::Command};

use zbus::{Connection, Proxy};

const HOSTNAME: &str = "org.freedesktop.hostname1";
const HOSTNAME_PATH: &str = "/org/freedesktop/hostname1";
const PCI_NAMES: &str = "/usr/share/hwdata/pci.ids";
const AMD_NAMES: &str = "/usr/share/libdrm/amdgpu.ids";

/// The longest name that a network knows a computer by
pub const LONGEST: usize = 63;

/// What this computer is. A line is empty if the system doesn't say.
#[derive(Debug, Clone, Default)]
pub struct Machine {
    pub model: String,
    pub memory: String,
    pub processor: String,
    pub graphics: Vec<String>,
    pub disks: String,

    pub system: String,
    pub architecture: String,
    pub kernel: String,
    pub desktop: String,
    pub windowing: String,
}

impl Machine {
    pub fn read() -> Self {
        let root = Path::new("/");
        Self {
            model: model(root),
            memory: memory(&line(root, "proc/meminfo")),
            processor: processor(&line(root, "proc/cpuinfo")),
            graphics: graphics(root),
            disks: disks(root),
            system: system(&line(root, "etc/os-release")),
            architecture: line(root, "proc/sys/kernel/arch"),
            kernel: line(root, "proc/sys/kernel/osrelease"),
            desktop: desktop(),
            windowing: capital(&env::var("XDG_SESSION_TYPE").unwrap_or_default()),
        }
    }
}

/// What a file says, or nothing
fn line(folder: &Path, file: &str) -> String {
    let words = fs::read_to_string(folder.join(file)).unwrap_or_default();
    words.trim().to_owned()
}

fn capital(words: &str) -> String {
    let mut letters = words.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

fn size(bytes: u64) -> String {
    let mut size = bytes as f64 / 1024.0 / 1024.0;
    let mut unit = "MiB";
    for larger in ["GiB", "TiB"] {
        if size >= 1024.0 {
            size /= 1024.0;
            unit = larger;
        }
    }
    if bytes == 0 {
        String::new()
    } else {
        format!("{size:.2} {unit}")
    }
}

/// Who made the computer, and what they call it
fn model(root: &Path) -> String {
    let about = root.join("sys/class/dmi/id");
    let vendor = line(&about, "sys_vendor");
    let board = line(&about, "board_name");
    if vendor.is_empty() {
        // Computers without a BIOS, such as those with an ARM processor
        let model = line(root, "proc/device-tree/model");
        return model.trim_end_matches('\0').to_owned();
    }
    // Some boards have the vendor in their name too
    let board = board.strip_prefix(&vendor).unwrap_or(&board).trim();
    format!("{vendor} {board}").trim().to_owned()
}

fn memory(meminfo: &str) -> String {
    let total = meminfo.lines().find_map(|line| {
        let total = line.strip_prefix("MemTotal:")?.trim();
        total.strip_suffix("kB")?.trim().parse::<u64>().ok()
    });
    size(total.unwrap_or_default() * 1024)
}

fn processor(cpuinfo: &str) -> String {
    let name = cpuinfo.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        (name.trim() == "model name").then_some(value)
    });
    let name = name.unwrap_or_default();
    // Some have the graphics after their own name, which has a row of its own
    let (name, _) = name.split_once(" w/ ").unwrap_or((name, ""));
    name.trim().to_owned()
}

/// The size of all disks that are built in
fn disks(root: &Path) -> String {
    let disks = fs::read_dir(root.join("sys/block")).into_iter().flatten();
    let sectors = disks.flatten().filter_map(|disk| {
        // Only real disks come from a device, and not a loop or a part that is encrypted
        let device = fs::canonicalize(disk.path().join("device")).ok()?;
        let on_usb = device.iter().any(|part| {
            let part = part.to_string_lossy();
            part.starts_with("usb")
        });
        let taken_out = line(&disk.path(), "removable") == "1";
        if on_usb || taken_out {
            return None;
        }
        line(&disk.path(), "size").parse::<u64>().ok()
    });
    // The kernel counts in these, whatever the disk itself does
    size(sectors.sum::<u64>() * 512)
}

/// The name of each graphics card. This reads names from the system's lists, because asking the
/// driver would wake up a card that sleeps.
fn graphics(root: &Path) -> Vec<String> {
    let devices = fs::read_dir(root.join("sys/bus/pci/devices"));
    let mut cards: Vec<_> = devices
        .into_iter()
        .flatten()
        .flatten()
        .map(|device| device.path())
        .filter(|device| line(device, "class").starts_with("0x03"))
        .collect();
    if cards.is_empty() {
        return Vec::new();
    }
    cards.sort();
    let lists = [PCI_NAMES, AMD_NAMES].map(|file| fs::read(file).unwrap_or_default());
    let [pci, amd] = lists.map(|list| String::from_utf8_lossy(&list).into_owned());
    let name = |card: &Path| {
        let number = |file| line(card, file).trim_start_matches("0x").to_owned();
        let (vendor, device) = (number("vendor"), number("device"));
        amd_card(&amd, &vendor, &device, &number("revision"))
            .or_else(|| pci_card(&pci, &vendor, &device))
    };
    cards.iter().filter_map(|card| name(card)).collect()
}

/// The exact name of a card by AMD, as in "747E, C8, AMD Radeon RX 7800 XT"
fn amd_card(list: &str, vendor: &str, device: &str, revision: &str) -> Option<String> {
    if vendor != "1002" {
        return None;
    }
    list.lines().find_map(|line| {
        let mut parts = line.splitn(3, ',').map(str::trim);
        let is_it = parts.next()?.eq_ignore_ascii_case(device)
            && parts.next()?.eq_ignore_ascii_case(revision);
        is_it.then(|| parts.next()).flatten().map(str::to_owned)
    })
}

/// The name of a card in the list of everything that fits on a PCI bus. Vendors start their line,
/// and their devices are below, after a tab.
fn pci_card(list: &str, vendor: &str, device: &str) -> Option<String> {
    let mut lines = list.lines().filter(|line| !line.starts_with('#'));
    let maker = lines.find_map(|line| line.strip_prefix(vendor)?.strip_prefix("  "))?;
    let maker = match vendor {
        "1002" => "AMD",
        "10de" => "NVIDIA",
        "8086" => "Intel",
        _ => maker,
    };
    let name = lines
        .take_while(|line| line.starts_with('\t'))
        .find_map(|line| {
            line.strip_prefix('\t')?
                .strip_prefix(device)?
                .strip_prefix("  ")
        });
    let Some(name) = name else {
        return Some(maker.to_owned());
    };
    // The name on the box is in brackets, after the one of the chip
    let name = match name.rsplit_once('[') {
        Some((_, name)) => name.trim_end_matches(']'),
        None => name,
    };
    Some(format!("{maker} {name}"))
}

fn system(os_release: &str) -> String {
    let mut lines = os_release.lines();
    let name = lines.find_map(|line| line.strip_prefix("PRETTY_NAME="));
    name.unwrap_or_default()
        .trim_matches(['"', '\''])
        .to_owned()
}

fn desktop() -> String {
    let all = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let name = all.split(':').next().unwrap_or_default();
    if !name.eq_ignore_ascii_case("cosmic") {
        return name.to_owned();
    }
    // COSMIC has no version of its own. Its parts come out together, and this one tells its version.
    let told = Command::new("cosmic-settings").arg("--version").output();
    let told = told.map(|told| String::from_utf8_lossy(&told.stdout).into_owned());
    let told = told.unwrap_or_default();
    let version = told.split_whitespace().nth(1).unwrap_or_default();
    format!("COSMIC {version}").trim().to_owned()
}

// The name

/// Whether a network can know a computer by this name
pub fn is_name(name: &str) -> bool {
    let fits = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
    !name.is_empty()
        && name.len() <= LONGEST
        && name.chars().all(fits)
        && !name.starts_with('-')
        && !name.ends_with('-')
}

async fn hostname() -> zbus::Result<Proxy<'static>> {
    let bus = Connection::system().await?;
    Proxy::new(&bus, HOSTNAME, HOSTNAME_PATH, HOSTNAME).await
}

pub async fn name() -> zbus::Result<String> {
    let hostname = hostname().await?;
    let chosen: String = hostname.get_property("StaticHostname").await?;
    if chosen.is_empty() {
        return hostname.get_property("Hostname").await;
    }
    Ok(chosen)
}

/// Gives the computer another name. The system may ask for a password first.
pub async fn set_name(name: String) -> zbus::Result<()> {
    let hostname = hostname().await?;
    // The second asks for a password if it needs one
    let to = (name, true);
    let set = hostname.call_method("SetStaticHostname", &to);
    set.await.map(drop)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    const PCI: &str = "# Names\n\
        1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\
        \t747e  Navi 32 [Radeon RX 7700 XT / 7800 XT]\n\
        \t\t1002 0000  Another\n\
        10de  NVIDIA Corporation\n\
        \t2484  GA104 [GeForce RTX 3070]\n\
        8086  Intel Corporation\n\
        \t5916  HD Graphics 620\n";
    const AMD: &str =
        "# List\n1.0.0\n747E,\tC8,\tAMD Radeon RX 7800 XT\n747E,\tFF,\tAMD Radeon RX 7700 XT\n";

    #[test]
    fn a_card_has_the_name_on_its_box() {
        let amd = |revision| amd_card(AMD, "1002", "747e", revision);
        assert_eq!(amd("c8").as_deref(), Some("AMD Radeon RX 7800 XT"));
        assert_eq!(amd("00"), None);
        let pci = |vendor, device| pci_card(PCI, vendor, device);
        let name = pci("1002", "747e");
        assert_eq!(name.as_deref(), Some("AMD Radeon RX 7700 XT / 7800 XT"));
        assert_eq!(
            pci("10de", "2484").as_deref(),
            Some("NVIDIA GeForce RTX 3070")
        );
        assert_eq!(
            pci("8086", "5916").as_deref(),
            Some("Intel HD Graphics 620")
        );
        // Not in the list of its vendor, although it is in another one's
        assert_eq!(pci("10de", "5916").as_deref(), Some("NVIDIA"));
        assert_eq!(pci("abcd", "5916"), None);
    }

    #[test]
    fn lines_of_the_system_are_read() {
        assert_eq!(
            memory("MemTotal:       32663040 kB\nMemFree: 1 kB"),
            "31.15 GiB"
        );
        assert_eq!(memory(""), "");
        assert_eq!(size(2_000_398_934_016), "1.82 TiB");
        let ryzen = "processor\t: 0\nmodel name\t: AMD Ryzen 7 7840U w/ Radeon 780M Graphics\n";
        assert_eq!(processor(ryzen), "AMD Ryzen 7 7840U");
        assert_eq!(
            system("NAME=\"A\"\nPRETTY_NAME=\"Fedora 45\"\n"),
            "Fedora 45"
        );
        assert_eq!(capital("wayland"), "Wayland");
    }

    #[test]
    fn only_built_in_disks_count() {
        let root = env::temp_dir().join(format!("bluecosm-disks-{}", std::process::id()));
        let block = root.join("sys/block");
        for (disk, device) in [
            ("nvme0n1", Some("pci0/nvme0")),
            ("sda", Some("pci0/usb2/2-1")),
            ("loop0", None),
        ] {
            fs::create_dir_all(block.join(disk)).unwrap();
            fs::write(block.join(disk).join("size"), "1953525168\n").unwrap();
            if let Some(device) = device {
                let device = root.join(device);
                fs::create_dir_all(&device).unwrap();
                symlink(device, block.join(disk).join("device")).unwrap();
            }
        }
        let found = disks(&root);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, "931.51 GiB");
    }

    #[test]
    fn a_name_has_letters_numbers_and_hyphens() {
        assert!(is_name("bluecosm-pc2"));
        for wrong in ["", "my pc", "-pc", "pc-", "büro", "a.b", &"a".repeat(64)] {
            assert!(!is_name(wrong), "{wrong}");
        }
    }
}
