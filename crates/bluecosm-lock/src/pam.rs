// SPDX-License-Identifier: GPL-3.0-only
//! Runs PAM authentication in a minimal short-lived subprocess (`bluecosm-pam-worker`).
//!
//! `bluecosm-lock` itself never links `libpam`, and dropping [`WorkerHandle`] cancels and kills the
//! worker immediately (`kill_on_drop`), so stuck hardware/network PAM modules cannot hang the lock
//! screen and C-PAM crashes cannot take it down.

use std::{ffi::CStr, path::PathBuf, process::Stdio};

use futures::{Stream, StreamExt as _, channel::mpsc, stream};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader},
    process::Command,
    sync::{mpsc as tmpsc, oneshot},
};
use zeroize::{Zeroize as _, Zeroizing};

pub use crate::pam_proto::{Prompt, Refusal, Says, Secret, WorkerEvent};

const INSTALLED_WORKER: &str = "/usr/libexec/bluecosm/bluecosm-pam-worker";

/// What the worker driver reports back to the lock screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Says(Says),
    Decided(Result<(), Refusal>),
}

/// Handle to a running PAM worker subprocess. Dropping it cancels the conversation and kills the
/// worker via `kill_on_drop(true)`.
pub struct WorkerHandle {
    answers: tmpsc::UnboundedSender<Secret>,
    _cancel: oneshot::Sender<()>,
}

impl WorkerHandle {
    pub fn answer(&self, secret: Secret) {
        // If the worker is already gone, its EOF/Decided event reports that.
        let _ = self.answers.send(secret);
    }

    #[cfg(test)]
    pub(crate) fn disconnected() -> (Self, tmpsc::UnboundedReceiver<Secret>) {
        let (answers, rx) = tmpsc::unbounded_channel();
        let (_cancel, _) = oneshot::channel();
        (Self { answers, _cancel }, rx)
    }
}

fn worker_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        let sibling = exe.with_file_name("bluecosm-pam-worker");
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from(INSTALLED_WORKER)
}

/// Starts `bluecosm-pam-worker <service> <user>` and returns a handle to answer/cancel it plus a
/// stream of its events. Inherited locale and session environment variables are preserved.
pub fn spawn(service: &str, user: &str) -> (WorkerHandle, impl Stream<Item = Event> + use<>) {
    let args = [service.to_owned(), user.to_owned()];
    spawn_with(worker_path(), &args, &[])
}

fn spawn_with(
    program: PathBuf,
    args: &[String],
    extra_env: &[(&str, &str)],
) -> (WorkerHandle, impl Stream<Item = Event> + use<>) {
    let (answers_tx, mut answers_rx) = tmpsc::unbounded_channel::<Secret>();
    let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();
    let (events_tx, events_rx) = mpsc::unbounded::<Event>();
    let args = args.to_vec();
    let extra_env: Vec<(String, String)> = extra_env
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();

    let driver = stream::once(async move {
        let mut command = Command::new(&program);
        command
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true);
        for (key, value) in extra_env {
            command.env(key, value);
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(why) => {
                eprintln!("Could not start PAM worker {}: {why}", program.display());
                let _ = events_tx.unbounded_send(Event::Decided(Err(Refusal::Broken)));
                return;
            }
        };
        let Some(mut stdin) = child.stdin.take() else {
            eprintln!("PAM worker had no stdin");
            let _ = events_tx.unbounded_send(Event::Decided(Err(Refusal::Broken)));
            return;
        };
        let Some(stdout) = child.stdout.take() else {
            eprintln!("PAM worker had no stdout");
            let _ = events_tx.unbounded_send(Event::Decided(Err(Refusal::Broken)));
            return;
        };

        let mut lines = BufReader::new(stdout).lines();
        let mut decided = false;
        loop {
            tokio::select! {
                biased;
                _ = &mut cancel_rx => {
                    // Dropping `child` kills the worker immediately via `kill_on_drop(true)`.
                    return;
                }
                line = lines.next_line() => {
                    match line {
                        Ok(Some(line)) => {
                            match serde_json::from_str::<WorkerEvent>(&line) {
                                Ok(WorkerEvent::Asks {
                                    words,
                                    is_hidden,
                                    is_password,
                                }) => {
                                    let _ = events_tx.unbounded_send(Event::Says(Says::Asks(
                                        Prompt {
                                            words,
                                            is_hidden,
                                            is_password,
                                        },
                                    )));
                                }
                                Ok(WorkerEvent::Tells { words }) => {
                                    let _ = events_tx.unbounded_send(Event::Says(Says::Tells(words)));
                                }
                                Ok(WorkerEvent::Decided { result }) => {
                                    decided = true;
                                    let _ = events_tx.unbounded_send(Event::Decided(result.into()));
                                    break;
                                }
                                Err(why) => {
                                    eprintln!("Invalid message from PAM worker: {why}");
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(why) => {
                            eprintln!("Reading from PAM worker failed: {why}");
                            break;
                        }
                    }
                }
                answer = answers_rx.recv() => {
                    let Some(mut secret) = answer else {
                        // Caller dropped WorkerHandle; cancel and kill worker without emitting Broken.
                        return;
                    };
                    let encoded = serde_json::to_string(secret.letters()).map(Zeroizing::new);
                    secret.clear();
                    let Ok(mut payload) = encoded else {
                        break;
                    };
                    payload.push('\n');
                    let write = stdin.write_all(payload.as_bytes()).await;
                    let flush = stdin.flush().await;
                    payload.zeroize();
                    if write.is_err() || flush.is_err() {
                        break;
                    }
                }
            }
        }
        if !decided {
            let _ = events_tx.unbounded_send(Event::Decided(Err(Refusal::Broken)));
        }
    });

    let events = stream::select(events_rx, driver.filter_map(async |()| None));
    (
        WorkerHandle {
            answers: answers_tx,
            _cancel: cancel_tx,
        },
        events,
    )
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
    use std::time::{Duration, Instant};

    use super::*;

    #[tokio::test]
    async fn multi_prompt_exchange_and_locale_env_preservation() {
        let script = r#"
printf '{"kind":"tells","words":"LOC=%s/%s"}\n' "$LANG" "$LC_MESSAGES"
printf '{"kind":"asks","words":"Code:","is_hidden":false}\n'
read -r code
printf '{"kind":"asks","words":"Password:","is_hidden":true}\n'
read -r pw
if [ "$code" = '"1234"' ] && [ "$pw" = '"hunter2"' ]; then
  printf '{"kind":"decided","result":"ok"}\n'
else
  printf '{"kind":"decided","result":"wrong"}\n'
fi
"#;
        let args = vec!["-c".to_owned(), script.to_owned()];
        let (handle, events) = spawn_with(
            PathBuf::from("/bin/sh"),
            &args,
            &[("LANG", "de_DE.UTF-8"), ("LC_MESSAGES", "de_DE.UTF-8")],
        );
        let mut events = std::pin::pin!(events);
        assert_eq!(
            events.next().await,
            Some(Event::Says(Says::Tells(
                "LOC=de_DE.UTF-8/de_DE.UTF-8".to_owned()
            )))
        );
        assert_eq!(
            events.next().await,
            Some(Event::Says(Says::Asks(Prompt {
                words: "Code:".to_owned(),
                is_hidden: false,
                is_password: false,
            })))
        );
        let mut code = Secret::default();
        code.push("1234");
        handle.answer(code);
        assert_eq!(
            events.next().await,
            Some(Event::Says(Says::Asks(Prompt {
                words: "Password:".to_owned(),
                is_hidden: true,
                is_password: false,
            })))
        );
        let mut pw = Secret::default();
        pw.push("hunter2");
        handle.answer(pw);
        assert_eq!(events.next().await, Some(Event::Decided(Ok(()))));
    }

    #[tokio::test]
    async fn dropping_handle_kills_stuck_worker_promptly() {
        let marker = std::env::temp_dir().join(format!("bluecosm-pam-kill-{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        let script = format!(
            "printf '{{\"kind\":\"tells\",\"words\":\"waiting\"}}\\n'\nsleep 30\necho done > '{}'\n",
            marker.display()
        );
        let args = vec!["-c".to_owned(), script];
        let (handle, events) = spawn_with(PathBuf::from("/bin/sh"), &args, &[]);
        let mut events = std::pin::pin!(events);
        assert_eq!(
            events.next().await,
            Some(Event::Says(Says::Tells("waiting".to_owned())))
        );
        let start = Instant::now();
        drop(handle);
        assert!(events.next().await.is_none());
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(!marker.exists());
    }

    #[tokio::test]
    async fn crashing_worker_reports_broken() {
        let args = vec!["-c".to_owned(), "exit 137".to_owned()];
        let (_handle, events) = spawn_with(PathBuf::from("/bin/sh"), &args, &[]);
        let mut events = std::pin::pin!(events);
        assert_eq!(
            events.next().await,
            Some(Event::Decided(Err(Refusal::Broken)))
        );
    }
}
