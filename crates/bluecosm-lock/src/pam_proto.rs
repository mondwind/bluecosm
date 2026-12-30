// SPDX-License-Identifier: GPL-3.0-only
//! Shared non-FFI types and line protocol between `bluecosm-lock` and `bluecosm-pam-worker`.

use std::fmt;

use serde::{Deserialize, Serialize};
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

    /// The letters themselves, for a question whose answer may be seen or serialized to the worker.
    pub fn letters(&self) -> &str {
        &self.0
    }
}

impl From<Zeroizing<String>> for Secret {
    fn from(inner: Zeroizing<String>) -> Self {
        Self(inner)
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
    /// Whether it wants the password.
    pub fn is_password(&self) -> bool {
        let words = self.words.trim_end_matches(':');
        self.is_hidden && (words.is_empty() || words.eq_ignore_ascii_case("password"))
    }
}

/// Why nobody got in
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    Wrong,
    TooMany,
    /// The account doesn't exist, is locked or has expired
    Account,
    /// PAM itself doesn't work
    Broken,
}

/// Final outcome sent over the worker stdout protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerResult {
    Ok,
    Wrong,
    TooMany,
    Account,
    Broken,
}

impl From<Result<(), Refusal>> for WorkerResult {
    fn from(value: Result<(), Refusal>) -> Self {
        match value {
            Ok(()) => Self::Ok,
            Err(Refusal::Wrong) => Self::Wrong,
            Err(Refusal::TooMany) => Self::TooMany,
            Err(Refusal::Account) => Self::Account,
            Err(Refusal::Broken) => Self::Broken,
        }
    }
}

impl From<WorkerResult> for Result<(), Refusal> {
    fn from(value: WorkerResult) -> Self {
        match value {
            WorkerResult::Ok => Ok(()),
            WorkerResult::Wrong => Err(Refusal::Wrong),
            WorkerResult::TooMany => Err(Refusal::TooMany),
            WorkerResult::Account => Err(Refusal::Account),
            WorkerResult::Broken => Err(Refusal::Broken),
        }
    }
}

/// Newline-delimited JSON event emitted by `bluecosm-pam-worker` on stdout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorkerEvent {
    Asks { words: String, is_hidden: bool },
    Tells { words: String },
    Decided { result: WorkerResult },
}

#[cfg(test)]
mod tests {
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
    fn knows_which_question_wants_the_password() {
        let prompt = |words: &str, is_hidden| Prompt {
            words: words.to_owned(),
            is_hidden,
        };
        assert!(prompt("Password:", true).is_password());
        assert!(!prompt("Password:", false).is_password());
        assert!(!prompt("Verification code:", true).is_password());
    }
}
