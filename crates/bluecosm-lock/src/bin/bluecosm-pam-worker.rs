// SPDX-License-Identifier: GPL-3.0-only
//! Minimal short-lived subprocess that talks to `libpam` on behalf of `bluecosm-lock`.
//!
//! Running PAM in its own process lets the lock screen kill a stuck hardware/network PAM module
//! cleanly, keeps `libpam` out of `bluecosm-lock`'s address space, and prevents C-PAM crashes from
//! taking down the lock screen.

#[path = "../pam_proto.rs"]
#[expect(dead_code, reason = "shared protocol module with bluecosm-lock")]
mod pam_proto;

use std::{
    env,
    ffi::{CStr, CString, c_char, c_int, c_void},
    fs,
    io::{self, BufRead, BufReader, Write},
    os::fd::{AsRawFd as _, FromRawFd as _},
    process::ExitCode,
    ptr,
};

use pam_proto::{Prompt, Refusal, Says, Secret, WorkerEvent, WorkerResult, normalize_prompt};
use zeroize::{Zeroize as _, Zeroizing};

const SUCCESS: c_int = 0;
const PAM_CRED_UNAVAIL: c_int = 9;
const PAM_IGNORE: c_int = 25;
const PAM_REFRESH_CRED: c_int = 0x0010;
const FAILED_TO_TALK: c_int = 19;
const HIDDEN: c_int = 1;
const SHOWN: c_int = 2;
/// More questions at once than this are a mistake, as PAM has it
const MOST: usize = 32;

#[repr(C)]
struct Question {
    kind: c_int,
    words: *const c_char,
}

#[repr(C)]
struct Answer {
    words: *mut c_char,
    /// Always 0
    code: c_int,
}

#[repr(C)]
struct Conversation {
    converse: extern "C" fn(c_int, *const *const Question, *mut *mut Answer, *mut c_void) -> c_int,
    data: *mut c_void,
}

enum Handle {}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conversation: *const Conversation,
        handle: *mut *mut Handle,
    ) -> c_int;
    fn pam_authenticate(handle: *mut Handle, flags: c_int) -> c_int;
    fn pam_acct_mgmt(handle: *mut Handle, flags: c_int) -> c_int;
    fn pam_setcred(handle: *mut Handle, flags: c_int) -> c_int;
    fn pam_strerror(handle: *mut Handle, answer: c_int) -> *const c_char;
    fn pam_end(handle: *mut Handle, answer: c_int) -> c_int;
}

unsafe extern "C" {
    fn dgettext(domainname: *const c_char, msgid: *const c_char) -> *const c_char;
}

/// Returns whether a hidden PAM prompt matches the standard English or localized `Linux-PAM`
/// password prompt.
fn is_pam_password_prompt(words: &str, is_hidden: bool) -> bool {
    if !is_hidden {
        return false;
    }
    let norm = normalize_prompt(words);
    if norm.is_empty() || norm == "password" {
        return true;
    }
    for msgid in [c"Password: ", c"Password:"] {
        // SAFETY: Both C strings are static null-terminated literals, and `dgettext` returns
        // either null or a valid pointer to a null-terminated catalog string.
        let localized = unsafe {
            let ptr = dgettext(c"Linux-PAM".as_ptr(), msgid.as_ptr());
            (!ptr.is_null()).then(|| CStr::from_ptr(ptr).to_string_lossy())
        };
        if localized.is_some_and(|text| normalize_prompt(&text) == norm) {
            return true;
        }
    }
    false
}

/// Duplicates the protocol stdin/stdout descriptors as private `CLOEXEC` files, then redirects
/// `STDOUT_FILENO` to `STDERR_FILENO` and `STDIN_FILENO` to `/dev/null` so chatty PAM modules
/// cannot corrupt the JSON line protocol or consume answers.
fn isolate_stdio(
    in_fd: c_int,
    out_fd: c_int,
    err_fd: c_int,
    devnull_fd: c_int,
) -> io::Result<(fs::File, fs::File)> {
    // SAFETY: `fcntl(F_DUPFD_CLOEXEC)` returns a new owned descriptor >= 3 or -1 on error.
    let proto_in_raw = unsafe { libc::fcntl(in_fd, libc::F_DUPFD_CLOEXEC, 3) };
    if proto_in_raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `proto_in_raw` is a valid, freshly duplicated descriptor not owned elsewhere.
    let proto_in = unsafe { fs::File::from_raw_fd(proto_in_raw) };

    // SAFETY: `fcntl(F_DUPFD_CLOEXEC)` returns a new owned descriptor >= 3 or -1 on error.
    let proto_out_raw = unsafe { libc::fcntl(out_fd, libc::F_DUPFD_CLOEXEC, 3) };
    if proto_out_raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `proto_out_raw` is a valid, freshly duplicated descriptor not owned elsewhere.
    let proto_out = unsafe { fs::File::from_raw_fd(proto_out_raw) };

    // SAFETY: `err_fd` and `out_fd` are open descriptors owned by the caller.
    if unsafe { libc::dup2(err_fd, out_fd) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `devnull_fd` and `in_fd` are open descriptors owned by the caller.
    if unsafe { libc::dup2(devnull_fd, in_fd) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((proto_in, proto_out))
}

fn isolate_protocol_io() -> io::Result<(BufReader<fs::File>, fs::File)> {
    let devnull = fs::File::open("/dev/null")?;
    let (proto_in, proto_out) = isolate_stdio(
        libc::STDIN_FILENO,
        libc::STDOUT_FILENO,
        libc::STDERR_FILENO,
        devnull.as_raw_fd(),
    )?;
    Ok((BufReader::new(proto_in), proto_out))
}

/// Who PAM talks to
struct Talk<'a> {
    says: &'a mut dyn FnMut(Says),
    read_answer: &'a mut dyn FnMut() -> Option<Secret>,
}

fn main() -> ExitCode {
    // A picture of its memory after a crash could hold a password.
    let none = rustix::process::Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    if let Err(why) = rustix::process::setrlimit(rustix::process::Resource::Core, none) {
        eprintln!("A crash could leave a password behind: {why}");
    }

    let args: Vec<String> = env::args().skip(1).collect();
    let [service, user] = args.as_slice() else {
        eprintln!("Usage: bluecosm-pam-worker <service> <user>");
        return ExitCode::from(2);
    };

    // Activate the inherited LANG/LC_* locale so libpam returns localized prompts (e.g. "Passwort:").
    // SAFETY: Passing an empty C string selects the environment locale in a single-threaded main().
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }

    let (mut reader, mut out) = match isolate_protocol_io() {
        Ok(io) => io,
        Err(why) => {
            eprintln!("Failed to isolate PAM worker protocol I/O: {why}");
            return ExitCode::FAILURE;
        }
    };

    let result = check(
        service,
        user,
        |says| {
            let event = match says {
                Says::Asks(prompt) => WorkerEvent::Asks {
                    words: prompt.words,
                    is_hidden: prompt.is_hidden,
                    is_password: prompt.is_password,
                },
                Says::Tells(words) => WorkerEvent::Tells { words },
            };
            let _ = write_event(&mut out, &event);
        },
        &mut || read_secret_line(&mut reader),
    );

    let decided = WorkerEvent::Decided {
        result: WorkerResult::from(result),
    };
    if let Err(why) = write_event(&mut out, &decided) {
        eprintln!("Failed to send PAM result: {why}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn write_event(out: &mut impl Write, event: &WorkerEvent) -> io::Result<()> {
    serde_json::to_writer(&mut *out, event).map_err(io::Error::other)?;
    out.write_all(b"\n")?;
    out.flush()
}

fn read_secret_line(reader: &mut impl BufRead) -> Option<Secret> {
    let mut line = Zeroizing::new(String::new());
    let read = reader.read_line(&mut line).ok()?;
    if read == 0 {
        return None;
    }
    let decoded: Result<String, _> = serde_json::from_str(line.trim_end_matches(['\r', '\n']));
    line.zeroize();
    let secret = Zeroizing::new(decoded.ok()?);
    Some(Secret::from(secret))
}

/// Asks until PAM has decided. Preserves inherited locale/session environment variables.
fn check(
    service: &str,
    user: &str,
    mut says: impl FnMut(Says),
    read_answer: &mut dyn FnMut() -> Option<Secret>,
) -> Result<(), Refusal> {
    let (Ok(service), Ok(user)) = (CString::new(service), CString::new(user)) else {
        return Err(Refusal::Broken);
    };
    let mut talk = Talk {
        says: &mut says,
        read_answer,
    };
    let conversation = Conversation {
        converse,
        data: (&raw mut talk).cast(),
    };
    let mut handle = ptr::null_mut();
    // SAFETY: `talk` and `conversation` live until after `pam_end`, and all strings end with a zero.
    unsafe {
        let started = pam_start(
            service.as_ptr(),
            user.as_ptr(),
            &raw const conversation,
            &raw mut handle,
        );
        if started != SUCCESS {
            return Err(Refusal::Broken);
        }
        let mut answer = pam_authenticate(handle, 0);
        if answer == SUCCESS {
            answer = pam_acct_mgmt(handle, 0);
        }
        if answer == SUCCESS {
            refresh_credentials(handle);
        } else {
            let why = CStr::from_ptr(pam_strerror(handle, answer));
            eprintln!("Nobody got in: {}", why.to_string_lossy());
        }
        pam_end(handle, answer);
        refusal(answer)
    }
}

/// Refreshes PAM credentials (e.g. Kerberos tickets / keyring hooks) after successful auth.
///
/// # Safety
/// `handle` must be a valid, authenticated PAM handle.
unsafe fn refresh_credentials(handle: *mut Handle) {
    // SAFETY: caller guarantees `handle` is valid.
    unsafe {
        let status = pam_setcred(handle, PAM_REFRESH_CRED);
        if !matches!(status, SUCCESS | PAM_CRED_UNAVAIL | PAM_IGNORE) {
            let why = CStr::from_ptr(pam_strerror(handle, status));
            eprintln!(
                "PAM credentials were not refreshed: {}",
                why.to_string_lossy()
            );
        }
    }
}

fn refusal(answer: c_int) -> Result<(), Refusal> {
    match answer {
        SUCCESS => Ok(()),
        // PAM_AUTH_ERR, PAM_CRED_INSUFFICIENT
        7 | 8 => Err(Refusal::Wrong),
        // PAM_MAXTRIES
        11 => Err(Refusal::TooMany),
        // PAM_PERM_DENIED, PAM_USER_UNKNOWN, PAM_NEW_AUTHTOK_REQD, PAM_ACCT_EXPIRED
        6 | 10 | 12 | 13 => Err(Refusal::Account),
        _ => Err(Refusal::Broken),
    }
}

/// PAM calls this with its questions. It frees the answers itself, so they come from `calloc`.
extern "C" fn converse(
    count: c_int,
    questions: *const *const Question,
    answers: *mut *mut Answer,
    data: *mut c_void,
) -> c_int {
    let count = usize::try_from(count).unwrap_or_default();
    if count == 0 || count > MOST || questions.is_null() || answers.is_null() || data.is_null() {
        return FAILED_TO_TALK;
    }
    // SAFETY: PAM gives as many questions as it says, and `data` is the `Talk` from `check`.
    unsafe {
        let talk = &mut *data.cast::<Talk<'_>>();
        let all = libc::calloc(count, size_of::<Answer>()).cast::<Answer>();
        if all.is_null() {
            return FAILED_TO_TALK;
        }
        for index in 0..count {
            let question = &**questions.add(index);
            let words = if question.words.is_null() {
                String::new()
            } else {
                let words = CStr::from_ptr(question.words).to_string_lossy();
                words.trim().to_owned()
            };
            if question.kind != HIDDEN && question.kind != SHOWN {
                (talk.says)(Says::Tells(words));
                continue;
            }
            let is_hidden = question.kind == HIDDEN;
            let is_password = is_pam_password_prompt(&words, is_hidden);
            (talk.says)(Says::Asks(Prompt {
                words,
                is_hidden,
                is_password,
            }));
            let words = (talk.read_answer)();
            let words = words.map_or(ptr::null_mut(), |answer| copy(&answer));
            if words.is_null() {
                wipe(all, count);
                return FAILED_TO_TALK;
            }
            (*all.add(index)).words = words;
        }
        *answers = all;
    }
    SUCCESS
}

/// A copy that ends with a zero and that PAM can free
fn copy(secret: &Secret) -> *mut c_char {
    let words = secret.letters().as_bytes();
    // SAFETY: there is room for all of it and the zero at the end, which `calloc` wrote.
    unsafe {
        let copy = libc::calloc(words.len() + 1, 1).cast::<u8>();
        if !copy.is_null() {
            ptr::copy_nonoverlapping(words.as_ptr(), copy, words.len());
        }
        copy.cast()
    }
}

/// Wipes answers that PAM doesn't get.
///
/// # Safety
/// They are from `calloc`, and there are this many.
unsafe fn wipe(answers: *mut Answer, count: usize) {
    // SAFETY: see above. Those without words are null.
    unsafe {
        for index in 0..count {
            let words = (*answers.add(index)).words;
            if !words.is_null() {
                std::slice::from_raw_parts_mut(words.cast::<u8>(), libc::strlen(words)).zeroize();
                libc::free(words.cast());
            }
        }
        libc::free(answers.cast());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pam_gets_answers_and_tells_things() {
        let mut secret = Secret::default();
        secret.push("open");
        let mut queue = std::collections::VecDeque::from([secret]);
        let mut read_answer = || queue.pop_front();
        let heard = std::cell::RefCell::new(Vec::new());
        let mut says = |it| heard.borrow_mut().push(it);
        let mut talk = Talk {
            says: &mut says,
            read_answer: &mut read_answer,
        };
        let questions =
            [(4, c"Look here "), (HIDDEN, c"Password: ")].map(|(kind, words)| Question {
                kind,
                words: words.as_ptr(),
            });
        let questions = [&raw const questions[0], &raw const questions[1]];
        let data = (&raw mut talk).cast();
        let mut all = ptr::null_mut();
        assert_eq!(converse(2, questions.as_ptr(), &raw mut all, data), SUCCESS);
        // SAFETY: there are two answers, and the second one has words.
        unsafe {
            assert!((*all).words.is_null());
            assert_eq!(CStr::from_ptr((*all.add(1)).words), c"open");
            wipe(all, 2);
        }
        let told = Says::Tells("Look here".to_owned());
        let asked = Says::Asks(Prompt {
            words: "Password:".to_owned(),
            is_hidden: true,
            is_password: true,
        });
        assert_eq!(*heard.borrow(), [told, asked]);
        // Nobody answers any more
        let answer = converse(1, &raw const questions[1], &raw mut all, data);
        assert_eq!(answer, FAILED_TO_TALK);
    }

    #[test]
    fn recognizes_standard_password_prompts() {
        assert!(is_pam_password_prompt("Password:", true));
        assert!(is_pam_password_prompt("Password: ", true));
        assert!(is_pam_password_prompt("", true));
        assert!(!is_pam_password_prompt("Password:", false));
        assert!(!is_pam_password_prompt("Verification code:", true));
    }

    #[test]
    fn isolates_protocol_pipe_from_stdout_and_stdin() {
        let pipe = || -> (fs::File, fs::File) {
            let mut fds = [0; 2];
            // SAFETY: `fds` points to a 2-element array for `pipe`.
            assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
            // SAFETY: Both descriptors come from a successful `pipe` call.
            unsafe { (fs::File::from_raw_fd(fds[0]), fs::File::from_raw_fd(fds[1])) }
        };
        let (in_read, mut in_write) = pipe();
        let (mut out_read, out_write) = pipe();
        let (mut err_read, err_write) = pipe();
        let devnull = fs::File::open("/dev/null").unwrap();

        let (mut proto_in, mut proto_out) = isolate_stdio(
            in_read.as_raw_fd(),
            out_write.as_raw_fd(),
            err_write.as_raw_fd(),
            devnull.as_raw_fd(),
        )
        .unwrap();

        // Anything written to the original `out_write` (module stdout) goes to `err_read`.
        (&out_write).write_all(b"module noise\n").unwrap();
        // Protocol writes go cleanly to `out_read`.
        proto_out.write_all(b"{\"kind\":\"tells\"}\n").unwrap();
        drop(proto_out);
        drop(out_write);
        drop(err_write);

        let mut proto_buf = String::new();
        io::Read::read_to_string(&mut out_read, &mut proto_buf).unwrap();
        assert_eq!(proto_buf, "{\"kind\":\"tells\"}\n");

        let mut err_buf = String::new();
        io::Read::read_to_string(&mut err_read, &mut err_buf).unwrap();
        assert_eq!(err_buf, "module noise\n");

        // Secret written to `in_write` still reaches `proto_in`, while redirected `in_read` sees EOF.
        in_write.write_all(b"\"secret\"\n").unwrap();
        drop(in_write);
        let mut secret_buf = String::new();
        io::Read::read_to_string(&mut proto_in, &mut secret_buf).unwrap();
        assert_eq!(secret_buf, "\"secret\"\n");
        let mut devnull_buf = String::new();
        io::Read::read_to_string(&mut (&in_read), &mut devnull_buf).unwrap();
        assert_eq!(devnull_buf, "");
    }

    #[test]
    fn only_success_opens() {
        for answer in 1..40 {
            assert!(refusal(answer).is_err());
        }
        assert_eq!(refusal(SUCCESS), Ok(()));
    }

    #[test]
    fn reads_secret_json_lines() {
        let mut cursor = io::Cursor::new("\"hunter2\"\n");
        let secret = read_secret_line(&mut cursor).unwrap();
        assert_eq!(secret.letters(), "hunter2");
        assert!(read_secret_line(&mut cursor).is_none());
    }
}
