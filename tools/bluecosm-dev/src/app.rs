use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::data::{
    BUILD_ACTIONS, BuildAction, CiRun, DiskArtifact, LOCALE_PRESETS, PreviewKind, PreviewTarget,
    PullRequest, SHELL_TARGETS, SourceItem, VmEntry, Worktree, all_preview_targets,
};

const MAX_LOG_LINES: usize = 500;
const BANNER_TTL: Duration = Duration::from_secs(6);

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
    pub is_nested_preview: bool,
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
    pub vm_generation: u64,

    // Preview Studio
    pub preview_col: PreviewColumn,
    pub preview_wt_idx: usize,
    pub preview_page_idx: usize,
    pub preview_locale_idx: usize,
    pub preview_filter: String,
    pub preview_filtering: bool,
    pub preview_nested_settings: bool,

    // Logs & tasks
    pub logs: VecDeque<LogEntry>,
    pub log_expanded: bool,
    pub log_scroll: usize,
    pub active_task: Option<TaskState>,
    pub pending_interactive: Option<InteractiveCmd>,
    pub status_banner: Option<(bool, String, Instant)>,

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
            vm_generation: 0,
            preview_col: PreviewColumn::Page,
            preview_wt_idx: 0,
            preview_page_idx: 0,
            preview_locale_idx: 0,
            preview_filter: String::new(),
            preview_filtering: false,
            preview_nested_settings: false,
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

    pub fn filtered_targets(&self) -> Vec<PreviewTarget> {
        filtered_targets_for(&self.preview_filter)
    }

    pub fn selected_preview_worktree(&self) -> Option<&Worktree> {
        self.worktrees.get(self.preview_wt_idx)
    }

    pub fn selected_preview_target(&self) -> PreviewTarget {
        let targets = self.filtered_targets();
        targets
            .get(self.preview_page_idx)
            .copied()
            .unwrap_or(SHELL_TARGETS[0])
    }

    pub fn selected_preview_locale(&self) -> (&'static str, &'static str) {
        LOCALE_PRESETS
            .get(self.preview_locale_idx)
            .copied()
            .unwrap_or(LOCALE_PRESETS[0])
    }

    pub fn is_nested_preview_running(&self) -> bool {
        self.active_task
            .as_ref()
            .is_some_and(|t| t.is_nested_preview)
    }

    pub fn set_banner(&mut self, ok: bool, msg: String) {
        self.status_banner = Some((ok, msg, Instant::now()));
    }

    pub fn expire_banner(&mut self) {
        if let Some((_, _, at)) = &self.status_banner
            && at.elapsed() >= BANNER_TTL
        {
            self.status_banner = None;
        }
    }

    /// Advance the VM generation before starting a full VM refresh or applying a poll update.
    pub fn next_vm_generation(&mut self) -> u64 {
        self.vm_generation = self.vm_generation.wrapping_add(1);
        self.vm_generation
    }

    /// Apply a full VM metadata snapshot only if no newer poll or refresh has superseded it.
    pub fn apply_vms_loaded(&mut self, generation: u64, res: Result<Vec<VmEntry>, String>) {
        if generation < self.vm_generation {
            return;
        }
        match res {
            Ok(vms) => {
                self.vm_error = None;
                self.vms = vms;
                self.clamp_selections();
            }
            Err(err) => {
                self.vm_error = Some(err);
            }
        }
    }

    /// Reconcile a fast `virsh list --all` poll against known VMs.
    /// Returns `(needs_full_refresh, transition_messages)`.
    pub fn apply_polled_vm_states(&mut self, polled: &[(String, String)]) -> (bool, Vec<String>) {
        let polled_map: HashMap<&str, &str> = polled
            .iter()
            .map(|(n, s)| (n.as_str(), s.as_str()))
            .collect();
        let mut transitions = Vec::new();
        let mut needs_full_refresh = false;

        for vm in &mut self.vms {
            if let Some(&new_state) = polled_map.get(vm.name.as_str()) {
                if vm.state != new_state {
                    transitions.push(format!(
                        "VM '{}' state changed: {} → {}",
                        vm.name, vm.state, new_state
                    ));
                    vm.state = new_state.to_owned();
                    if new_state != "running" {
                        vm.overlay.clear();
                    }
                    needs_full_refresh = true;
                }
            } else if vm.state != "orphan" {
                transitions.push(format!(
                    "VM '{}' removed from libvirt (was {})",
                    vm.name, vm.state
                ));
                needs_full_refresh = true;
            }
        }

        // Detect newly defined libvirt domains not yet in `self.vms`.
        for (name, _) in polled {
            if !self.vms.iter().any(|vm| vm.name == *name) {
                needs_full_refresh = true;
                break;
            }
        }

        if needs_full_refresh {
            self.next_vm_generation();
        }

        (needs_full_refresh, transitions)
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

        let target_len = self.filtered_targets().len();
        if target_len == 0 {
            self.preview_page_idx = 0;
        } else if self.preview_page_idx >= target_len {
            self.preview_page_idx = target_len - 1;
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
                    let len = self.filtered_targets().len();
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

pub fn filtered_targets_for(filter: &str) -> Vec<PreviewTarget> {
    let all = all_preview_targets();
    let q = filter.trim().to_ascii_lowercase();
    if q.is_empty() {
        return all;
    }
    all.into_iter()
        .filter(|t| {
            let kind_tag = match t.kind {
                PreviewKind::Shell => "shell nested",
                PreviewKind::Settings => "settings window page",
            };
            t.id.to_ascii_lowercase().contains(&q)
                || t.label.to_ascii_lowercase().contains(&q)
                || t.desc.to_ascii_lowercase().contains(&q)
                || kind_tag.contains(&q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::PREVIEW_PAGES;

    #[test]
    fn filters_preview_targets_case_insensitively() {
        let hits = filtered_targets_for("WALL");
        assert!(hits.iter().any(|t| t.id == "wallpaper"));

        let launch_hits = filtered_targets_for("LAUNCH");
        assert!(
            launch_hits
                .iter()
                .any(|t| t.kind == PreviewKind::Shell && t.id == "launcher")
        );

        let all = filtered_targets_for("");
        assert_eq!(all.len(), SHELL_TARGETS.len() + PREVIEW_PAGES.len());
    }

    #[test]
    fn detects_vm_shutoff_transition_and_clears_overlay() {
        let mut app = App::new(PathBuf::from("/tmp"));
        app.vms.push(VmEntry {
            name: "bluecosm".into(),
            state: "running".into(),
            dir: "/tmp/vm".into(),
            port: "2222".into(),
            size_bytes: 1024,
            size_human: "1K".into(),
            revision: "main abc1234".into(),
            overlay: "main abc1234 [debug]".into(),
            updated_at: "2027-01-01 20:00".into(),
        });

        let (refresh, msgs) = app.apply_polled_vm_states(&[("bluecosm".into(), "shut off".into())]);
        assert!(refresh);
        assert_eq!(msgs.len(), 1);
        assert_eq!(app.vms[0].state, "shut off");
        assert!(app.vms[0].overlay.is_empty());

        // Subsequent unchanged poll should not trigger another refresh.
        let (refresh2, msgs2) =
            app.apply_polled_vm_states(&[("bluecosm".into(), "shut off".into())]);
        assert!(!refresh2);
        assert!(msgs2.is_empty());
    }

    #[test]
    fn ignores_stale_vms_loaded_after_newer_poll() {
        let mut app = App::new(PathBuf::from("/tmp"));
        let make_vm = |state: &str| VmEntry {
            name: "bluecosm".into(),
            state: state.into(),
            dir: "/tmp/vm".into(),
            port: "2222".into(),
            size_bytes: 1024,
            size_human: "1K".into(),
            revision: "main abc1234".into(),
            overlay: String::new(),
            updated_at: "2027-01-01 20:00".into(),
        };

        let gen1 = app.next_vm_generation();
        app.apply_vms_loaded(gen1, Ok(vec![make_vm("paused")]));
        assert_eq!(app.vms[0].state, "paused");

        // Poll observes transition paused -> running and advances vm_generation.
        let (refresh, msgs) = app.apply_polled_vm_states(&[("bluecosm".into(), "running".into())]);
        assert!(refresh);
        assert_eq!(msgs.len(), 1);
        assert_eq!(app.vms[0].state, "running");

        // A stale refresh started at gen1 finishes late with "paused" and must be discarded.
        app.apply_vms_loaded(gen1, Ok(vec![make_vm("paused")]));
        assert_eq!(app.vms[0].state, "running");

        // The next poll sees no change and does not duplicate the transition log.
        let (refresh2, msgs2) =
            app.apply_polled_vm_states(&[("bluecosm".into(), "running".into())]);
        assert!(!refresh2);
        assert!(msgs2.is_empty());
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
