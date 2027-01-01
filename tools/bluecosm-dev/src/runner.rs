use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::data::{
    CiRun, DiskArtifact, PullRequest, VmEntry, Worktree, load_ci_runs, load_disk_artifacts,
    load_prs, load_vms, load_worktrees, poll_vm_states,
};

/// Events sent from background workers back to the main TUI loop.
pub enum Event {
    LogLine {
        is_err: bool,
        line: String,
    },
    TaskFinished {
        label: String,
        success: bool,
        code: Option<i32>,
    },
    WorktreesLoaded(Vec<Worktree>),
    PrsLoaded(Result<Vec<PullRequest>, String>),
    VmsLoaded {
        generation: u64,
        res: Result<Vec<VmEntry>, String>,
    },
    VmStatesPolled(Vec<(String, String)>),
    ArtifactsLoaded(Vec<DiskArtifact>),
    CiRunsLoaded(Result<Vec<CiRun>, String>),
}

/// Handle to cancel a currently running background subprocess and its whole process group.
#[derive(Clone, Default)]
pub struct ActiveProcess {
    inner: Arc<Mutex<Option<(u32, Child)>>>,
}

fn signal_process_group(pgid: u32, signal: &str) {
    let target = format!("-{pgid}");
    let _ = Command::new("kill")
        .args([signal, "--", &target])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

impl ActiveProcess {
    pub fn set(&self, child: Child) {
        let pgid = child.id();
        if let Ok(mut guard) = self.inner.lock() {
            *guard = Some((pgid, child));
        }
    }

    pub fn take(&self) -> Option<Child> {
        self.inner
            .lock()
            .ok()
            .and_then(|mut g| g.take().map(|(_, c)| c))
    }

    /// Terminate the task's entire process group (parent + all descendants) so inherited
    /// stdout/stderr pipes close promptly and the workbench can accept new tasks.
    pub fn cancel(&self) -> bool {
        let pgid = self
            .inner
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|(id, _)| *id));
        let Some(pgid) = pgid else {
            return false;
        };

        signal_process_group(pgid, "-TERM");
        thread::sleep(Duration::from_millis(80));
        signal_process_group(pgid, "-KILL");

        if let Ok(mut guard) = self.inner.lock()
            && let Some((_, child)) = guard.as_mut()
        {
            let _ = child.kill();
        }
        true
    }
}

/// Spawn non-blocking refresh threads for worktrees, remote PRs, VMs, artifacts, and CI runs.
pub fn spawn_refresh(repo: &Path, tx: Sender<Event>, vm_generation: u64) {
    let r1 = repo.to_path_buf();
    let t1 = tx.clone();
    thread::spawn(move || {
        let _ = t1.send(Event::WorktreesLoaded(load_worktrees(&r1)));
    });

    let r2 = repo.to_path_buf();
    let t2 = tx.clone();
    thread::spawn(move || {
        let _ = t2.send(Event::PrsLoaded(load_prs(&r2)));
    });

    spawn_vm_refresh(repo, tx.clone(), vm_generation);

    let r4 = repo.to_path_buf();
    let t4 = tx.clone();
    thread::spawn(move || {
        let _ = t4.send(Event::ArtifactsLoaded(load_disk_artifacts(&r4)));
    });

    let r5 = repo.to_path_buf();
    let t5 = tx.clone();
    thread::spawn(move || {
        let _ = t5.send(Event::CiRunsLoaded(load_ci_runs(&r5)));
    });
}

/// Spawn a targeted full VM metadata refresh (`tools/vm.sh list --json`) without touching GitHub.
pub fn spawn_vm_refresh(repo: &Path, tx: Sender<Event>, generation: u64) {
    let r = repo.to_path_buf();
    thread::spawn(move || {
        let _ = tx.send(Event::VmsLoaded {
            generation,
            res: load_vms(&r),
        });
    });
}

/// Spawn a lightweight (~60ms) `virsh list --all` poll, skipping if one is already in flight.
pub fn spawn_vm_poll(tx: Sender<Event>, in_flight: &Arc<AtomicBool>) {
    if in_flight
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let guard = Arc::clone(in_flight);
    thread::spawn(move || {
        if let Ok(states) = poll_vm_states() {
            let _ = tx.send(Event::VmStatesPolled(states));
        }
        guard.store(false, Ordering::SeqCst);
    });
}

/// Fire-and-forget helper for live preview actions (`tools/vm.sh preview-send ...`) that must run
/// alongside an active nested compositor preview without replacing `ActiveProcess`.
pub fn spawn_preview_action(
    program: String,
    args: Vec<String>,
    cwd: std::path::PathBuf,
    tx: Sender<Event>,
) {
    thread::spawn(move || {
        let output = Command::new(&program)
            .args(&args)
            .current_dir(&cwd)
            .output();
        match output {
            Ok(out) => {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    if !line.trim().is_empty() {
                        let _ = tx.send(Event::LogLine {
                            is_err: false,
                            line: line.to_owned(),
                        });
                    }
                }
                for line in String::from_utf8_lossy(&out.stderr).lines() {
                    if !line.trim().is_empty() {
                        let _ = tx.send(Event::LogLine {
                            is_err: !out.status.success(),
                            line: line.to_owned(),
                        });
                    }
                }
            }
            Err(err) => {
                let _ = tx.send(Event::LogLine {
                    is_err: true,
                    line: format!("preview action failed: {err}"),
                });
            }
        }
    });
}

/// Run a command in a background thread inside its own process group, streaming stdout and stderr.
pub fn spawn_command(
    label: String,
    program: String,
    args: Vec<String>,
    envs: Vec<(String, String)>,
    cwd: std::path::PathBuf,
    handle: ActiveProcess,
    tx: Sender<Event>,
) {
    thread::spawn(move || {
        let _ = tx.send(Event::LogLine {
            is_err: false,
            line: format!("$ {program} {}", args.join(" ")),
        });

        let mut cmd = Command::new(&program);
        cmd.args(&args)
            .current_dir(&cwd)
            .envs(envs)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                let _ = tx.send(Event::LogLine {
                    is_err: true,
                    line: format!("spawn error: {err}"),
                });
                let _ = tx.send(Event::TaskFinished {
                    label,
                    success: false,
                    code: None,
                });
                return;
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        handle.set(child);

        let t_out = stdout.map(|s| {
            let tx_out = tx.clone();
            thread::spawn(move || {
                let reader = BufReader::new(s);
                for line in reader.lines().map_while(Result::ok) {
                    let _ = tx_out.send(Event::LogLine {
                        is_err: false,
                        line,
                    });
                }
            })
        });

        let t_err = stderr.map(|s| {
            let tx_err = tx.clone();
            thread::spawn(move || {
                let reader = BufReader::new(s);
                for line in reader.lines().map_while(Result::ok) {
                    let _ = tx_err.send(Event::LogLine { is_err: true, line });
                }
            })
        });

        if let Some(t) = t_out {
            let _ = t.join();
        }
        if let Some(t) = t_err {
            let _ = t.join();
        }

        let status = handle.take().and_then(|mut c| c.wait().ok());
        let (success, code) = match status {
            Some(st) => (st.success(), st.code()),
            None => (false, None),
        };
        let _ = tx.send(Event::TaskFinished {
            label,
            success,
            code,
        });
    });
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Instant;

    use super::*;

    #[test]
    fn cancels_descendant_processes_promptly() {
        let (tx, rx) = mpsc::channel();
        let handle = ActiveProcess::default();
        spawn_command(
            "descendant-test".into(),
            "bash".into(),
            vec!["-c".into(), "echo ready; sleep 60".into()],
            Vec::new(),
            std::env::temp_dir(),
            handle.clone(),
            tx,
        );

        let start = Instant::now();
        let mut saw_ready = false;
        while start.elapsed() < Duration::from_secs(5) {
            if let Ok(Event::LogLine { line, .. }) = rx.recv_timeout(Duration::from_millis(200))
                && line == "ready"
            {
                saw_ready = true;
                break;
            }
        }
        assert!(saw_ready, "child did not print ready");

        assert!(handle.cancel(), "cancel should report active process");

        let cancel_start = Instant::now();
        let mut finished = false;
        while cancel_start.elapsed() < Duration::from_secs(5) {
            if let Ok(Event::TaskFinished { success, .. }) =
                rx.recv_timeout(Duration::from_millis(200))
            {
                assert!(!success);
                finished = true;
                break;
            }
        }
        assert!(
            finished,
            "TaskFinished did not arrive promptly after cancel"
        );
    }
}
