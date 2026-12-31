use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;

use crate::data::{
    CiRun, DiskArtifact, PullRequest, VmEntry, Worktree, load_ci_runs, load_disk_artifacts,
    load_prs, load_vms, load_worktrees,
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
    VmsLoaded(Result<Vec<VmEntry>, String>),
    ArtifactsLoaded(Vec<DiskArtifact>),
    CiRunsLoaded(Result<Vec<CiRun>, String>),
}

/// Handle to cancel a currently running background subprocess.
#[derive(Clone, Default)]
pub struct ActiveProcess {
    child: Arc<Mutex<Option<Child>>>,
}

impl ActiveProcess {
    pub fn set(&self, child: Child) {
        if let Ok(mut guard) = self.child.lock() {
            *guard = Some(child);
        }
    }

    pub fn take(&self) -> Option<Child> {
        self.child.lock().ok().and_then(|mut g| g.take())
    }

    pub fn cancel(&self) -> bool {
        if let Ok(mut guard) = self.child.lock()
            && let Some(child) = guard.as_mut()
        {
            return child.kill().is_ok();
        }
        false
    }
}

/// Spawn non-blocking refresh threads for worktrees, remote PRs, VMs, artifacts, and CI runs.
pub fn spawn_refresh(repo: &Path, tx: Sender<Event>) {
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

    let r3 = repo.to_path_buf();
    let t3 = tx.clone();
    thread::spawn(move || {
        let _ = t3.send(Event::VmsLoaded(load_vms(&r3)));
    });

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

/// Run a command in a background thread, streaming stdout and stderr line-by-line.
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
            .stderr(Stdio::piped());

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
