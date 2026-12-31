mod app;
mod data;
mod runner;
mod ui;

use std::io;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use app::{App, ConfirmAction, Modal, Tab, TaskState, filtered_pages_for};
use crossterm::event::{self, Event as TermEvent, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use data::{SourceItem, repo_root};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use runner::{ActiveProcess, Event, spawn_command, spawn_refresh};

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
    let mut app = App::new(repo.clone());

    spawn_refresh(&repo, tx.clone());
    let mut last_tick = Instant::now();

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
                    app.status_banner = Some((success, summary));
                    spawn_refresh(&app.repo, tx.clone());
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
                Event::VmsLoaded(res) => match res {
                    Ok(vms) => {
                        app.vm_error = None;
                        app.vms = vms;
                        app.clamp_selections();
                    }
                    Err(err) => {
                        app.vm_error = Some(err);
                    }
                },
            }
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
            last_tick = Instant::now();
        }

        if app.should_quit {
            let _ = proc_handle.cancel();
            break;
        }
    }

    Ok(())
}

fn launch_task(
    app: &mut App,
    label: impl Into<String>,
    args: Vec<String>,
    envs: Vec<(String, String)>,
    handle: &ActiveProcess,
    tx: &Sender<Event>,
) {
    if app.active_task.is_some() {
        app.push_log(
            true,
            "A task is already running (press Ctrl+C to cancel it).".into(),
        );
        return;
    }
    let label = label.into();
    let script = app.repo.join("tools/vm.sh").to_string_lossy().to_string();
    app.status_banner = None;
    app.active_task = Some(TaskState {
        label: label.clone(),
        started: Instant::now(),
    });
    spawn_command(
        label,
        script,
        args,
        envs,
        app.repo.clone(),
        handle.clone(),
        tx.clone(),
    );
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
                    let len = filtered_pages_for(&filter).len();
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
                    let pages = filtered_pages_for(&filter);
                    if let Some((page, _)) = pages.get(selected) {
                        let page = (*page).to_owned();
                        app.modal = Modal::None;
                        let wt = match app.selected_source() {
                            Some(SourceItem::Local(w)) => w.path,
                            _ => app.repo.to_string_lossy().to_string(),
                        };
                        launch_task(
                            app,
                            format!("preview {page}"),
                            vec!["--worktree".into(), wt, "preview".into(), page],
                            Vec::new(),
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
            app.tab = Tab::Vms;
            return;
        }
        KeyCode::Char('3') => {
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
            app.push_log(false, "Refreshing worktrees, PRs, and VMs...".into());
            spawn_refresh(&app.repo, tx.clone());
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
            KeyCode::Enter => {
                let wt = app
                    .selected_preview_worktree()
                    .map(|w| w.path.clone())
                    .unwrap_or_else(|| app.repo.to_string_lossy().to_string());
                let (page, _) = app.selected_preview_page();
                let (locale, _) = app.selected_preview_locale();
                let mut args = vec!["--worktree".into(), wt, "preview".into(), page.to_owned()];
                if !locale.is_empty() {
                    args.push("--locale".into());
                    args.push(locale.to_owned());
                }
                launch_task(app, format!("preview {page}"), args, Vec::new(), handle, tx);
            }
            _ => {}
        },
    }
}
