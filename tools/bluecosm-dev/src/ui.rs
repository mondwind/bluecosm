use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Clear, Gauge, List, ListItem, ListState, Paragraph, Row,
    Table, TableState, Wrap,
};

use crate::app::{App, ConfirmAction, Modal, PreviewColumn, Tab, filtered_targets_for};
use crate::data::{BUILD_ACTIONS, LOCALE_PRESETS, PrMode, PreviewKind, SourceItem, format_bytes};

const ACCENT: Color = Color::Rgb(56, 189, 248); // Sky cyan
const INDIGO: Color = Color::Rgb(129, 140, 248); // Cosmic indigo
const GREEN: Color = Color::Rgb(52, 211, 153); // Running / fast sync
const AMBER: Color = Color::Rgb(251, 191, 36); // Dirty / full build
const RED: Color = Color::Rgb(248, 113, 113); // Errors / orphan
const MUTED: Color = Color::Rgb(148, 163, 184); // Secondary text
const SURFACE: Color = Color::Rgb(30, 41, 59); // Highlight row
const BORDER: Color = Color::Rgb(71, 85, 105); // Subtle border

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let log_height = if app.log_expanded {
        Constraint::Percentage(48)
    } else {
        Constraint::Length(7)
    };

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header
            Constraint::Min(10),   // Main body
            log_height,            // Live log drawer
            Constraint::Length(1), // Footer hint bar
        ])
        .split(area);

    draw_header(frame, app, chunks[0]);
    match app.tab {
        Tab::Sources => draw_sources(frame, app, chunks[1]),
        Tab::Build => draw_build(frame, app, chunks[1]),
        Tab::Vms => draw_vms(frame, app, chunks[1]),
        Tab::Preview => draw_preview(frame, app, chunks[1]),
    }
    draw_logs(frame, app, chunks[2]);
    draw_footer(frame, app, chunks[3]);

    match &app.modal {
        Modal::None => {}
        Modal::Help => draw_help_modal(frame, area),
        Modal::Confirm(action) => draw_confirm_modal(frame, action, area),
        Modal::PagePicker { filter, selected } => {
            draw_page_picker_modal(frame, filter, *selected, app.preview_nested_settings, area);
        }
    }
}

fn tab_style(active: bool) -> Style {
    if active {
        Style::default()
            .fg(Color::Rgb(15, 23, 42))
            .bg(ACCENT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(MUTED)
    }
}

fn draw_header(frame: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(40), Constraint::Length(38)])
        .split(area);

    let tabs_line = Line::from(vec![
        Span::styled(
            " ✦ BLUECOSM DEV ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled("│ ", Style::default().fg(BORDER)),
        Span::styled(" 1 Sources ", tab_style(app.tab == Tab::Sources)),
        Span::raw(" "),
        Span::styled(" 2 Build & Artifacts ", tab_style(app.tab == Tab::Build)),
        Span::raw(" "),
        Span::styled(" 3 VMs & Disks ", tab_style(app.tab == Tab::Vms)),
        Span::raw(" "),
        Span::styled(" 4 Preview ", tab_style(app.tab == Tab::Preview)),
    ]);

    let right_spans = if let Some(task) = &app.active_task {
        let secs = task.started.elapsed().as_secs();
        vec![
            Span::styled(
                format!("{} ", app.spinner_char()),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{} ({secs}s) ", task.label),
                Style::default().fg(Color::White),
            ),
        ]
    } else if let Some((ok, msg, _)) = &app.status_banner {
        let color = if *ok { GREEN } else { RED };
        let sym = if *ok { "✓" } else { "✗" };
        vec![Span::styled(
            format!("{sym} {msg} "),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        )]
    } else {
        vec![
            Span::styled(
                format!("● {} running ", app.running_vm_count()),
                Style::default().fg(if app.running_vm_count() > 0 {
                    GREEN
                } else {
                    MUTED
                }),
            ),
            Span::styled("│ ", Style::default().fg(BORDER)),
            Span::styled(
                format!("{} ", format_bytes(app.total_vm_bytes())),
                Style::default().fg(INDIGO).add_modifier(Modifier::BOLD),
            ),
        ]
    };

    let header_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER));
    frame.render_widget(header_block, area);

    let inner_left = Rect::new(
        cols[0].x + 1,
        cols[0].y + 1,
        cols[0].width.saturating_sub(1),
        1,
    );
    let inner_right = Rect::new(cols[1].x, cols[1].y + 1, cols[1].width.saturating_sub(1), 1);
    frame.render_widget(Paragraph::new(tabs_line), inner_left);
    frame.render_widget(
        Paragraph::new(Line::from(right_spans)).alignment(ratatui::layout::Alignment::Right),
        inner_right,
    );
}

fn draw_sources(frame: &mut Frame, app: &App, area: Rect) {
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(area);

    let sources = app.sources();
    let list_items: Vec<ListItem> = sources
        .iter()
        .map(|item| match item {
            SourceItem::Local(wt) => {
                let badge = if wt.is_main {
                    Span::styled("[main] ", Style::default().fg(INDIGO))
                } else {
                    Span::styled("[wt]   ", Style::default().fg(ACCENT))
                };
                let dirty = if wt.dirty_count > 0 {
                    Span::styled(format!(" ●{} ", wt.dirty_count), Style::default().fg(AMBER))
                } else {
                    Span::styled(" clean", Style::default().fg(GREEN))
                };
                ListItem::new(Line::from(vec![
                    badge,
                    Span::styled(
                        format!("{} ", wt.branch),
                        Style::default()
                            .fg(Color::White)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(wt.commit.clone(), Style::default().fg(MUTED)),
                    dirty,
                ]))
            }
            SourceItem::RemotePr(pr) => {
                let (mode_txt, mode_col) = match pr.mode {
                    PrMode::FastSync => ("⚡sync", GREEN),
                    PrMode::FullBuild => ("🐳full", AMBER),
                };
                ListItem::new(Line::from(vec![
                    Span::styled(format!("[PR#{}] ", pr.number), Style::default().fg(INDIGO)),
                    Span::styled(format!("{mode_txt} "), Style::default().fg(mode_col)),
                    Span::styled(pr.title.clone(), Style::default().fg(Color::White)),
                ]))
            }
        })
        .collect();

    let pr_suffix = if let Some(err) = &app.pr_error {
        format!(" (gh: {})", err.lines().next().unwrap_or("unavailable"))
    } else {
        format!(" ({} local · {} PRs)", app.worktrees.len(), app.prs.len())
    };
    let left_block = Block::default()
        .title(format!(" Worktrees & Remote PRs{pr_suffix} "))
        .title_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT));

    let mut state = ListState::default();
    if !sources.is_empty() {
        state.select(Some(app.source_idx));
    }
    let list = List::new(list_items)
        .block(left_block)
        .highlight_style(Style::default().bg(SURFACE).add_modifier(Modifier::BOLD))
        .highlight_symbol("▸ ");
    frame.render_stateful_widget(list, panes[0], &mut state);

    // Detail card on the right
    let right_block = Block::default()
        .title(" Selection Details & Actions ")
        .title_style(Style::default().fg(INDIGO).add_modifier(Modifier::BOLD))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER));

    let detail_lines = match app.selected_source() {
        Some(SourceItem::Local(wt)) => vec![
            Line::from(vec![
                Span::styled("Type:    ", Style::default().fg(MUTED)),
                Span::styled(
                    if wt.is_main {
                        "Main Repository Worktree"
                    } else {
                        "Linked Git Worktree"
                    },
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled("Branch:  ", Style::default().fg(MUTED)),
                Span::styled(
                    wt.branch,
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled("Commit:  ", Style::default().fg(MUTED)),
                Span::styled(wt.commit, Style::default().fg(INDIGO)),
                Span::raw("  "),
                Span::styled(wt.relative_time, Style::default().fg(MUTED)),
            ]),
            Line::from(vec![
                Span::styled("Message: ", Style::default().fg(MUTED)),
                Span::styled(wt.subject, Style::default().fg(Color::White)),
            ]),
            Line::from(vec![
                Span::styled("Path:    ", Style::default().fg(MUTED)),
                Span::styled(wt.path, Style::default().fg(MUTED)),
            ]),
            Line::from(vec![
                Span::styled("Status:  ", Style::default().fg(MUTED)),
                if wt.dirty_count > 0 {
                    Span::styled(
                        format!("{} uncommitted change(s)", wt.dirty_count),
                        Style::default().fg(AMBER),
                    )
                } else {
                    Span::styled("Clean working tree", Style::default().fg(GREEN))
                },
            ]),
            Line::raw(""),
            Line::styled(
                "── Fast Iteration Actions ──────────────────",
                Style::default().fg(BORDER),
            ),
            action_line(
                "s",
                "Fast Sync VM",
                "incremental cargo build + usr-overlay (~5–20s)",
                GREEN,
            ),
            action_line(
                "p",
                "Local UI Preview",
                "launch shell component or settings page (~2s)",
                ACCENT,
            ),
            action_line(
                "b",
                "Full VM Build",
                "rebuild container image + bcvk disk",
                AMBER,
            ),
            action_line("v", "Open VM Console", "launch virt-manager window", INDIGO),
            action_line("r", "Refresh", "reload worktrees, PRs, and VMs", MUTED),
        ],
        Some(SourceItem::RemotePr(pr)) => {
            let (mode_label, mode_col) = match pr.mode {
                PrMode::FastSync => ("⚡ Fast Sync (workspace/overlay only)", GREEN),
                PrMode::FullBuild => ("🐳 Full Build (OS/compositor changed)", AMBER),
            };
            let mut lines = vec![
                Line::from(vec![
                    Span::styled("PR:      ", Style::default().fg(MUTED)),
                    Span::styled(
                        format!("#{} {}", pr.number, pr.title),
                        Style::default()
                            .fg(Color::White)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("Branch:  ", Style::default().fg(MUTED)),
                    Span::styled(pr.head_ref, Style::default().fg(ACCENT)),
                    Span::styled(
                        format!("  by @{} · {}", pr.author, pr.updated_at),
                        Style::default().fg(MUTED),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("Mode:    ", Style::default().fg(MUTED)),
                    Span::styled(
                        mode_label,
                        Style::default().fg(mode_col).add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(vec![
                    Span::styled("Files:   ", Style::default().fg(MUTED)),
                    Span::styled(
                        format!("{} changed file(s)", pr.files.len()),
                        Style::default().fg(Color::White),
                    ),
                ]),
            ];
            for f in pr.files.iter().take(4) {
                lines.push(Line::styled(format!("  • {f}"), Style::default().fg(MUTED)));
            }
            if pr.files.len() > 4 {
                lines.push(Line::styled(
                    format!("  … and {} more", pr.files.len() - 4),
                    Style::default().fg(MUTED),
                ));
            }
            lines.push(Line::raw(""));
            lines.push(Line::styled(
                "── PR Actions ──────────────────────────────",
                Style::default().fg(BORDER),
            ));
            lines.push(action_line(
                "Enter",
                "Auto Test PR",
                "fetch into managed worktree & auto sync/build",
                GREEN,
            ));
            lines.push(action_line(
                "s",
                "Force Fast Sync",
                "overlay PR workspace onto PR VM",
                ACCENT,
            ));
            lines.push(action_line(
                "b",
                "Force Full Build",
                "full container + bcvk build for PR",
                AMBER,
            ));
            lines
        }
        None => vec![
            Line::raw(""),
            Line::styled(
                "No worktrees or PRs found yet. Press [r] to refresh.",
                Style::default().fg(MUTED),
            ),
        ],
    };

    frame.render_widget(
        Paragraph::new(detail_lines)
            .block(right_block)
            .wrap(Wrap { trim: false }),
        panes[1],
    );
}

fn action_line(key: &str, name: &str, desc: &str, color: Color) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!(" [{key}] "),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{name:<18}"),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(desc.to_owned(), Style::default().fg(MUTED)),
    ])
}

fn draw_vms(frame: &mut Frame, app: &App, area: Rect) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(6),
            Constraint::Length(3),
            Constraint::Length(2),
        ])
        .split(area);

    let header = Row::new(vec![
        "STATE",
        "NAME",
        "PORT",
        "SIZE",
        "BASE REVISION",
        "LIVE OVERLAY",
    ])
    .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
    .height(1);

    let rows: Vec<Row> = app
        .vms
        .iter()
        .map(|vm| {
            let (dot, st_color) = match vm.state.as_str() {
                "running" => ("● running", GREEN),
                "shut off" => ("○ shut off", MUTED),
                "orphan" => ("▲ orphan", RED),
                other => (other, AMBER),
            };
            let overlay = if vm.overlay.is_empty() {
                "—".to_owned()
            } else {
                vm.overlay.clone()
            };
            let port = if vm.port.is_empty() {
                "—".to_owned()
            } else {
                vm.port.clone()
            };
            Row::new(vec![
                Cell::from(dot).style(Style::default().fg(st_color)),
                Cell::from(vm.name.clone()).style(
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Cell::from(port).style(Style::default().fg(INDIGO)),
                Cell::from(vm.size_human.clone()).style(Style::default().fg(AMBER)),
                Cell::from(vm.revision.clone()).style(Style::default().fg(MUTED)),
                Cell::from(overlay).style(Style::default().fg(GREEN)),
            ])
        })
        .collect();

    let title = if let Some(err) = &app.vm_error {
        format!(
            " VMs & Disks (error: {}) ",
            err.lines().next().unwrap_or("failed")
        )
    } else {
        format!(" VMs & Disks ({} total) ", app.vms.len())
    };
    let table = Table::new(
        rows,
        [
            Constraint::Length(12),
            Constraint::Length(19),
            Constraint::Length(6),
            Constraint::Length(8),
            Constraint::Percentage(34),
            Constraint::Percentage(26),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .title(title)
            .title_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(ACCENT)),
    )
    .row_highlight_style(Style::default().bg(SURFACE).add_modifier(Modifier::BOLD))
    .highlight_symbol("▸ ");

    let mut state = TableState::default();
    if !app.vms.is_empty() {
        state.select(Some(app.vm_idx));
    }
    frame.render_stateful_widget(table, layout[0], &mut state);

    // Disk usage gauge (scale against 60 GiB soft budget)
    let total = app.total_vm_bytes();
    let budget: u64 = 60 * 1024 * 1024 * 1024;
    let ratio = (total as f64 / budget as f64).clamp(0.0, 1.0);
    let gauge_color = if ratio > 0.8 {
        RED
    } else if ratio > 0.55 {
        AMBER
    } else {
        GREEN
    };
    let gauge = Gauge::default()
        .block(
            Block::default()
                .title(" VM Disk Footprint ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(BORDER)),
        )
        .gauge_style(Style::default().fg(gauge_color).bg(SURFACE))
        .ratio(ratio)
        .label(format!(
            "{} used across {} VM(s) (soft budget: 60 GiB)",
            format_bytes(total),
            app.vms.len()
        ));
    frame.render_widget(gauge, layout[1]);

    let actions = Line::from(vec![
        Span::styled(
            " [Enter/v] ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::raw("Show  "),
        Span::styled(
            "[u] ",
            Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
        ),
        Span::raw("Start  "),
        Span::styled(
            "[x] ",
            Style::default().fg(AMBER).add_modifier(Modifier::BOLD),
        ),
        Span::raw("Stop  "),
        Span::styled(
            "[R] ",
            Style::default().fg(INDIGO).add_modifier(Modifier::BOLD),
        ),
        Span::raw("Reset  "),
        Span::styled(
            "[t] ",
            Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
        ),
        Span::raw("Test  "),
        Span::styled(
            "[c] ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::raw("Screenshot  "),
        Span::styled(
            "[d] ",
            Style::default().fg(RED).add_modifier(Modifier::BOLD),
        ),
        Span::raw("Delete  "),
        Span::styled(
            "[P] ",
            Style::default().fg(RED).add_modifier(Modifier::BOLD),
        ),
        Span::raw("Prune Stale  "),
        Span::styled(
            "[B] ",
            Style::default().fg(INDIGO).add_modifier(Modifier::BOLD),
        ),
        Span::raw("Bootstrap  "),
        Span::styled(
            "[S] ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::raw("SSH"),
    ]);
    frame.render_widget(Paragraph::new(actions), layout[2]);
}

fn draw_build(frame: &mut Frame, app: &App, area: Rect) {
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(54), Constraint::Percentage(46)])
        .split(area);

    let left_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(4)])
        .split(panes[0]);

    let items: Vec<ListItem> = BUILD_ACTIONS
        .iter()
        .map(|a| {
            let badge_col = match a.badge {
                "sudo" => AMBER,
                "cloud" => INDIGO,
                "toolbox" => ACCENT,
                _ => GREEN,
            };
            let cat_col = match a.category {
                "Disk & Installer" => AMBER,
                "Container & Toolbox" => INDIGO,
                _ => GREEN,
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("[{:^7}] ", a.badge), Style::default().fg(badge_col)),
                Span::styled(
                    a.title,
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("  · {}", a.category), Style::default().fg(cat_col)),
            ]))
        })
        .collect();

    let mut state = ListState::default();
    state.select(Some(app.build_idx));
    let list = List::new(items)
        .block(
            Block::default()
                .title(" Build, Disk & Check Actions ([Enter] run) ")
                .title_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(ACCENT)),
        )
        .highlight_style(Style::default().bg(SURFACE).add_modifier(Modifier::BOLD))
        .highlight_symbol("▸ ");
    frame.render_stateful_widget(list, left_rows[0], &mut state);

    let desc_lines = match app.selected_build_action() {
        Some(a) => vec![
            Line::from(vec![
                Span::styled(
                    format!("{} ", a.title),
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    if a.interactive {
                        "(interactive TTY — suspends TUI)"
                    } else {
                        "(background — streams to Live Log)"
                    },
                    Style::default().fg(MUTED),
                ),
            ]),
            Line::styled(a.desc, Style::default().fg(Color::White)),
        ],
        None => vec![Line::styled(
            "Select an action.",
            Style::default().fg(MUTED),
        )],
    };
    frame.render_widget(
        Paragraph::new(desc_lines)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(BORDER)),
            )
            .wrap(Wrap { trim: false }),
        left_rows[1],
    );

    // Right side: local disk artifacts (top) + recent GH Actions runs (bottom)
    let right_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(46), Constraint::Percentage(54)])
        .split(panes[1]);

    let art_header = Row::new(vec!["TYPE", "FILE", "SIZE", "MODIFIED"])
        .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));
    let art_rows: Vec<Row> = if app.artifacts.is_empty() {
        vec![Row::new(vec![
            Cell::from("—"),
            Cell::from("No local ISO/QCOW2/RAW artifacts yet").style(Style::default().fg(MUTED)),
            Cell::from("—"),
            Cell::from("—"),
        ])]
    } else {
        app.artifacts
            .iter()
            .map(|art| {
                Row::new(vec![
                    Cell::from(art.kind)
                        .style(Style::default().fg(AMBER).add_modifier(Modifier::BOLD)),
                    Cell::from(art.rel_path.clone()).style(Style::default().fg(Color::White)),
                    Cell::from(art.size_human.clone()).style(Style::default().fg(GREEN)),
                    Cell::from(art.modified.clone()).style(Style::default().fg(MUTED)),
                ])
            })
            .collect()
    };
    let art_title = format!(
        " Local Disk Artifacts ({}) — [I] ISO [Q] QCOW2 [D] Clean ",
        format_bytes(app.total_artifact_bytes())
    );
    frame.render_widget(
        Table::new(
            art_rows,
            [
                Constraint::Length(6),
                Constraint::Min(18),
                Constraint::Length(9),
                Constraint::Length(16),
            ],
        )
        .header(art_header)
        .block(
            Block::default()
                .title(art_title)
                .title_style(Style::default().fg(INDIGO).add_modifier(Modifier::BOLD))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(BORDER)),
        ),
        right_rows[0],
    );

    let ci_items: Vec<ListItem> = if let Some(err) = &app.ci_error {
        vec![ListItem::new(Line::styled(
            format!("gh: {}", err.lines().next().unwrap_or("unavailable")),
            Style::default().fg(AMBER),
        ))]
    } else if app.ci_runs.is_empty() {
        vec![ListItem::new(Line::styled(
            "No recent GitHub Actions runs found.",
            Style::default().fg(MUTED),
        ))]
    } else {
        app.ci_runs
            .iter()
            .map(|run| {
                let (sym, col) = match (run.status.as_str(), run.conclusion.as_str()) {
                    ("completed", "success") => ("✓", GREEN),
                    ("completed", "failure") => ("✗", RED),
                    ("completed", "cancelled") => ("⊘", MUTED),
                    ("in_progress" | "queued", _) => ("●", AMBER),
                    _ => ("○", MUTED),
                };
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{sym} "), Style::default().fg(col)),
                    Span::styled(
                        format!("{} ", run.workflow_name),
                        Style::default().fg(Color::White),
                    ),
                    Span::styled(format!("[{}] ", run.branch), Style::default().fg(INDIGO)),
                    Span::styled(run.title.clone(), Style::default().fg(MUTED)),
                ]))
            })
            .collect()
    };
    frame.render_widget(
        List::new(ci_items).block(
            Block::default()
                .title(" Recent GitHub Actions Runs ([r] refresh) ")
                .title_style(Style::default().fg(INDIGO).add_modifier(Modifier::BOLD))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(BORDER)),
        ),
        right_rows[1],
    );
}

fn draw_preview(frame: &mut Frame, app: &App, area: Rect) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(4)])
        .split(area);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(23),
            Constraint::Percentage(54),
            Constraint::Percentage(23),
        ])
        .split(rows[0]);

    // Worktree column
    let wt_active = app.preview_col == PreviewColumn::Worktree;
    let wt_items: Vec<ListItem> = app
        .worktrees
        .iter()
        .map(|wt| {
            let tag = if wt.is_main { "main" } else { "wt" };
            ListItem::new(Line::from(vec![
                Span::styled(format!("[{tag}] "), Style::default().fg(INDIGO)),
                Span::styled(wt.branch.clone(), Style::default().fg(Color::White)),
            ]))
        })
        .collect();
    let mut wt_state = ListState::default();
    if !wt_items.is_empty() {
        wt_state.select(Some(app.preview_wt_idx));
    }
    frame.render_stateful_widget(
        List::new(wt_items)
            .block(
                Block::default()
                    .title(" Worktree ")
                    .title_style(
                        Style::default()
                            .fg(if wt_active { ACCENT } else { MUTED })
                            .add_modifier(Modifier::BOLD),
                    )
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(if wt_active { ACCENT } else { BORDER })),
            )
            .highlight_style(Style::default().bg(SURFACE).add_modifier(Modifier::BOLD))
            .highlight_symbol("▸ "),
        cols[0],
        &mut wt_state,
    );

    // Component & Settings target column
    let target_active = app.preview_col == PreviewColumn::Page;
    let targets = app.filtered_targets();
    let target_items: Vec<ListItem> = targets
        .iter()
        .map(|t| {
            let (badge, badge_col) = match t.kind {
                PreviewKind::Shell => ("[nested] ", GREEN),
                PreviewKind::Settings if app.preview_nested_settings => ("[nested] ", INDIGO),
                PreviewKind::Settings => ("[window] ", ACCENT),
            };
            ListItem::new(Line::from(vec![
                Span::styled(badge, Style::default().fg(badge_col)),
                Span::styled(
                    format!("{:<17} ", t.label),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(t.desc, Style::default().fg(MUTED)),
            ]))
        })
        .collect();
    let mut target_state = ListState::default();
    if !target_items.is_empty() {
        target_state.select(Some(app.preview_page_idx));
    }
    let target_title = if app.preview_filtering {
        format!(" Shell & Settings Targets (/{}█) ", app.preview_filter)
    } else if !app.preview_filter.is_empty() {
        format!(
            " Shell & Settings Targets (filter: {}) ",
            app.preview_filter
        )
    } else {
        " Shell & Settings Targets (/ to filter) ".to_owned()
    };
    frame.render_stateful_widget(
        List::new(target_items)
            .block(
                Block::default()
                    .title(target_title)
                    .title_style(
                        Style::default()
                            .fg(if target_active { ACCENT } else { MUTED })
                            .add_modifier(Modifier::BOLD),
                    )
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(if target_active { ACCENT } else { BORDER })),
            )
            .highlight_style(Style::default().bg(SURFACE).add_modifier(Modifier::BOLD))
            .highlight_symbol("▸ "),
        cols[1],
        &mut target_state,
    );

    // Locale column
    let loc_active = app.preview_col == PreviewColumn::Locale;
    let loc_items: Vec<ListItem> = LOCALE_PRESETS
        .iter()
        .map(|(code, label)| {
            let tag = if code.is_empty() { "default" } else { code };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{label} "), Style::default().fg(Color::White)),
                Span::styled(format!("({tag})"), Style::default().fg(MUTED)),
            ]))
        })
        .collect();
    let mut loc_state = ListState::default();
    loc_state.select(Some(app.preview_locale_idx));
    frame.render_stateful_widget(
        List::new(loc_items)
            .block(
                Block::default()
                    .title(" Locale ")
                    .title_style(
                        Style::default()
                            .fg(if loc_active { ACCENT } else { MUTED })
                            .add_modifier(Modifier::BOLD),
                    )
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(if loc_active { ACCENT } else { BORDER })),
            )
            .highlight_style(Style::default().bg(SURFACE).add_modifier(Modifier::BOLD))
            .highlight_symbol("▸ "),
        cols[2],
        &mut loc_state,
    );

    // Bottom bar: Live nested controls while running, or target details when idle.
    let (info_title, info_border, info_lines) = if app.is_nested_preview_running() {
        (
            " Live Nested Preview Controls (active cosmic-comp window) ",
            GREEN,
            vec![
                Line::from(vec![
                    Span::styled(
                        " [H] ",
                        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw("Toggle Hub   "),
                    Span::styled(
                        "[A] ",
                        Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw("Toggle Launcher   "),
                    Span::styled(
                        "[M] ",
                        Style::default().fg(AMBER).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw("Quick Menu   "),
                    Span::styled(
                        "[S] ",
                        Style::default().fg(INDIGO).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw("Open Settings   "),
                    Span::styled(
                        "[K] ",
                        Style::default().fg(RED).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw("Lock   "),
                    Span::styled(
                        "[D] ",
                        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw("Display #"),
                ]),
                Line::styled(
                    " Close the nested cosmic-comp window (or press Ctrl+C) to stop the preview cleanly.",
                    Style::default().fg(MUTED),
                ),
            ],
        )
    } else {
        let target = app.selected_preview_target();
        let mode_line = match target.kind {
            PreviewKind::Shell => Line::from(vec![
                Span::styled(
                    format!(" {} ", target.label),
                    Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
                ),
                Span::styled("· ", Style::default().fg(BORDER)),
                Span::styled(target.desc, Style::default().fg(Color::White)),
                Span::styled(
                    "  (nested cosmic-comp + wallpaper)",
                    Style::default().fg(MUTED),
                ),
            ]),
            PreviewKind::Settings => {
                let nested_tag = if app.preview_nested_settings {
                    ("ON — nested cosmic-comp (blur + title bars)", INDIGO)
                } else {
                    ("OFF — direct host window (~2s)", ACCENT)
                };
                Line::from(vec![
                    Span::styled(
                        format!(" settings:{} ", target.id),
                        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled("· ", Style::default().fg(BORDER)),
                    Span::styled(target.desc, Style::default().fg(Color::White)),
                    Span::styled("  · [n] Nested: ", Style::default().fg(MUTED)),
                    Span::styled(nested_tag.0, Style::default().fg(nested_tag.1)),
                ])
            }
        };
        let hint_line = Line::from(vec![
            Span::styled(
                " [Enter] ",
                Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
            ),
            Span::styled("Launch Preview   ", Style::default().fg(Color::White)),
            Span::styled(
                "[n] ",
                Style::default().fg(INDIGO).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "Toggle nested mode for Settings   ",
                Style::default().fg(MUTED),
            ),
            Span::styled(
                "Live controls ([H] Hub [A] Launcher [M] Quick Menu [S] Settings) unlock while nested preview runs.",
                Style::default().fg(MUTED),
            ),
        ]);
        (" Preview Details ", BORDER, vec![mode_line, hint_line])
    };

    frame.render_widget(
        Paragraph::new(info_lines).block(
            Block::default()
                .title(info_title)
                .title_style(
                    Style::default()
                        .fg(info_border)
                        .add_modifier(Modifier::BOLD),
                )
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(info_border)),
        ),
        rows[1],
    );
}

fn draw_logs(frame: &mut Frame, app: &App, area: Rect) {
    let inner_height = area.height.saturating_sub(2) as usize;
    let total = app.logs.len();
    let end = total.saturating_sub(app.log_scroll);
    let start = end.saturating_sub(inner_height);

    let lines: Vec<Line> = app
        .logs
        .iter()
        .skip(start)
        .take(end.saturating_sub(start))
        .map(|entry| {
            let style = if entry.is_err {
                Style::default().fg(AMBER)
            } else if entry.text.starts_with("$ ") {
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Rgb(203, 213, 225))
            };
            Line::styled(entry.text.clone(), style)
        })
        .collect();

    let scroll_tag = if app.log_scroll > 0 {
        format!(" [scroll -{}] ", app.log_scroll)
    } else {
        String::new()
    };
    let expand_tag = if app.log_expanded {
        "expanded"
    } else {
        "compact"
    };
    let block = Block::default()
        .title(format!(
            " Live Log ({expand_tag} · [L] toggle · PgUp/PgDn scroll){scroll_tag} "
        ))
        .title_style(Style::default().fg(MUTED))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER));

    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let hint = match app.tab {
        Tab::Sources => {
            " [1-4/Tab] Switch  [↑/↓ j/k] Select  [s] Sync VM  [p] Preview  [b] Full Build  [v] Show  [r] Refresh  [?] Help  [q] Quit "
        }
        Tab::Build => {
            " [1-4/Tab] Switch  [↑/↓ j/k] Select  [Enter] Run Action  [I] Boot ISO  [Q] Boot QCOW2  [D] Clean Artifacts  [r] Refresh  [?] Help "
        }
        Tab::Vms => {
            " [1-4/Tab] Switch  [↑/↓ j/k] Select  [v] Show  [S] SSH  [u] Start  [x] Stop  [t] Test  [d] Del  [P] Prune  [?] Help  [q] Quit "
        }
        Tab::Preview => {
            if app.is_nested_preview_running() {
                " [H] Hub  [A] Launcher  [M] Quick Menu  [S] Settings  [K] Lock  [D] Display #  [Ctrl+C] Stop Preview  [?] Help "
            } else {
                " [←/→ h/l] Column  [↑/↓ j/k] Select  [/] Filter  [n] Nested Settings  [Enter] Launch Preview  [1-4/Tab] Switch  [?] Help "
            }
        }
    };
    frame.render_widget(
        Paragraph::new(Line::styled(
            hint,
            Style::default().fg(Color::Rgb(226, 232, 240)).bg(SURFACE),
        )),
        area,
    );
}

fn centered_rect(percent_x: u16, height: u16, r: Rect) -> Rect {
    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Fill(1),
            Constraint::Length(height.min(r.height.saturating_sub(2))),
            Constraint::Fill(1),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(v[1])[1]
}

fn draw_confirm_modal(frame: &mut Frame, action: &ConfirmAction, area: Rect) {
    let popup = centered_rect(58, 9, area);
    frame.render_widget(Clear, popup);

    let (title, body) = match action {
        ConfirmAction::DeleteVm(name) => (
            " Confirm Delete VM ",
            vec![
                Line::raw(""),
                Line::from(vec![
                    Span::raw("Permanently delete VM and disk for "),
                    Span::styled(
                        name.clone(),
                        Style::default().fg(RED).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw("?"),
                ]),
                Line::raw(""),
                Line::styled(
                    " [y / Enter] Confirm Delete    [n / Esc] Cancel ",
                    Style::default().fg(AMBER),
                ),
            ],
        ),
        ConfirmAction::PruneStale { all } => (
            " Confirm Prune VMs ",
            vec![
                Line::raw(""),
                Line::styled(
                    if *all {
                        "Remove ALL shut-off Bluecosm VMs, orphans, and PR worktrees?"
                    } else {
                        "Remove shut-off non-default VMs, orphans, and PR worktrees?"
                    },
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Line::styled(
                    "Running VMs are always preserved.",
                    Style::default().fg(MUTED),
                ),
                Line::raw(""),
                Line::styled(
                    " [y / Enter] Confirm Prune     [n / Esc] Cancel ",
                    Style::default().fg(AMBER),
                ),
            ],
        ),
        ConfirmAction::CleanDiskArtifacts => (
            " Confirm Clean Disk Artifacts ",
            vec![
                Line::raw(""),
                Line::styled(
                    "Delete output/bootiso, output/qcow2, and output/raw?",
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Line::styled(
                    "Test VMs under output/vm* are NOT affected.",
                    Style::default().fg(MUTED),
                ),
                Line::raw(""),
                Line::styled(
                    " [y / Enter] Confirm Delete    [n / Esc] Cancel ",
                    Style::default().fg(AMBER),
                ),
            ],
        ),
    };

    let block = Block::default()
        .title(title)
        .title_style(Style::default().fg(RED).add_modifier(Modifier::BOLD))
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .border_style(Style::default().fg(RED));
    frame.render_widget(
        Paragraph::new(body)
            .block(block)
            .alignment(ratatui::layout::Alignment::Center),
        popup,
    );
}

fn draw_page_picker_modal(
    frame: &mut Frame,
    filter: &str,
    selected: usize,
    nested_settings: bool,
    area: Rect,
) {
    let popup = centered_rect(66, 18, area);
    frame.render_widget(Clear, popup);

    let targets = filtered_targets_for(filter);
    let items: Vec<ListItem> = targets
        .iter()
        .map(|t| {
            let (badge, badge_col) = match t.kind {
                PreviewKind::Shell => ("[nested] ", GREEN),
                PreviewKind::Settings if nested_settings => ("[nested] ", INDIGO),
                PreviewKind::Settings => ("[window] ", ACCENT),
            };
            ListItem::new(Line::from(vec![
                Span::styled(badge, Style::default().fg(badge_col)),
                Span::styled(
                    format!("{:<18}", t.label),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(t.desc, Style::default().fg(MUTED)),
            ]))
        })
        .collect();
    let mut state = ListState::default();
    if !items.is_empty() {
        state.select(Some(selected.min(items.len() - 1)));
    }
    let list = List::new(items)
        .block(
            Block::default()
                .title(format!(
                    " Launch Shell or Settings Preview (filter: {filter}█) "
                ))
                .title_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
                .borders(Borders::ALL)
                .border_type(BorderType::Double)
                .border_style(Style::default().fg(ACCENT)),
        )
        .highlight_style(Style::default().bg(SURFACE).add_modifier(Modifier::BOLD))
        .highlight_symbol("▸ ");
    frame.render_stateful_widget(list, popup, &mut state);
}

fn draw_help_modal(frame: &mut Frame, area: Rect) {
    let popup = centered_rect(72, 23, area);
    frame.render_widget(Clear, popup);

    let lines = vec![
        Line::styled(
            "Global",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Line::raw("  1 / 2 / 3 / 4 or Tab  Switch tabs (Sources, Build & Artifacts, VMs, Preview)"),
        Line::raw("  ↑/↓ or j/k            Move selection"),
        Line::raw("  L / PgUp / PgDn       Toggle / scroll live log drawer"),
        Line::raw("  r                     Refresh worktrees, PRs, VMs, artifacts & CI runs"),
        Line::raw("  Ctrl+C / q            Cancel active background task / Quit"),
        Line::raw(""),
        Line::styled(
            "Build & Artifacts",
            Style::default().fg(AMBER).add_modifier(Modifier::BOLD),
        ),
        Line::raw("  Enter                 Run selected action (suspends TUI for sudo/TTY)"),
        Line::raw("  I / Q / D             Boot ISO / Boot QCOW2 / Clean output disk artifacts"),
        Line::raw(""),
        Line::styled(
            "Sources & VMs",
            Style::default().fg(INDIGO).add_modifier(Modifier::BOLD),
        ),
        Line::raw("  s / p / b             Fast Sync VM / Quick Preview Picker / Full Build"),
        Line::raw("  v / Enter / S         Open VM window (or PR) / Interactive root SSH shell"),
        Line::raw(
            "  u / x / R / t / c     Start / Stop (waits until off) / Reset / Test / Screenshot",
        ),
        Line::raw("  d / P / B             Delete VM / Prune stale VMs / Bootstrap from GHCR"),
        Line::raw(""),
        Line::styled(
            "Preview Studio (Tab 4)",
            Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
        ),
        Line::raw(
            "  Enter / / / n         Launch target / Filter / Toggle nested mode for Settings",
        ),
        Line::raw(
            "  H / A / M / S / K / D Live triggers in nested preview: Hub/Launcher/Menu/Settings/Lock/Disp#",
        ),
    ];
    let block = Block::default()
        .title(" Keybindings (Esc or ? to close) ")
        .title_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .border_style(Style::default().fg(ACCENT));
    frame.render_widget(Paragraph::new(lines).block(block), popup);
}
