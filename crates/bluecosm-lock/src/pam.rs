//! Asks the system whether a password is right. PAM decides that, and may want more than a password,
//! such as a finger on a reader.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    fmt, ptr,
    sync::mpsc::Receiver,
};

use zeroize::{Zeroize as _, Zeroizing};

/// What someone types. It is wiped from memory once it isn't needed any more.
#[derive(Clone, Default)]
pub struct Secret(Zeroizing<String>);

/// Longer ones are cut off. The text never moves in memory, so no copy of it stays behind.
const LONGEST: usize = 512;

impl Secret {
    pub fn push(&mut self, letters: &str) {
        if self.0.capacity() < LONGEST {
            self.0.reserve_exact(LONGEST);
        }
        for letter in letters.chars().filter(|letter| !letter.is_control()) {
            if self.0.len() + letter.len_utf8() <= LONGEST {
                self.0.push(letter);
            }
        }
    }

    /// Takes the last letter away.
    pub fn pop(&mut self) {
        self.0.pop();
    }

    pub fn clear(&mut self) {
        self.0.zeroize();
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn count(&self) -> usize {
        self.0.chars().count()
    }

    pub fn take(&mut self) -> Self {
        std::mem::take(self)
    }

    /// The letters themselves, for a question whose answer may be seen
    pub fn letters(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str("Secret")
    }
}

/// What PAM says while it asks
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Says {
    /// It waits for an answer
    Asks(Prompt),
    /// Something to read, such as "Place your finger on the reader"
    Tells(String),
}

/// A question that PAM has
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    /// Such as "Password:" or "Verification code:"
    pub words: String,
    /// Whether nobody may see the answer
    pub is_hidden: bool,
}

impl Prompt {
    /// Whether it wants the password. These programs never choose a language for C libraries, so PAM
    /// always asks in English.
    pub fn is_password(&self) -> bool {
        let words = self.words.trim_end_matches(':');
        self.is_hidden && (words.is_empty() || words.eq_ignore_ascii_case("password"))
    }
}

/// Why nobody got in
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Wrong,
    TooMany,
    /// The account doesn't exist, is locked or has expired
    Account,
    /// PAM itself doesn't work
    Broken,
}

/// Asks until PAM has decided. This takes as long as the answers do. Without anybody who still
/// answers, it ends as `Broken`.
pub fn check(
    service: &str,
    user: &str,
    says: impl Fn(Says),
    answers: &Receiver<Secret>,
) -> Result<(), Refusal> {
    let (Ok(service), Ok(user)) = (CString::new(service), CString::new(user)) else {
        return Err(Refusal::Broken);
    };
    let talk = Talk {
        says: &says,
        answers,
    };
    let conversation = Conversation {
        converse,
        data: (&raw const talk).cast_mut().cast(),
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
        if answer != SUCCESS {
            let why = CStr::from_ptr(pam_strerror(handle, answer));
            eprintln!("Nobody got in: {}", why.to_string_lossy());
        }
        pam_end(handle, answer);
        refusal(answer)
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

/// Who PAM talks to
struct Talk<'a> {
    says: &'a dyn Fn(Says),
    answers: &'a Receiver<Secret>,
}

const SUCCESS: c_int = 0;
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
    fn pam_strerror(handle: *mut Handle, answer: c_int) -> *const c_char;
    fn pam_end(handle: *mut Handle, answer: c_int) -> c_int;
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
        let talk = &*data.cast::<Talk<'_>>();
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
            (talk.says)(Says::Asks(Prompt {
                words,
                is_hidden: question.kind == HIDDEN,
            }));
            let words = talk.answers.recv().ok();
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
    let words = secret.0.as_bytes();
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

/// The name of whoever runs this
pub fn user() -> Option<String> {
    // SAFETY: what it returns is read before anything else can ask again, on the only thread that does.
    unsafe {
        let person = libc::getpwuid(libc::getuid());
        let name = (!person.is_null()).then(|| CStr::from_ptr((*person).pw_name))?;
        Some(name.to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn secrets_stay_where_they_are_and_never_show() {
        let mut secret = Secret::default();
        secret.push("a");
        let place = secret.0.as_ptr();
        secret.push(&"ä\n".repeat(400));
        assert_eq!((secret.0.as_ptr(), secret.0.len()), (place, 511));
        secret.pop();
        assert_eq!(secret.count(), 255);
        assert_eq!(format!("{secret:?}"), "Secret");
        secret.clear();
        assert!(secret.is_empty());
    }

    #[test]
    fn pam_gets_answers_and_tells_things() {
        let (send, answers) = channel();
        let mut secret = Secret::default();
        secret.push("open");
        send.send(secret).unwrap();
        let heard = std::cell::RefCell::new(Vec::new());
        let says = |it| heard.borrow_mut().push(it);
        let talk = Talk {
            says: &says,
            answers: &answers,
        };
        let questions =
            [(4, c"Look here "), (HIDDEN, c"Password: ")].map(|(kind, words)| Question {
                kind,
                words: words.as_ptr(),
            });
        let questions = [&raw const questions[0], &raw const questions[1]];
        let data = (&raw const talk).cast_mut().cast();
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
        });
        assert_eq!(*heard.borrow(), [told, asked]);
        // Nobody answers any more
        drop(send);
        let answer = converse(1, &raw const questions[1], &raw mut all, data);
        assert_eq!(answer, FAILED_TO_TALK);
    }

    #[test]
    fn knows_which_question_wants_the_password() {
        let prompt = |words: &str, is_hidden| Prompt {
            words: words.to_owned(),
            is_hidden,
        };
        assert!(prompt("Password:", true).is_password());
        assert!(!prompt("Password:", false).is_password());
        assert!(!prompt("Verification code:", true).is_password());
    }

    #[test]
    fn only_success_opens() {
        for answer in 1..40 {
            assert!(refusal(answer).is_err());
        }
        assert_eq!(refusal(SUCCESS), Ok(()));
    }
}
