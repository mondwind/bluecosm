mod app;
mod data;
mod runner;
mod ui;

use std::io::{self, Write};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use app::{App, ConfirmAction, InteractiveCmd, Modal, Tab, TaskState, filtered_targets_for};
use crossterm::event::{self, Event as TermEvent, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use data::{PreviewKind, PreviewTarget, SourceItem, repo_root};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use runner::{
    ActiveProcess, Event, spawn_command, spawn_preview_action, spawn_refresh, spawn_vm_poll,
    spawn_vm_refresh,
};

fn main() -> io::Result<()> {
    let repo = repo_root();

    // Restore terminal even on unexpected panics.
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        original_hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_app(&mut terminal, repo);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    res
}

fn run_app(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    repo: std::path::PathBuf,
) -> io::Result<()> {
    let (tx, rx) = mpsc::channel::<Event>();
    let proc_handle = ActiveProcess::default();
    let vm_poll_in_flight = Arc::new(AtomicBool::new(false));
    let mut app = App::new(repo.clone());

    let vm_gen = app.next_vm_generation();
    spawn_refresh(&repo, tx.clone(), vm_gen);
    let mut last_tick = Instant::now();
    let mut last_vm_poll = Instant::now();

    loop {
        while let Ok(ev) = rx.try_recv() {
            match ev {
                Event::LogLine { is_err, line } => app.push_log(is_err, line),
                Event::TaskFinished {
                    label,
                    success,
                    code,
                } => {
                    app.active_task = None;
                    let summary = if success {
                        format!("{label} done")
                    } else {
                        match code {
                            Some(c) => format!("{label} failed (exit {c})"),
                            None => format!("{label} cancelled/failed"),
                        }
                    };
                    app.push_log(!success, format!("── {summary} ──"));
                    app.set_banner(success, summary);
                    let vm_gen = app.next_vm_generation();
                    spawn_refresh(&app.repo, tx.clone(), vm_gen);
                }
                Event::WorktreesLoaded(wts) => {
                    app.worktrees = wts;
                    app.clamp_selections();
                }
                Event::PrsLoaded(res) => match res {
                    Ok(prs) => {
                        app.pr_error = None;
                        app.prs = prs;
                        app.clamp_selections();
                    }
                    Err(err) => {
                        app.pr_error = Some(err);
                    }
                },
                Event::VmsLoaded { generation, res } => {
                    app.apply_vms_loaded(generation, res);
                }
                Event::VmStatesPolled(states) => {
                    let (needs_full, transitions) = app.apply_polled_vm_states(&states);
                    for msg in transitions {
                        app.push_log(false, msg);
                    }
                    if needs_full {
                        spawn_vm_refresh(&app.repo, tx.clone(), app.vm_generation);
                    }
                }
                Event::ArtifactsLoaded(arts) => {
                    app.artifacts = arts;
                }
                Event::CiRunsLoaded(res) => match res {
                    Ok(runs) => {
                        app.ci_error = None;
                        app.ci_runs = runs;
                    }
                    Err(err) => {
                        app.ci_error = Some(err);
                    }
                },
            }
        }

        if let Some(cmd) = app.pending_interactive.take() {
            let (success, code) = run_interactive(terminal, &cmd, &app.repo)?;
            let summary = if success {
                format!("{} done", cmd.label)
            } else {
                match code {
                    Some(c) => format!("{} failed (exit {c})", cmd.label),
                    None => format!("{} failed", cmd.label),
                }
            };
            app.push_log(!success, format!("── {summary} ──"));
            app.set_banner(success, summary);
            let vm_gen = app.next_vm_generation();
            spawn_refresh(&app.repo, tx.clone(), vm_gen);
        }

        terminal.draw(|f| ui::draw(f, &app))?;

        if event::poll(Duration::from_millis(60))?
            && let TermEvent::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            handle_key(&mut app, key.code, key.modifiers, &proc_handle, &tx);
        }

        if last_tick.elapsed() >= Duration::from_millis(120) {
            app.spinner_tick = app.spinner_tick.wrapping_add(1);
            app.expire_banner();
            last_tick = Instant::now();
        }

        if last_vm_poll.elapsed() >= Duration::from_secs(2) {
            spawn_vm_poll(tx.clone(), &vm_poll_in_flight);
            last_vm_poll = Instant::now();
        }

        if app.should_quit {
            let _ = proc_handle.cancel();
            break;
        }
    }

    Ok(())
}

/// Self-contained PTY relay used when the host process lacks a controlling terminal
/// (for example after `flatpak-spawn --host` from inside a toolbox). Gives the child
/// a real controlling `/dev/tty` so `sudo` password prompts and interactive shells work.
const PTY_SHIM: &str = r#"
import errno, fcntl, os, pty, select, signal, sys, termios, tty

argv = sys.argv[1:]
if not argv:
    sys.exit(2)

stdin_fd = sys.stdin.fileno()
stdout_fd = sys.stdout.fileno()
stdin_is_tty = os.isatty(stdin_fd)
saved_attrs = termios.tcgetattr(stdin_fd) if stdin_is_tty else None

def copy_winsize(dst_fd):
    if not stdin_is_tty:
        return
    try:
        ws = fcntl.ioctl(stdin_fd, termios.TIOCGWINSZ, b"\x00" * 8)
        fcntl.ioctl(dst_fd, termios.TIOCSWINSZ, ws)
    except OSError:
        pass

def write_all(fd, data):
    view = memoryview(data)
    while view:
        try:
            n = os.write(fd, view)
            if n <= 0:
                return
            view = view[n:]
        except InterruptedError:
            continue
        except OSError:
            return

pid, master_fd = pty.fork()
if pid == 0:
    try:
        os.execvp(argv[0], argv)
    except OSError as exc:
        os.write(2, f"exec {argv[0]}: {exc}\n".encode())
        os._exit(127)

copy_winsize(master_fd)
def on_winch(_signum, _frame):
    copy_winsize(master_fd)
signal.signal(signal.SIGWINCH, on_winch)

try:
    if stdin_is_tty:
        tty.setraw(stdin_fd)
    watch_fds = [master_fd]
    if stdin_is_tty:
        watch_fds.append(stdin_fd)
    while True:
        try:
            readable, _, _ = select.select(watch_fds, [], [])
        except InterruptedError:
            continue
        if master_fd in readable:
            try:
                data = os.read(master_fd, 4096)
            except InterruptedError:
                continue
            except OSError as exc:
                if exc.errno == errno.EIO:
                    break
                raise
            if not data:
                break
            write_all(stdout_fd, data)
        if stdin_fd in readable:
            try:
                data = os.read(stdin_fd, 4096)
            except InterruptedError:
                continue
            except OSError:
                watch_fds = [master_fd]
                continue
            if not data:
                watch_fds = [master_fd]
                continue
            write_all(master_fd, data)
finally:
    if saved_attrs is not None:
        termios.tcsetattr(stdin_fd, termios.TCSADRAIN, saved_attrs)
    try:
        os.close(master_fd)
    except OSError:
        pass

_, status = os.waitpid(pid, 0)
code = os.waitstatus_to_exitcode(status)
if code < 0:
    code = 128 + (-code)
sys.exit(code)
"#;

fn has_controlling_tty() -> bool {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .is_ok()
}

fn interactive_command(program: &str, args: &[String], use_pty_shim: bool) -> Command {
    if use_pty_shim {
        let mut cmd = Command::new("python3");
        cmd.arg("-c").arg(PTY_SHIM).arg(program).args(args);
        cmd
    } else {
        let mut cmd = Command::new(program);
        cmd.args(args);
        cmd
    }
}

fn run_interactive(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    cmd: &InteractiveCmd,
    cwd: &std::path::Path,
) -> io::Result<(bool, Option<i32>)> {
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    println!("\n── Running interactively: {} ──", cmd.label);
    println!("$ {} {}\n", cmd.program, cmd.args.join(" "));
    let _ = io::stdout().flush();

    let use_pty = !has_controlling_tty();
    let status = interactive_command(&cmd.program, &cmd.args, use_pty)
        .envs(cmd.envs.iter().map(|(k, v)| (k, v)))
        .current_dir(cwd)
        .status();

    let result = match status {
        Ok(st) => {
            if st.success() {
                println!("\n── Finished cleanly ──");
            } else {
                println!("\n── Exited with status {} ──", st);
            }
            (st.success(), st.code())
        }
        Err(err) => {
            println!("\n── Failed to run command: {err} ──");
            (false, None)
        }
    };

    print!("Press Enter to return to bluecosm-dev...");
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);

    enable_raw_mode()?;
    execute!(terminal.backend_mut(), EnterAlternateScreen)?;
    terminal.hide_cursor()?;
    terminal.clear()?;

    Ok(result)
}

struct LaunchSpec {
    label: String,
    program: String,
    args: Vec<String>,
    envs: Vec<(String, String)>,
    is_nested_preview: bool,
}

fn launch_spec(app: &mut App, spec: LaunchSpec, handle: &ActiveProcess, tx: &Sender<Event>) {
    if app.active_task.is_some() {
        app.push_log(
            true,
            "A task is already running (press Ctrl+C to cancel it).".into(),
        );
        return;
    }
    app.status_banner = None;
    app.active_task = Some(TaskState {
        label: spec.label.clone(),
        started: Instant::now(),
        is_nested_preview: spec.is_nested_preview,
    });
    spawn_command(
        spec.label,
        spec.program,
        spec.args,
        spec.envs,
        app.repo.clone(),
        handle.clone(),
        tx.clone(),
    );
}

fn launch_program(
    app: &mut App,
    label: impl Into<String>,
    program: impl Into<String>,
    args: Vec<String>,
    envs: Vec<(String, String)>,
    handle: &ActiveProcess,
    tx: &Sender<Event>,
) {
    launch_spec(
        app,
        LaunchSpec {
            label: label.into(),
            program: program.into(),
            args,
            envs,
            is_nested_preview: false,
        },
        handle,
        tx,
    );
}

fn launch_task(
    app: &mut App,
    label: impl Into<String>,
    args: Vec<String>,
    envs: Vec<(String, String)>,
    handle: &ActiveProcess,
    tx: &Sender<Event>,
) {
    let script = app.repo.join("tools/vm.sh").to_string_lossy().to_string();
    launch_spec(
        app,
        LaunchSpec {
            label: label.into(),
            program: script,
            args,
            envs,
            is_nested_preview: false,
        },
        handle,
        tx,
    );
}

fn launch_preview_target(
    app: &mut App,
    wt: String,
    target: PreviewTarget,
    locale: &str,
    nested_settings: bool,
    handle: &ActiveProcess,
    tx: &Sender<Event>,
) {
    let mut args = vec!["--worktree".into(), wt, "preview".into()];
    let is_nested = match target.kind {
        PreviewKind::Shell => {
            args.push("--shell".into());
            args.push(target.id.to_owned());
            true
        }
        PreviewKind::Settings => {
            args.push("--settings".into());
            args.push(target.id.to_owned());
            if nested_settings {
                args.push("--nested".into());
            }
            nested_settings
        }
    };
    if !locale.is_empty() {
        args.push("--locale".into());
        args.push(locale.to_owned());
    }
    let script = app.repo.join("tools/vm.sh").to_string_lossy().to_string();
    launch_spec(
        app,
        LaunchSpec {
            label: format!("preview {}", target.label),
            program: script,
            args,
            envs: Vec::new(),
            is_nested_preview: is_nested,
        },
        handle,
        tx,
    );
}

fn send_preview_trigger(app: &mut App, action: &str, arg: Option<&str>, tx: &Sender<Event>) {
    if !app.is_nested_preview_running() {
        app.push_log(
            true,
            "No nested preview is running — launch a shell preview (e.g. desktop, panel, dock) first."
                .into(),
        );
        return;
    }
    let script = app.repo.join("tools/vm.sh").to_string_lossy().to_string();
    let mut args = vec!["preview-send".into(), action.to_owned()];
    if let Some(a) = arg {
        args.push(a.to_owned());
    }
    spawn_preview_action(script, args, app.repo.clone(), tx.clone());
}

fn queue_interactive(
    app: &mut App,
    label: impl Into<String>,
    program: impl Into<String>,
    args: Vec<String>,
    envs: Vec<(String, String)>,
) {
    if app.active_task.is_some() {
        app.push_log(
            true,
            "A task is already running (press Ctrl+C to cancel it).".into(),
        );
        return;
    }
    app.pending_interactive = Some(InteractiveCmd {
        label: label.into(),
        program: program.into(),
        args,
        envs,
    });
}

fn build_command_for(action_id: &str, repo: &std::path::Path) -> Option<(String, Vec<String>)> {
    let vm_sh = repo.join("tools/vm.sh").to_string_lossy().to_string();
    let cmd = match action_id {
        "build-iso" => ("just".to_owned(), vec!["build-iso".to_owned()]),
        "rebuild-iso" => (
            "bash".to_owned(),
            vec![
                "-c".to_owned(),
                "toolbox run -c bluecosm just build && just build-iso".to_owned(),
            ],
        ),
        "build-qcow2" => ("just".to_owned(), vec!["build-qcow2".to_owned()]),
        "build-raw" => ("just".to_owned(), vec!["build-raw".to_owned()]),
        "cloud-iso" => (
            "gh".to_owned(),
            vec![
                "workflow".to_owned(),
                "run".to_owned(),
                "build-disk.yml".to_owned(),
                "-f".to_owned(),
                "disk-type=anaconda-iso".to_owned(),
            ],
        ),
        "cloud-qcow2" => (
            "gh".to_owned(),
            vec![
                "workflow".to_owned(),
                "run".to_owned(),
                "build-disk.yml".to_owned(),
                "-f".to_owned(),
                "disk-type=qcow2".to_owned(),
            ],
        ),
        "build-image" => (
            "toolbox".to_owned(),
            vec![
                "run".to_owned(),
                "-c".to_owned(),
                "bluecosm".to_owned(),
                "just".to_owned(),
                "build".to_owned(),
            ],
        ),
        "build-image-local" => (vm_sh, vec!["build-local".to_owned()]),
        "rechunk" => (
            "toolbox".to_owned(),
            vec![
                "run".to_owned(),
                "-c".to_owned(),
                "bluecosm".to_owned(),
                "just".to_owned(),
                "rechunk".to_owned(),
            ],
        ),
        "rebuild-toolbox" => (
            "bash".to_owned(),
            vec![
                "-c".to_owned(),
                "toolbox rm -f bluecosm || true; podman build --pull -t localhost/bluecosm-toolbox:45 tools/toolbox && toolbox create --image localhost/bluecosm-toolbox:45 bluecosm".to_owned(),
            ],
        ),
        "podman-prune" => (
            "podman".to_owned(),
            vec!["image".to_owned(), "prune".to_owned(), "-f".to_owned()],
        ),
        "quick-lint" => (
            "toolbox".to_owned(),
            vec![
                "run".to_owned(),
                "-c".to_owned(),
                "bluecosm".to_owned(),
                "bash".to_owned(),
                "-lc".to_owned(),
                "just check && just lint".to_owned(),
            ],
        ),
        "rust-checks" => (
            "toolbox".to_owned(),
            vec![
                "run".to_owned(),
                "-c".to_owned(),
                "bluecosm".to_owned(),
                "bash".to_owned(),
                "-lc".to_owned(),
                "cargo fmt --check && cargo clippy --all-targets --locked -- --deny warnings && cargo test --locked".to_owned(),
            ],
        ),
        "format-all" => (
            "toolbox".to_owned(),
            vec![
                "run".to_owned(),
                "-c".to_owned(),
                "bluecosm".to_owned(),
                "bash".to_owned(),
                "-lc".to_owned(),
                "just fix && just format && cargo fmt".to_owned(),
            ],
        ),
        _ => return None,
    };
    Some(cmd)
}

fn vm_env_for(vm_name: &str) -> Vec<(String, String)> {
    vec![("VM_NAME".into(), vm_name.to_owned())]
}

fn handle_key(
    app: &mut App,
    code: KeyCode,
    modifiers: KeyModifiers,
    handle: &ActiveProcess,
    tx: &Sender<Event>,
) {
    if code == KeyCode::Char('c') && modifiers.contains(KeyModifiers::CONTROL) {
        if app.active_task.is_some() {
            if handle.cancel() {
                app.push_log(true, "Cancelling active task...".into());
            }
        } else {
            app.should_quit = true;
        }
        return;
    }

    // Handle active modals first
    match app.modal.clone() {
        Modal::Help => {
            if matches!(code, KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q')) {
                app.modal = Modal::None;
            }
            return;
        }
        Modal::Confirm(action) => {
            match code {
                KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                    app.modal = Modal::None;
                }
                KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y') => {
                    app.modal = Modal::None;
                    match action {
                        ConfirmAction::DeleteVm(name) => {
                            launch_task(
                                app,
                                format!("delete {name}"),
                                vec!["remove".into()],
                                vm_env_for(&name),
                                handle,
                                tx,
                            );
                        }
                        ConfirmAction::PruneStale { all } => {
                            let mut args = vec!["prune".into(), "--yes".into()];
                            if all {
                                args.push("--all".into());
                            }
                            launch_task(app, "prune VMs", args, Vec::new(), handle, tx);
                        }
                        ConfirmAction::CleanDiskArtifacts => {
                            launch_program(
                                app,
                                "clean disk artifacts",
                                "rm",
                                vec![
                                    "-rf".into(),
                                    "output/bootiso".into(),
                                    "output/qcow2".into(),
                                    "output/raw".into(),
                                ],
                                Vec::new(),
                                handle,
                                tx,
                            );
                        }
                    }
                }
                _ => {}
            }
            return;
        }
        Modal::PagePicker {
            mut filter,
            mut selected,
        } => {
            match code {
                KeyCode::Esc => {
                    app.modal = Modal::None;
                }
                KeyCode::Up => {
                    selected = selected.saturating_sub(1);
                    app.modal = Modal::PagePicker { filter, selected };
                }
                KeyCode::Down => {
                    let len = filtered_targets_for(&filter).len();
                    if selected + 1 < len {
                        selected += 1;
                    }
                    app.modal = Modal::PagePicker { filter, selected };
                }
                KeyCode::Backspace => {
                    filter.pop();
                    selected = 0;
                    app.modal = Modal::PagePicker { filter, selected };
                }
                KeyCode::Enter => {
                    let targets = filtered_targets_for(&filter);
                    if let Some(&target) = targets.get(selected) {
                        app.modal = Modal::None;
                        let wt = match app.selected_source() {
                            Some(SourceItem::Local(w)) => w.path,
                            _ => app.repo.to_string_lossy().to_string(),
                        };
                        launch_preview_target(
                            app,
                            wt,
                            target,
                            "",
                            app.preview_nested_settings,
                            handle,
                            tx,
                        );
                    } else {
                        app.modal = Modal::None;
                    }
                }
                KeyCode::Char(c) => {
                    filter.push(c);
                    selected = 0;
                    app.modal = Modal::PagePicker { filter, selected };
                }
                _ => {}
            }
            return;
        }
        Modal::None => {}
    }

    // Inline filter input on Preview Studio
    if app.tab == Tab::Preview && app.preview_filtering {
        match code {
            KeyCode::Esc | KeyCode::Enter => {
                app.preview_filtering = false;
            }
            KeyCode::Backspace => {
                app.preview_filter.pop();
                app.preview_page_idx = 0;
                app.clamp_selections();
            }
            KeyCode::Char(c) => {
                app.preview_filter.push(c);
                app.preview_page_idx = 0;
                app.clamp_selections();
            }
            _ => {}
        }
        return;
    }

    // Global keys
    match code {
        KeyCode::Char('q') => {
            app.should_quit = true;
            return;
        }
        KeyCode::Char('?') => {
            app.modal = Modal::Help;
            return;
        }
        KeyCode::Char('1') => {
            app.tab = Tab::Sources;
            return;
        }
        KeyCode::Char('2') => {
            app.tab = Tab::Build;
            return;
        }
        KeyCode::Char('3') => {
            app.tab = Tab::Vms;
            return;
        }
        KeyCode::Char('4') => {
            app.tab = Tab::Preview;
            return;
        }
        KeyCode::Tab => {
            app.tab = app.tab.next();
            return;
        }
        KeyCode::BackTab => {
            app.tab = app.tab.prev();
            return;
        }
        KeyCode::Char('L') => {
            app.log_expanded = !app.log_expanded;
            return;
        }
        KeyCode::PageUp => {
            app.log_scroll = (app.log_scroll + 5).min(app.logs.len().saturating_sub(1));
            return;
        }
        KeyCode::PageDown => {
            app.log_scroll = app.log_scroll.saturating_sub(5);
            return;
        }
        KeyCode::Char('r') => {
            app.push_log(
                false,
                "Refreshing worktrees, PRs, VMs, artifacts, and CI runs...".into(),
            );
            let vm_gen = app.next_vm_generation();
            spawn_refresh(&app.repo, tx.clone(), vm_gen);
            return;
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.move_up();
            return;
        }
        KeyCode::Down | KeyCode::Char('j') => {
            app.move_down();
            return;
        }
        _ => {}
    }

    // Tab-specific keys
    match app.tab {
        Tab::Sources => match code {
            KeyCode::Char('s') => {
                if let Some(src) = app.selected_source() {
                    match src {
                        SourceItem::Local(wt) => {
                            let label = format!("sync {}", wt.branch);
                            launch_task(
                                app,
                                label,
                                vec!["--worktree".into(), wt.path, "sync".into()],
                                Vec::new(),
                                handle,
                                tx,
                            );
                        }
                        SourceItem::RemotePr(pr) => {
                            launch_task(
                                app,
                                format!("sync PR #{}", pr.number),
                                vec!["pr".into(), pr.number.to_string(), "--sync".into()],
                                Vec::new(),
                                handle,
                                tx,
                            );
                        }
                    }
                }
            }
            KeyCode::Char('b') => {
                if let Some(src) = app.selected_source() {
                    match src {
                        SourceItem::Local(wt) => {
                            launch_task(
                                app,
                                format!("build {}", wt.branch),
                                vec!["--worktree".into(), wt.path, "new".into()],
                                Vec::new(),
                                handle,
                                tx,
                            );
                        }
                        SourceItem::RemotePr(pr) => {
                            launch_task(
                                app,
                                format!("build PR #{}", pr.number),
                                vec!["pr".into(), pr.number.to_string(), "--full".into()],
                                Vec::new(),
                                handle,
                                tx,
                            );
                        }
                    }
                }
            }
            KeyCode::Enter => {
                if let Some(SourceItem::RemotePr(pr)) = app.selected_source() {
                    launch_task(
                        app,
                        format!("PR #{}", pr.number),
                        vec!["pr".into(), pr.number.to_string()],
                        Vec::new(),
                        handle,
                        tx,
                    );
                } else {
                    launch_task(
                        app,
                        "show bluecosm",
                        vec!["show".into()],
                        Vec::new(),
                        handle,
                        tx,
                    );
                }
            }
            KeyCode::Char('p') => {
                app.modal = Modal::PagePicker {
                    filter: String::new(),
                    selected: 0,
                };
            }
            KeyCode::Char('v') => {
                launch_task(
                    app,
                    "show bluecosm",
                    vec!["show".into()],
                    Vec::new(),
                    handle,
                    tx,
                );
            }
            _ => {}
        },
        Tab::Build => match code {
            KeyCode::Enter => {
                if let Some(action) = app.selected_build_action()
                    && let Some((program, args)) = build_command_for(action.id, &app.repo)
                {
                    if action.interactive {
                        queue_interactive(app, action.title, program, args, Vec::new());
                    } else {
                        launch_program(app, action.title, program, args, Vec::new(), handle, tx);
                    }
                }
            }
            KeyCode::Char('I') => {
                queue_interactive(
                    app,
                    "run-vm-iso",
                    "just",
                    vec!["run-vm-iso".into()],
                    Vec::new(),
                );
            }
            KeyCode::Char('Q') => {
                queue_interactive(
                    app,
                    "run-vm-qcow2",
                    "just",
                    vec!["run-vm-qcow2".into()],
                    Vec::new(),
                );
            }
            KeyCode::Char('D') => {
                app.modal = Modal::Confirm(ConfirmAction::CleanDiskArtifacts);
            }
            _ => {}
        },
        Tab::Vms => {
            if code == KeyCode::Char('P') {
                app.modal = Modal::Confirm(ConfirmAction::PruneStale { all: false });
                return;
            }
            if code == KeyCode::Char('B') {
                launch_task(
                    app,
                    "bootstrap",
                    vec!["bootstrap".into()],
                    Vec::new(),
                    handle,
                    tx,
                );
                return;
            }
            let Some(vm) = app.selected_vm().cloned() else {
                return;
            };
            match code {
                KeyCode::Enter | KeyCode::Char('v') => {
                    launch_task(
                        app,
                        format!("show {}", vm.name),
                        vec!["show".into()],
                        vm_env_for(&vm.name),
                        handle,
                        tx,
                    );
                }
                KeyCode::Char('u') => {
                    launch_task(
                        app,
                        format!("start {}", vm.name),
                        vec!["start".into()],
                        vm_env_for(&vm.name),
                        handle,
                        tx,
                    );
                }
                KeyCode::Char('x') => {
                    launch_task(
                        app,
                        format!("stop {}", vm.name),
                        vec!["stop".into()],
                        vm_env_for(&vm.name),
                        handle,
                        tx,
                    );
                }
                KeyCode::Char('R') => {
                    launch_task(
                        app,
                        format!("reset {}", vm.name),
                        vec!["reset".into()],
                        vm_env_for(&vm.name),
                        handle,
                        tx,
                    );
                }
                KeyCode::Char('t') => {
                    launch_task(
                        app,
                        format!("test {}", vm.name),
                        vec!["test".into()],
                        vm_env_for(&vm.name),
                        handle,
                        tx,
                    );
                }
                KeyCode::Char('c') => {
                    launch_task(
                        app,
                        format!("screenshot {}", vm.name),
                        vec!["screenshot".into()],
                        vm_env_for(&vm.name),
                        handle,
                        tx,
                    );
                }
                KeyCode::Char('d') => {
                    app.modal = Modal::Confirm(ConfirmAction::DeleteVm(vm.name));
                }
                KeyCode::Char('S') => {
                    let script = app.repo.join("tools/vm.sh").to_string_lossy().to_string();
                    queue_interactive(
                        app,
                        format!("ssh {}", vm.name),
                        script,
                        vec!["ssh".into()],
                        vm_env_for(&vm.name),
                    );
                }
                _ => {}
            }
        }
        Tab::Preview => match code {
            KeyCode::Left | KeyCode::Char('h') => app.preview_col = app.preview_col.prev(),
            KeyCode::Right | KeyCode::Char('l') => app.preview_col = app.preview_col.next(),
            KeyCode::Char('/') => {
                app.preview_col = app::PreviewColumn::Page;
                app.preview_filtering = true;
            }
            KeyCode::Char('n') => {
                app.preview_nested_settings = !app.preview_nested_settings;
                let mode = if app.preview_nested_settings {
                    "nested cosmic-comp (frosted glass + Bluecosm title bars)"
                } else {
                    "direct host window (~2s)"
                };
                app.push_log(false, format!("Settings preview mode: {mode}"));
            }
            KeyCode::Char('H') => send_preview_trigger(app, "hub", None, tx),
            KeyCode::Char('A') => send_preview_trigger(app, "launcher", None, tx),
            KeyCode::Char('M') => send_preview_trigger(app, "quick-menu", None, tx),
            KeyCode::Char('S') => {
                let target = app.selected_preview_target();
                let page = (target.kind == PreviewKind::Settings).then_some(target.id);
                send_preview_trigger(app, "settings", page, tx);
            }
            KeyCode::Char('K') => send_preview_trigger(app, "lock", None, tx),
            KeyCode::Char('D') => send_preview_trigger(app, "display-numbers", None, tx),
            KeyCode::Enter => {
                let wt = app
                    .selected_preview_worktree()
                    .map(|w| w.path.clone())
                    .unwrap_or_else(|| app.repo.to_string_lossy().to_string());
                let target = app.selected_preview_target();
                let (locale, _) = app.selected_preview_locale();
                launch_preview_target(
                    app,
                    wt,
                    target,
                    locale,
                    app.preview_nested_settings,
                    handle,
                    tx,
                );
            }
            _ => {}
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pty_shim_provides_controlling_tty_and_propagates_exit_codes() {
        let ok = Command::new("setsid")
            .args([
                "-w",
                "python3",
                "-c",
                PTY_SHIM,
                "bash",
                "-c",
                "test -r /dev/tty && test -w /dev/tty && echo CHILD_TTY_OK",
            ])
            .output()
            .expect("run pty shim under setsid");
        assert!(
            ok.status.success(),
            "expected success, stderr={}",
            String::from_utf8_lossy(&ok.stderr)
        );
        let stdout = String::from_utf8_lossy(&ok.stdout);
        assert!(
            stdout.contains("CHILD_TTY_OK"),
            "missing marker in stdout={stdout:?}"
        );

        let fail = Command::new("setsid")
            .args(["-w", "python3", "-c", PTY_SHIM, "bash", "-c", "exit 42"])
            .status()
            .expect("run failing command via pty shim");
        assert_eq!(fail.code(), Some(42));
    }
}
