use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;

use crate::data::{
    BUILD_ACTIONS, BuildAction, CiRun, DiskArtifact, LOCALE_PRESETS, PREVIEW_PAGES, PullRequest,
    SourceItem, VmEntry, Worktree,
};

const MAX_LOG_LINES: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Sources,
    Build,
    Vms,
    Preview,
}

impl Tab {
    pub fn next(self) -> Self {
        match self {
            Self::Sources => Self::Build,
            Self::Build => Self::Vms,
            Self::Vms => Self::Preview,
            Self::Preview => Self::Sources,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Sources => Self::Preview,
            Self::Build => Self::Sources,
            Self::Vms => Self::Build,
            Self::Preview => Self::Vms,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewColumn {
    Worktree,
    Page,
    Locale,
}

impl PreviewColumn {
    pub fn next(self) -> Self {
        match self {
            Self::Worktree => Self::Page,
            Self::Page => Self::Locale,
            Self::Locale => Self::Worktree,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Worktree => Self::Locale,
            Self::Page => Self::Worktree,
            Self::Locale => Self::Page,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ConfirmAction {
    DeleteVm(String),
    PruneStale { all: bool },
    CleanDiskArtifacts,
}

#[derive(Debug, Clone)]
pub struct InteractiveCmd {
    pub label: String,
    pub program: String,
    pub args: Vec<String>,
    pub envs: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub enum Modal {
    None,
    Help,
    Confirm(ConfirmAction),
    PagePicker { filter: String, selected: usize },
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub is_err: bool,
    pub text: String,
}

pub struct TaskState {
    pub label: String,
    pub started: Instant,
}

pub struct App {
    pub repo: PathBuf,
    pub should_quit: bool,
    pub tab: Tab,
    pub spinner_tick: usize,

    // Sources
    pub worktrees: Vec<Worktree>,
    pub prs: Vec<PullRequest>,
    pub pr_error: Option<String>,
    pub source_idx: usize,

    // Build & Artifacts
    pub build_idx: usize,
    pub artifacts: Vec<DiskArtifact>,
    pub ci_runs: Vec<CiRun>,
    pub ci_error: Option<String>,

    // VMs
    pub vms: Vec<VmEntry>,
    pub vm_error: Option<String>,
    pub vm_idx: usize,

    // Preview Studio
    pub preview_col: PreviewColumn,
    pub preview_wt_idx: usize,
    pub preview_page_idx: usize,
    pub preview_locale_idx: usize,
    pub preview_filter: String,
    pub preview_filtering: bool,

    // Logs & tasks
    pub logs: VecDeque<LogEntry>,
    pub log_expanded: bool,
    pub log_scroll: usize,
    pub active_task: Option<TaskState>,
    pub pending_interactive: Option<InteractiveCmd>,
    pub status_banner: Option<(bool, String)>,

    // Modal
    pub modal: Modal,
}

impl App {
    pub fn new(repo: PathBuf) -> Self {
        let mut logs = VecDeque::new();
        logs.push_back(LogEntry {
            is_err: false,
            text: format!("Bluecosm Dev Workbench ready — repo: {}", repo.display()),
        });
        Self {
            repo,
            should_quit: false,
            tab: Tab::Sources,
            spinner_tick: 0,
            worktrees: Vec::new(),
            prs: Vec::new(),
            pr_error: None,
            source_idx: 0,
            build_idx: 0,
            artifacts: Vec::new(),
            ci_runs: Vec::new(),
            ci_error: None,
            vms: Vec::new(),
            vm_error: None,
            vm_idx: 0,
            preview_col: PreviewColumn::Page,
            preview_wt_idx: 0,
            preview_page_idx: 0,
            preview_locale_idx: 0,
            preview_filter: String::new(),
            preview_filtering: false,
            logs,
            log_expanded: false,
            log_scroll: 0,
            active_task: None,
            pending_interactive: None,
            status_banner: None,
            modal: Modal::None,
        }
    }

    pub fn sources(&self) -> Vec<SourceItem> {
        let mut items: Vec<SourceItem> = self
            .worktrees
            .iter()
            .cloned()
            .map(SourceItem::Local)
            .collect();
        items.extend(self.prs.iter().cloned().map(SourceItem::RemotePr));
        items
    }

    pub fn selected_source(&self) -> Option<SourceItem> {
        self.sources().into_iter().nth(self.source_idx)
    }

    pub fn selected_build_action(&self) -> Option<BuildAction> {
        BUILD_ACTIONS.get(self.build_idx).copied()
    }

    pub fn selected_vm(&self) -> Option<&VmEntry> {
        self.vms.get(self.vm_idx)
    }

    pub fn filtered_pages(&self) -> Vec<(&'static str, &'static str)> {
        filtered_pages_for(&self.preview_filter)
    }

    pub fn selected_preview_worktree(&self) -> Option<&Worktree> {
        self.worktrees.get(self.preview_wt_idx)
    }

    pub fn selected_preview_page(&self) -> (&'static str, &'static str) {
        let pages = self.filtered_pages();
        pages
            .get(self.preview_page_idx)
            .copied()
            .unwrap_or(PREVIEW_PAGES[0])
    }

    pub fn selected_preview_locale(&self) -> (&'static str, &'static str) {
        LOCALE_PRESETS
            .get(self.preview_locale_idx)
            .copied()
            .unwrap_or(LOCALE_PRESETS[0])
    }

    pub fn clamp_selections(&mut self) {
        let src_len = self.sources().len();
        if src_len == 0 {
            self.source_idx = 0;
        } else if self.source_idx >= src_len {
            self.source_idx = src_len - 1;
        }

        if self.vms.is_empty() {
            self.vm_idx = 0;
        } else if self.vm_idx >= self.vms.len() {
            self.vm_idx = self.vms.len() - 1;
        }

        if self.worktrees.is_empty() {
            self.preview_wt_idx = 0;
        } else if self.preview_wt_idx >= self.worktrees.len() {
            self.preview_wt_idx = self.worktrees.len() - 1;
        }

        let page_len = self.filtered_pages().len();
        if page_len == 0 {
            self.preview_page_idx = 0;
        } else if self.preview_page_idx >= page_len {
            self.preview_page_idx = page_len - 1;
        }
    }

    pub fn push_log(&mut self, is_err: bool, text: String) {
        if self.logs.len() >= MAX_LOG_LINES {
            self.logs.pop_front();
        }
        self.logs.push_back(LogEntry { is_err, text });
        if self.log_scroll > 0 {
            self.log_scroll = self.log_scroll.saturating_add(1);
        }
    }

    pub fn total_artifact_bytes(&self) -> u64 {
        self.artifacts.iter().map(|a| a.size_bytes).sum()
    }

    pub fn total_vm_bytes(&self) -> u64 {
        self.vms.iter().map(|v| v.size_bytes).sum()
    }

    pub fn running_vm_count(&self) -> usize {
        self.vms.iter().filter(|v| v.state == "running").count()
    }

    pub fn spinner_char(&self) -> &'static str {
        const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        FRAMES[self.spinner_tick % FRAMES.len()]
    }

    pub fn move_up(&mut self) {
        match self.tab {
            Tab::Sources => {
                self.source_idx = self.source_idx.saturating_sub(1);
            }
            Tab::Build => {
                self.build_idx = self.build_idx.saturating_sub(1);
            }
            Tab::Vms => {
                self.vm_idx = self.vm_idx.saturating_sub(1);
            }
            Tab::Preview => match self.preview_col {
                PreviewColumn::Worktree => {
                    self.preview_wt_idx = self.preview_wt_idx.saturating_sub(1);
                }
                PreviewColumn::Page => {
                    self.preview_page_idx = self.preview_page_idx.saturating_sub(1);
                }
                PreviewColumn::Locale => {
                    self.preview_locale_idx = self.preview_locale_idx.saturating_sub(1);
                }
            },
        }
    }

    pub fn move_down(&mut self) {
        match self.tab {
            Tab::Sources => {
                let len = self.sources().len();
                if self.source_idx + 1 < len {
                    self.source_idx += 1;
                }
            }
            Tab::Build => {
                if self.build_idx + 1 < BUILD_ACTIONS.len() {
                    self.build_idx += 1;
                }
            }
            Tab::Vms => {
                if self.vm_idx + 1 < self.vms.len() {
                    self.vm_idx += 1;
                }
            }
            Tab::Preview => match self.preview_col {
                PreviewColumn::Worktree => {
                    if self.preview_wt_idx + 1 < self.worktrees.len() {
                        self.preview_wt_idx += 1;
                    }
                }
                PreviewColumn::Page => {
                    let len = self.filtered_pages().len();
                    if self.preview_page_idx + 1 < len {
                        self.preview_page_idx += 1;
                    }
                }
                PreviewColumn::Locale => {
                    if self.preview_locale_idx + 1 < LOCALE_PRESETS.len() {
                        self.preview_locale_idx += 1;
                    }
                }
            },
        }
    }
}

pub fn filtered_pages_for(filter: &str) -> Vec<(&'static str, &'static str)> {
    let q = filter.trim().to_ascii_lowercase();
    if q.is_empty() {
        return PREVIEW_PAGES.to_vec();
    }
    PREVIEW_PAGES
        .iter()
        .copied()
        .filter(|(name, desc)| {
            name.to_ascii_lowercase().contains(&q) || desc.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_preview_pages_case_insensitively() {
        let hits = filtered_pages_for("WALL");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, "wallpaper");

        let all = filtered_pages_for("");
        assert_eq!(all.len(), PREVIEW_PAGES.len());
    }

    #[test]
    fn tabs_cycle_properly() {
        assert_eq!(Tab::Sources.next(), Tab::Build);
        assert_eq!(Tab::Build.next(), Tab::Vms);
        assert_eq!(Tab::Vms.next(), Tab::Preview);
        assert_eq!(Tab::Preview.next(), Tab::Sources);
        assert_eq!(Tab::Sources.prev(), Tab::Preview);
    }
}
