//! The accounts of people on this computer, through `AccountsService`.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_ulong, c_void},
    fs, io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    ptr::null,
    time::SystemTime,
};

use iced::{Color, Size, color, widget::image::Handle};
use image::RgbImage;
use resvg::{tiny_skia, usvg};
use zbus::{Connection, OwnedObjectPath, Proxy, fdo};
use zeroize::Zeroizing;

use crate::pictures;

const ACCOUNTS: &str = "org.freedesktop.Accounts";
const ACCOUNTS_PATH: &str = "/org/freedesktop/Accounts";
const USER: &str = "org.freedesktop.Accounts.User";

/// The colours to choose from behind a letter
pub const COLORS: [Color; 6] = [
    color!(0x5b92f0),
    color!(0x48a873),
    color!(0xe09040),
    color!(0xe0645c),
    color!(0x9a6ad6),
    color!(0x6c6961),
];
/// How big a picture is on each side, at most
const SIDE: u32 = 384;
/// How big it is on the page, on a sharp screen. A bigger one would look rough there.
const SHOWN: u32 = 88;
/// How long a username can be
const LONGEST: usize = 31;

#[derive(Debug, Clone)]
pub struct Account {
    pub id: u64,
    pub user: String,
    /// The full name, which can be empty
    pub full: String,
    pub is_admin: bool,
    /// Whether it is the one in use
    pub is_mine: bool,
    pub picture: Option<Picture>,
    path: OwnedObjectPath,
}

#[derive(Debug, Clone)]
pub struct Picture {
    pub handle: Handle,
    /// Which of the colours it has, if it only shows a letter
    pub color: Option<usize>,
    file: PathBuf,
    changed: SystemTime,
}

/// A new account
#[derive(Clone, Default)]
pub struct New {
    pub full: String,
    pub user: String,
    pub password: String,
    pub is_admin: bool,
    /// Which of the colours is behind its letter
    pub color: usize,
}

/// Never shows a password in a log.
impl std::fmt::Debug for New {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "New({})", self.user)
    }
}

impl Account {
    /// What to call this person
    pub fn name(&self) -> &str {
        if self.full.is_empty() {
            &self.user
        } else {
            &self.full
        }
    }

    /// The colour behind its letter: the one that was chosen, or else one that stays the same
    pub fn color(&self) -> usize {
        let chosen = self.picture.as_ref().and_then(|picture| picture.color);
        chosen.unwrap_or(self.id as usize % COLORS.len())
    }
}

/// The letter that stands for a name
pub fn letter(name: &str) -> String {
    let first = name.trim().chars().next().unwrap_or('?');
    first.to_uppercase().collect()
}

async fn accounts(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, ACCOUNTS, ACCOUNTS_PATH, ACCOUNTS).await
}

async fn user(bus: &Connection, path: &OwnedObjectPath) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, ACCOUNTS, path.clone(), USER).await
}

/// All accounts in the order in which they were made. Pictures that are `known` aren't read again.
pub async fn read(known: Vec<Account>) -> zbus::Result<Vec<Account>> {
    let bus = Connection::system().await?;
    let paths: Vec<OwnedObjectPath> = accounts(&bus).await?.call("ListCachedUsers", &()).await?;
    let me = fs::metadata("/proc/self").map(|process| u64::from(process.uid()));
    let mut all = Vec::new();
    for path in paths {
        // One can be removed while it is read
        if let Ok(mut account) = read_one(&bus, path, &known).await {
            account.is_mine = me.as_ref().is_ok_and(|me| *me == account.id);
            all.push(account);
        }
    }
    all.sort_by_key(|account| account.id);
    Ok(all)
}

async fn read_one(
    bus: &Connection,
    path: OwnedObjectPath,
    known: &[Account],
) -> zbus::Result<Account> {
    let user = user(bus, &path).await?;
    let icon: String = user.get_property("IconFile").await?;
    let id = user.get_property("Uid").await?;
    let known = known.iter().find(|account| account.id == id);
    let known = known.and_then(|account| account.picture.clone());
    let picture = tokio::task::spawn_blocking(move || open(Path::new(&icon), known));
    Ok(Account {
        id,
        user: user.get_property("UserName").await?,
        full: user.get_property("RealName").await?,
        is_admin: user.get_property::<i32>("AccountType").await? == 1,
        is_mine: false,
        picture: picture.await.ok().flatten(),
        path,
    })
}

/// None if there is no picture, or if it can't be read
fn open(file: &Path, known: Option<Picture>) -> Option<Picture> {
    let changed = fs::metadata(file).ok()?.modified().ok()?;
    if let Some(known) = known
        && known.file == file
        && known.changed == changed
    {
        return Some(known);
    }
    let picture = pictures::square(file, SIDE).ok()?;
    let color = color_of(&picture);
    let small = pictures::shrink(picture, Size::new(SHOWN, SHOWN));
    Some(Picture {
        color,
        file: file.to_owned(),
        changed,
        handle: pictures::handle(image::DynamicImage::from(small).into_rgba8()),
    })
}

/// Which colour is behind the letter of a picture that was made here
fn color_of(picture: &RgbImage) -> Option<usize> {
    if picture.dimensions() != (SIDE, SIDE) {
        return None;
    }
    let last = SIDE - 1;
    let corners = [(0, 0), (last, 0), (0, last), (last, last)];
    COLORS.iter().position(|color| {
        let [red, green, blue, _] = color.into_rgba8();
        let is_it = |(x, y)| picture.get_pixel(x, y).0 == [red, green, blue];
        corners.into_iter().all(is_it)
    })
}

/// Draws the first letter of a name on a colour, for the login screen and everywhere else.
fn draw(name: &str, color: usize) -> Option<RgbImage> {
    let [red, green, blue, _] = COLORS.get(color)?.into_rgba8();
    let letter = letter(name);
    let letter = letter.replace('&', "&amp;").replace('<', "&lt;");
    let half = SIDE / 2;
    // The line around the letter makes it bolder, because the font comes as one that can change its
    // weight, which this can't do. Capital letters are 0.73 as high as its size.
    let size = SIDE as f32 * 0.46;
    let line = half as f32 + size * 0.365;
    let drawing = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{SIDE}" height="{SIDE}"><rect width="{SIDE}" height="{SIDE}" fill="#{red:02x}{green:02x}{blue:02x}"/><text x="{half}" y="{line}" font-family="Adwaita Sans, Inter, sans-serif" font-size="{size}" font-weight="600" text-anchor="middle" fill="#ffffff" stroke="#ffffff" stroke-width="6" stroke-linejoin="round">{letter}</text></svg>"##
    );
    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    let drawing = usvg::Tree::from_str(&drawing, &options).ok()?;
    let mut picture = tiny_skia::Pixmap::new(SIDE, SIDE)?;
    resvg::render(
        &drawing,
        tiny_skia::Transform::default(),
        &mut picture.as_mut(),
    );
    let picture = image::RgbaImage::from_raw(SIDE, SIDE, picture.take())?;
    Some(image::DynamicImage::from(picture).into_rgb8())
}

/// What can be a username. COSMIC allows the same.
pub use bluecosm_helpers::auto_login::is_username;

/// A username that goes with a full name. It is empty if none does.
pub fn username_for(full: &str) -> String {
    let first = full.split_whitespace().next().unwrap_or_default();
    let first = first.to_lowercase();
    let plain = first.chars().filter_map(|sign| match sign {
        'a'..='z' | '0'..='9' | '-' => Some(sign.to_string()),
        'à'..='ã' | 'å' | 'ā' | 'ă' | 'ą' => Some("a".into()),
        'ä' | 'æ' => Some("ae".into()),
        'ç' | 'ć' | 'č' => Some("c".into()),
        'ď' | 'đ' | 'ð' => Some("d".into()),
        'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => Some("e".into()),
        'ğ' => Some("g".into()),
        'ì'..='ï' | 'ī' | 'ı' => Some("i".into()),
        'ł' => Some("l".into()),
        'ñ' | 'ń' | 'ň' => Some("n".into()),
        'ò'..='õ' | 'ō' | 'ő' => Some("o".into()),
        'ö' | 'ø' | 'œ' => Some("oe".into()),
        'ř' => Some("r".into()),
        'ś' | 'ş' | 'š' | 'ș' => Some("s".into()),
        'ß' => Some("ss".into()),
        'ť' | 'ț' => Some("t".into()),
        'ù'..='û' | 'ū' | 'ů' | 'ű' => Some("u".into()),
        'ü' => Some("ue".into()),
        'ý' | 'ÿ' => Some("y".into()),
        'ź' | 'ż' | 'ž' => Some("z".into()),
        _ => None,
    });
    let plain: String = plain.collect();
    let plain = plain.trim_start_matches(|sign: char| !sign.is_ascii_lowercase());
    plain.chars().take(LONGEST).collect()
}

/// How hard a password is to guess, from 1 to 4. 0 is for none.
pub fn strength(password: &str) -> u8 {
    let has = |is: fn(&char) -> bool| password.chars().any(|sign| is(&sign));
    let length = password.chars().count();
    let good = [
        length >= 8,
        length >= 12,
        has(|sign| sign.is_lowercase()) && has(|sign| sign.is_uppercase()),
        has(char::is_ascii_digit) && has(|sign| !sign.is_alphanumeric()),
    ];
    let good = good.into_iter().filter(|good| *good).count() as u8;
    if length == 0 { 0 } else { good.max(1) }
}

/// Makes a password unreadable the way this system does it, since passwords mustn't travel as they
/// are.
fn hash(password: &str) -> io::Result<String> {
    #[link(name = "crypt")]
    unsafe extern "C" {
        fn crypt_gensalt_rn(
            prefix: *const c_char,
            count: c_ulong,
            random: *const c_char,
            length: c_int,
            output: *mut c_char,
            size: c_int,
        ) -> *mut c_char;
        fn crypt_rn(
            password: *const c_char,
            setting: *const c_char,
            data: *mut c_void,
            size: c_int,
        ) -> *mut c_char;
    }
    /// `CRYPT_GENSALT_OUTPUT_SIZE` and the size of `struct crypt_data`
    const SETTING: usize = 192;
    const DATA: usize = 32768;

    let password = Zeroizing::new(CString::new(password)?);
    let mut setting = [0; SETTING];
    // It works with the password in here
    let mut data = Zeroizing::new(vec![0_u8; DATA]);
    // SAFETY: Without a method and random signs, it uses the best method and gets its own random
    // signs. Both write no further than the size they get, and their answers are null or end with a
    // zero.
    let hashed = unsafe {
        let (place, size) = (setting.as_mut_ptr(), SETTING as c_int);
        let setting = crypt_gensalt_rn(null(), 0, null(), 0, place, size);
        if setting.is_null() {
            return Err(io::Error::last_os_error());
        }
        let place = data.as_mut_ptr().cast();
        let hashed = crypt_rn(password.as_ptr(), setting, place, DATA as c_int);
        // Zeroize the plaintext password immediately after hashing.
        drop(password);
        if hashed.is_null() {
            return Err(io::Error::last_os_error());
        }
        CStr::from_ptr(hashed).to_string_lossy().into_owned()
    };
    // It can also say that it failed like this
    if hashed.starts_with('$') {
        Ok(hashed)
    } else {
        Err(io::Error::other(crate::fl!("common-error-hash-password")))
    }
}

fn failed(why: impl std::fmt::Display) -> zbus::Error {
    zbus::Error::Failure(why.to_string())
}

/// Whether nobody gave the password that a change needs
pub fn was_refused(why: &zbus::Error) -> bool {
    match why {
        zbus::Error::MethodError(name, ..) => name.ends_with(".PermissionDenied"),
        zbus::Error::FDO(why) => matches!(
            **why,
            fdo::Error::AccessDenied(_) | fdo::Error::InteractiveAuthorizationRequired(_)
        ),
        zbus::Error::InputOutput(why) => why.kind() == io::ErrorKind::PermissionDenied,
        _ => false,
    }
}

async fn change<A>(account: &OwnedObjectPath, method: &str, to: &A) -> zbus::Result<()>
where
    A: serde::Serialize + zbus::zvariant::DynamicType,
{
    let bus = Connection::system().await?;
    let user = user(&bus, account).await?;
    user.call_method(method, to).await.map(drop)
}

pub async fn set_username(account: Account, name: String) -> zbus::Result<()> {
    change(&account.path, "SetUserName", &(name,)).await
}

/// Changes the full name, and the letter in the picture with it.
pub async fn set_full_name(mut account: Account, name: String) -> zbus::Result<()> {
    change(&account.path, "SetRealName", &(&name,)).await?;
    let before = letter(account.name());
    let color = account.picture.as_ref().and_then(|picture| picture.color);
    account.full = name;
    match color {
        Some(color) if letter(account.name()) != before => set_color(account, color).await,
        _ => Ok(()),
    }
}

pub async fn set_admin(account: Account, is_admin: bool) -> zbus::Result<()> {
    change(&account.path, "SetAccountType", &(i32::from(is_admin),)).await
}

pub async fn set_password(account: Account, password: String) -> zbus::Result<()> {
    give_password(&account.path, password).await
}

async fn give_password(account: &OwnedObjectPath, password: String) -> zbus::Result<()> {
    let password = Zeroizing::new(password);
    let hashed = tokio::task::spawn_blocking(move || hash(&password));
    let hashed = hashed.await.map_err(failed)?.map_err(failed)?;
    change(account, "SetPassword", &(hashed, "")).await
}

/// Makes the picture a letter on this colour.
pub async fn set_color(account: Account, color: usize) -> zbus::Result<()> {
    let name = account.name().to_owned();
    give_picture(&account.path, move || {
        draw(&name, color).ok_or_else(|| failed(crate::fl!("common-error-draw-avatar")))
    })
    .await
}

pub async fn set_picture(account: Account, file: PathBuf) -> zbus::Result<()> {
    give_picture(&account.path, move || {
        pictures::square(&file, SIDE).map_err(failed)
    })
    .await
}

async fn give_picture(
    account: &OwnedObjectPath,
    make: impl FnOnce() -> zbus::Result<RgbImage> + Send + 'static,
) -> zbus::Result<()> {
    let folder = bluecosm_core::config::cache_folder().join("bluecosm");
    let file = folder.join("account.png");
    let new = file.clone();
    let made = tokio::task::spawn_blocking(move || {
        fs::create_dir_all(folder).map_err(failed)?;
        make()?.save(new).map_err(failed)
    });
    made.await.map_err(failed)??;
    let given = change(account, "SetIconFile", &(file.to_string_lossy(),)).await;
    // The system has its own copy now
    let _ = fs::remove_file(file);
    given
}

/// Makes an account. Its picture is nice to have, so it can be missing.
pub async fn add(new: New) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let kind = i32::from(new.is_admin);
    let accounts = accounts(&bus).await?;
    let path: OwnedObjectPath = accounts
        .call("CreateUser", &(&new.user, &new.full, kind))
        .await?;
    if let Err(why) = give_password(&path, new.password).await {
        // Nobody could log in to it
        let id: u64 = user(&bus, &path).await?.get_property("Uid").await?;
        delete(&accounts, id, true).await?;
        return Err(why);
    }
    let made = give_picture(&path, move || {
        draw(&new.full, new.color).ok_or_else(|| failed(crate::fl!("common-error-draw-avatar")))
    });
    if let Err(why) = made.await {
        eprintln!("The new account has no picture: {why}");
    }
    Ok(())
}

pub async fn remove(account: Account, with_files: bool) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    delete(&accounts(&bus).await?, account.id, with_files).await
}

async fn delete(accounts: &Proxy<'_>, id: u64, with_files: bool) -> zbus::Result<()> {
    let account = (id as i64, with_files);
    accounts.call_method("DeleteUser", &account).await.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_usernames() {
        assert_eq!(username_for("Robin Dahl"), "robin");
        assert_eq!(username_for("  Jürgen  Groß"), "juergen");
        assert_eq!(username_for("3PO"), "po");
        assert_eq!(username_for("李"), "");
        for name in ["Robin", "Åse-Marie", "Łukasz"] {
            assert!(is_username(&username_for(name)), "{name}");
        }
    }

    #[test]
    fn knows_what_can_be_a_username() {
        for name in ["sam-2", "john.doe", "alice_b", "_admin", "j.smith_2-a"] {
            assert!(is_username(name), "{name}");
        }
        for name in [
            "", ".", "..", ".sam", "2sam", "Sam", "sam lind", "-sam", "sam\n",
        ] {
            assert!(!is_username(name), "{name}");
        }
        assert!(!is_username(&"a".repeat(32)));
    }

    #[test]
    fn rates_passwords() {
        assert_eq!(strength(""), 0);
        assert_eq!(strength("abc"), 1);
        assert_eq!(strength("abcdefghijkl"), 2);
        assert_eq!(strength("Abcdefghijkl"), 3);
        assert_eq!(strength("Abcdefghijk-1"), 4);
    }

    #[test]
    fn hashes_a_password_differently_each_time() {
        let [one, other] = [(); 2].map(|()| hash("secret").unwrap());
        assert!(one.starts_with('$') && !one.contains("secret"));
        assert_ne!(one, other);
        assert!(hash("a\0b").is_err());
    }

    #[test]
    fn knows_the_colour_behind_a_letter() {
        for color in 0..COLORS.len() {
            assert_eq!(color_of(&draw("<Sam", color).unwrap()), Some(color));
        }
        assert_eq!(color_of(&RgbImage::new(SIDE, SIDE)), None);
    }
}
