use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

/// A local git worktree discovered via `git worktree list --porcelain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub path: String,
    pub branch: String,
    pub commit: String,
    pub subject: String,
    pub relative_time: String,
    pub dirty_count: usize,
    pub is_main: bool,
}

/// Strategy predicted for testing a remote PR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrMode {
    FastSync,
    FullBuild,
}

/// An open GitHub pull request discovered via `gh pr list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub head_ref: String,
    pub author: String,
    pub updated_at: String,
    pub files: Vec<String>,
    pub mode: PrMode,
}

/// Combined selectable item shown in the Sources tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceItem {
    Local(Worktree),
    RemotePr(PullRequest),
}

/// A Bluecosm VM or orphaned disk directory returned by `tools/vm.sh list --json`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct VmEntry {
    pub name: String,
    pub state: String,
    pub dir: String,
    pub port: String,
    pub size_bytes: u64,
    pub size_human: String,
    pub revision: String,
    pub overlay: String,
    pub updated_at: String,
}

/// Whether a preview target runs inside nested `cosmic-comp` or as a `bluecosm-settings` page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    Shell,
    Settings,
}

/// A selectable target in the Preview Studio (shell component or settings page).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewTarget {
    pub id: &'static str,
    pub label: &'static str,
    pub desc: &'static str,
    pub kind: PreviewKind,
}

/// Interactive shell & compositor previews that run inside a nested `cosmic-comp` window.
pub const SHELL_TARGETS: &[PreviewTarget] = &[
    PreviewTarget {
        id: "desktop",
        label: "desktop",
        desc: "Full shell sandbox (Panel + Dock + wallpaper)",
        kind: PreviewKind::Shell,
    },
    PreviewTarget {
        id: "desktop-settings",
        label: "desktop+settings",
        desc: "Panel + Dock + Settings (live tweak & frosted glass)",
        kind: PreviewKind::Shell,
    },
    PreviewTarget {
        id: "panel",
        label: "panel",
        desc: "Top bar islands, workspaces & applets",
        kind: PreviewKind::Shell,
    },
    PreviewTarget {
        id: "hub",
        label: "hub",
        desc: "Panel with Hub unfolded (clock, calendar, music, shelf)",
        kind: PreviewKind::Shell,
    },
    PreviewTarget {
        id: "dock",
        label: "dock",
        desc: "Bottom dock with pinned & running apps",
        kind: PreviewKind::Shell,
    },
    PreviewTarget {
        id: "launcher",
        label: "launcher",
        desc: "App, window, file, switch & math launcher",
        kind: PreviewKind::Shell,
    },
    PreviewTarget {
        id: "quick-menu",
        label: "quick-menu",
        desc: "Standalone top-right quick settings overlay",
        kind: PreviewKind::Shell,
    },
    PreviewTarget {
        id: "quick-menu-edit",
        label: "quick-menu-edit",
        desc: "Quick settings in tile customization mode",
        kind: PreviewKind::Shell,
    },
    PreviewTarget {
        id: "lock",
        label: "lock",
        desc: "Isolated lock screen (close window to exit safely)",
        kind: PreviewKind::Shell,
    },
    PreviewTarget {
        id: "display-numbers",
        label: "display-numbers",
        desc: "Multi-monitor display number overlay",
        kind: PreviewKind::Shell,
    },
];

/// All pages supported by `bluecosm-settings`.
pub const PREVIEW_PAGES: &[(&str, &str)] = &[
    ("appearance", "Theme, colors, and style"),
    ("wallpaper", "Built-in & custom wallpapers"),
    ("panel", "Top bar layout, shape & opacity"),
    ("hub", "Hub tabs, weather & calendars"),
    ("dock", "Dock position, size & behavior"),
    ("workspaces", "Workspace layout & overview"),
    ("windows", "Title bars & window behavior"),
    ("title-bars", "Window title bar buttons & style"),
    ("displays", "Resolution, scale & arrangement"),
    ("notifications", "Notification banners & DND"),
    ("wifi", "Wi-Fi networks & passwords"),
    ("bluetooth", "Bluetooth adapters & devices"),
    ("network", "Wired & VPN networking"),
    ("sound", "Output, input & alert volume"),
    ("power", "Battery, sleep & profiles"),
    ("keyboard", "Layouts & typing settings"),
    ("shortcuts", "Keyboard shortcuts & bindings"),
    ("mouse", "Pointer speed & scrolling"),
    ("touchpad", "Gestures & tap-to-click"),
    ("tablet", "Stylus & drawing tablet"),
    ("accessibility", "Contrast, zoom & motion"),
    ("apps", "Default apps & permissions"),
    ("optional-apps", "Optional apps & VMs toggle"),
    ("time", "Clock, timezone & NTP"),
    ("language", "Display language & formats"),
    ("users", "Accounts & auto-login"),
    ("updates", "System updates & channels"),
    ("previous-version", "Rollback & boot entries"),
    ("storage", "Disk usage & drives"),
    ("about", "Device info & OS metadata"),
];

pub fn all_preview_targets() -> Vec<PreviewTarget> {
    let mut targets = Vec::with_capacity(SHELL_TARGETS.len() + PREVIEW_PAGES.len());
    targets.extend_from_slice(SHELL_TARGETS);
    for &(id, desc) in PREVIEW_PAGES {
        targets.push(PreviewTarget {
            id,
            label: id,
            desc,
            kind: PreviewKind::Settings,
        });
    }
    targets
}

/// Locale presets for rapid i18n verification in Preview Studio.
pub const LOCALE_PRESETS: &[(&str, &str)] = &[
    ("", "System default"),
    ("en_US.UTF-8", "English (US)"),
    ("de_DE.UTF-8", "Deutsch (DE)"),
    ("qps-ploc", "Pseudolocale (qps-ploc)"),
];

/// A build, disk, container, or check action shown in the Build & Artifacts tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildAction {
    pub id: &'static str,
    pub category: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub badge: &'static str,
    pub interactive: bool,
}

pub const BUILD_ACTIONS: &[BuildAction] = &[
    BuildAction {
        id: "build-iso",
        category: "Disk & Installer",
        title: "Build Installer ISO (local)",
        desc: "Convert localhost/bluecosm:testing into output/bootiso/install.iso via bootc-image-builder (prompts for sudo).",
        badge: "sudo",
        interactive: true,
    },
    BuildAction {
        id: "rebuild-iso",
        category: "Disk & Installer",
        title: "Rebuild OS Image + Installer ISO",
        desc: "Cosign-verified `just build` in toolbox, followed by host `sudo` `just build-iso`.",
        badge: "sudo",
        interactive: true,
    },
    BuildAction {
        id: "build-qcow2",
        category: "Disk & Installer",
        title: "Build QCOW2 Disk Image (local)",
        desc: "Create output/qcow2/disk.qcow2 using bootc-image-builder and disk_config/vm-test.toml.",
        badge: "sudo",
        interactive: true,
    },
    BuildAction {
        id: "build-raw",
        category: "Disk & Installer",
        title: "Build RAW Disk Image (local)",
        desc: "Create output/raw/disk.raw using bootc-image-builder and disk_config/disk.toml.",
        badge: "sudo",
        interactive: true,
    },
    BuildAction {
        id: "cloud-iso",
        category: "Disk & Installer",
        title: "Trigger Cloud ISO Build (GH Actions)",
        desc: "Dispatch build-disk.yml on GitHub Actions with disk-type=anaconda-iso.",
        badge: "cloud",
        interactive: false,
    },
    BuildAction {
        id: "cloud-qcow2",
        category: "Disk & Installer",
        title: "Trigger Cloud QCOW2 Build (GH Actions)",
        desc: "Dispatch build-disk.yml on GitHub Actions with disk-type=qcow2.",
        badge: "cloud",
        interactive: false,
    },
    BuildAction {
        id: "build-image",
        category: "Container & Toolbox",
        title: "Build OS Container Image (just build)",
        desc: "Run Cosign-verified `just build` inside the bluecosm toolbox using published parts.",
        badge: "toolbox",
        interactive: false,
    },
    BuildAction {
        id: "build-image-local",
        category: "Container & Toolbox",
        title: "Build OS Image with Local Parts",
        desc: "Build shell/compositor parts from the repo worktree (reusing cached comp) and build the OS image.",
        badge: "toolbox",
        interactive: false,
    },
    BuildAction {
        id: "rechunk",
        category: "Container & Toolbox",
        title: "Rechunk Local Image (Chunkah)",
        desc: "Split localhost/bluecosm:testing into optimized layers via pinned quay.io/coreos/chunkah.",
        badge: "toolbox",
        interactive: false,
    },
    BuildAction {
        id: "rebuild-toolbox",
        category: "Container & Toolbox",
        title: "Rebuild bluecosm Dev Toolbox",
        desc: "Remove and rebuild localhost/bluecosm-toolbox:45 from tools/toolbox with --pull.",
        badge: "host",
        interactive: true,
    },
    BuildAction {
        id: "podman-prune",
        category: "Container & Toolbox",
        title: "Prune Dangling Podman Images",
        desc: "Run `podman image prune -f` on the host to reclaim space from old intermediate builds.",
        badge: "host",
        interactive: false,
    },
    BuildAction {
        id: "quick-lint",
        category: "Checks & Formatting",
        title: "Quick Checks (just check && just lint)",
        desc: "Verify Justfile/ujust formatting, ShellCheck on all scripts, and iso.toml image reference.",
        badge: "toolbox",
        interactive: false,
    },
    BuildAction {
        id: "rust-checks",
        category: "Checks & Formatting",
        title: "Rust Workspace Checks (fmt/clippy/test)",
        desc: "Run `cargo fmt --check`, `cargo clippy --all-targets --locked -- --deny warnings`, and `cargo test --locked`.",
        badge: "toolbox",
        interactive: false,
    },
    BuildAction {
        id: "format-all",
        category: "Checks & Formatting",
        title: "Auto-Format All (just/shfmt/cargo)",
        desc: "Run `just fix`, `just format`, and `cargo fmt` inside the bluecosm toolbox.",
        badge: "toolbox",
        interactive: false,
    },
];

/// A built disk/installer artifact found under `output/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskArtifact {
    pub kind: &'static str,
    pub rel_path: String,
    pub size_bytes: u64,
    pub size_human: String,
    pub modified: String,
}

/// A recent GitHub Actions workflow run returned by `gh run list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiRun {
    pub id: u64,
    pub workflow_name: String,
    pub status: String,
    pub conclusion: String,
    pub branch: String,
    pub title: String,
    pub created_at: String,
}

/// Locate the main repository root (parent of `tools/bluecosm-dev`).
pub fn repo_root() -> PathBuf {
    if let Ok(env_root) = std::env::var("BLUECOSM_REPO") {
        let p = PathBuf::from(env_root);
        if p.is_dir() {
            return p;
        }
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if cwd.join("tools/vm.sh").exists() {
        return cwd;
    }
    if let Ok(out) = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        && out.status.success()
    {
        let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        if p.join("tools/vm.sh").exists() {
            return p;
        }
    }
    cwd
}

pub fn classify_pr_files(files: &[String]) -> PrMode {
    let needs_full = files.iter().any(|f| {
        f == "Containerfile"
            || f == "shell/Containerfile"
            || f == "image-template.env"
            || f == "Justfile"
            || f.starts_with("build_files/")
            || f.starts_with("compositor/")
    });
    if needs_full {
        PrMode::FullBuild
    } else {
        PrMode::FastSync
    }
}

pub fn parse_worktree_porcelain(output: &str, main_path: &str) -> Vec<Worktree> {
    let mut items = Vec::new();
    let mut path = String::new();
    let mut head = String::new();
    let mut branch = String::new();

    let flush =
        |items: &mut Vec<Worktree>, path: &mut String, head: &mut String, branch: &mut String| {
            if path.is_empty() {
                return;
            }
            let short_commit: String = head.chars().take(7).collect();
            let display_branch = if !branch.is_empty() {
                branch
                    .strip_prefix("refs/heads/")
                    .unwrap_or(branch)
                    .to_owned()
            } else {
                format!("detached@{short_commit}")
            };
            let is_main = path.as_str() == main_path;
            items.push(Worktree {
                path: std::mem::take(path),
                branch: display_branch,
                commit: short_commit,
                subject: String::new(),
                relative_time: String::new(),
                dirty_count: 0,
                is_main,
            });
            head.clear();
            branch.clear();
        };

    for line in output.lines() {
        if line.is_empty() {
            flush(&mut items, &mut path, &mut head, &mut branch);
        } else if let Some(val) = line.strip_prefix("worktree ") {
            path = val.to_owned();
        } else if let Some(val) = line.strip_prefix("HEAD ") {
            head = val.to_owned();
        } else if let Some(val) = line.strip_prefix("branch ") {
            branch = val.to_owned();
        } else if line == "detached" {
            branch.clear();
        }
    }
    flush(&mut items, &mut path, &mut head, &mut branch);
    items
}

pub fn load_worktrees(repo: &Path) -> Vec<Worktree> {
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "list", "--porcelain"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let main_path = repo.to_string_lossy().to_string();
    let mut worktrees = parse_worktree_porcelain(&String::from_utf8_lossy(&out.stdout), &main_path);

    for wt in &mut worktrees {
        if let Ok(log_out) = Command::new("git")
            .args(["-C", &wt.path, "log", "-1", "--format=%s\t%cr"])
            .output()
            && log_out.status.success()
        {
            let text = String::from_utf8_lossy(&log_out.stdout);
            if let Some((subj, rel)) = text.trim().split_once('\t') {
                wt.subject = subj.to_owned();
                wt.relative_time = rel.to_owned();
            }
        }
        if let Ok(st_out) = Command::new("git")
            .args(["-C", &wt.path, "status", "--porcelain"])
            .output()
            && st_out.status.success()
        {
            wt.dirty_count = String::from_utf8_lossy(&st_out.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count();
        }
    }
    worktrees
}

#[derive(Debug, Deserialize)]
struct GhPrRaw {
    number: u64,
    title: String,
    #[serde(rename = "headRefName")]
    head_ref_name: String,
    author: Option<GhAuthor>,
    #[serde(rename = "updatedAt")]
    updated_at: String,
    #[serde(default)]
    files: Vec<GhFile>,
}

#[derive(Debug, Deserialize)]
struct GhAuthor {
    login: String,
}

#[derive(Debug, Deserialize)]
struct GhFile {
    path: String,
}

pub fn parse_prs_json(json: &str) -> Result<Vec<PullRequest>, serde_json::Error> {
    let raw: Vec<GhPrRaw> = serde_json::from_str(json)?;
    Ok(raw
        .into_iter()
        .map(|p| {
            let files: Vec<String> = p.files.into_iter().map(|f| f.path).collect();
            let mode = classify_pr_files(&files);
            let date = p
                .updated_at
                .split('T')
                .next()
                .unwrap_or(&p.updated_at)
                .to_owned();
            PullRequest {
                number: p.number,
                title: p.title,
                head_ref: p.head_ref_name,
                author: p
                    .author
                    .map(|a| a.login)
                    .unwrap_or_else(|| "unknown".into()),
                updated_at: date,
                files,
                mode,
            }
        })
        .collect())
}

pub fn load_prs(repo: &Path) -> Result<Vec<PullRequest>, String> {
    let out = Command::new("gh")
        .arg("pr")
        .arg("list")
        .arg("--state")
        .arg("open")
        .arg("--limit")
        .arg("25")
        .arg("--json")
        .arg("number,title,headRefName,author,updatedAt,files")
        .current_dir(repo)
        .output()
        .map_err(|e| format!("failed to run gh: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(stderr.trim().to_owned());
    }
    parse_prs_json(&String::from_utf8_lossy(&out.stdout))
        .map_err(|e| format!("invalid gh pr json: {e}"))
}

pub fn parse_vms_json(json: &str) -> Result<Vec<VmEntry>, serde_json::Error> {
    serde_json::from_str(json)
}

/// Parse `virsh list --all` tabular output into `(name, state)` pairs for `bluecosm*` domains.
pub fn parse_virsh_list(output: &str) -> Vec<(String, String)> {
    let mut states = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Id") || trimmed.starts_with("---") {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(_id) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        if !name.starts_with("bluecosm") {
            continue;
        }
        let state = parts.collect::<Vec<_>>().join(" ");
        if !state.is_empty() {
            states.push((name.to_owned(), state));
        }
    }
    states
}

/// Fast (~60ms) libvirt state check for automatic VM shut-off / start detection.
pub fn poll_vm_states() -> Result<Vec<(String, String)>, String> {
    let out = Command::new("virsh")
        .env("LIBVIRT_DEFAULT_URI", "qemu:///session")
        .args(["list", "--all"])
        .output()
        .map_err(|e| format!("failed to run virsh: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(stderr.trim().to_owned());
    }
    Ok(parse_virsh_list(&String::from_utf8_lossy(&out.stdout)))
}

pub fn load_vms(repo: &Path) -> Result<Vec<VmEntry>, String> {
    let script = repo.join("tools/vm.sh");
    let out = Command::new(&script)
        .args(["list", "--json"])
        .current_dir(repo)
        .output()
        .map_err(|e| format!("failed to run vm.sh list: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(stderr.trim().to_owned());
    }
    parse_vms_json(&String::from_utf8_lossy(&out.stdout))
        .map_err(|e| format!("invalid vm.sh json: {e}"))
}

pub fn format_bytes(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= GIB {
        format!("{:.1} GiB", bytes as f64 / GIB)
    } else {
        format!("{:.0} MiB", bytes as f64 / MIB)
    }
}

pub fn load_disk_artifacts(repo: &Path) -> Vec<DiskArtifact> {
    const CANDIDATES: &[(&str, &str)] = &[
        ("ISO", "output/bootiso/install.iso"),
        ("QCOW2", "output/qcow2/disk.qcow2"),
        ("RAW", "output/raw/disk.raw"),
    ];
    let mut found = Vec::new();
    for (kind, rel) in CANDIDATES {
        let full = repo.join(rel);
        if let Ok(meta) = std::fs::metadata(&full)
            && meta.is_file()
        {
            let size_bytes = meta.len();
            let modified = Command::new("date")
                .arg("-r")
                .arg(&full)
                .arg("+%Y-%m-%d %H:%M")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                .unwrap_or_default();
            found.push(DiskArtifact {
                kind,
                rel_path: (*rel).to_owned(),
                size_bytes,
                size_human: format_bytes(size_bytes),
                modified,
            });
        }
    }
    found
}

#[derive(Debug, Deserialize)]
struct GhRunRaw {
    #[serde(rename = "databaseId")]
    database_id: u64,
    #[serde(rename = "workflowName")]
    workflow_name: String,
    status: String,
    conclusion: Option<String>,
    #[serde(rename = "headBranch")]
    head_branch: String,
    #[serde(rename = "displayTitle")]
    display_title: String,
    #[serde(rename = "createdAt")]
    created_at: String,
}

pub fn parse_ci_runs_json(json: &str) -> Result<Vec<CiRun>, serde_json::Error> {
    let raw: Vec<GhRunRaw> = serde_json::from_str(json)?;
    Ok(raw
        .into_iter()
        .map(|r| {
            let date = r
                .created_at
                .split('T')
                .next()
                .unwrap_or(&r.created_at)
                .to_owned();
            CiRun {
                id: r.database_id,
                workflow_name: r.workflow_name,
                status: r.status,
                conclusion: r.conclusion.unwrap_or_default(),
                branch: r.head_branch,
                title: r.display_title,
                created_at: date,
            }
        })
        .collect())
}

pub fn load_ci_runs(repo: &Path) -> Result<Vec<CiRun>, String> {
    let out = Command::new("gh")
        .args([
            "run",
            "list",
            "--limit",
            "6",
            "--json",
            "databaseId,workflowName,status,conclusion,headBranch,displayTitle,createdAt",
        ])
        .current_dir(repo)
        .output()
        .map_err(|e| format!("failed to run gh: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(stderr.trim().to_owned());
    }
    parse_ci_runs_json(&String::from_utf8_lossy(&out.stdout))
        .map_err(|e| format!("invalid gh run json: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_porcelain_worktrees() {
        let sample = "\
worktree /home/user/Projects/bluecosm
HEAD a588c511234567890
branch refs/heads/main

worktree /home/user/Projects/bluecosm/output/worktrees/pr-64
HEAD 1234567890abcdef
detached
";
        let list = parse_worktree_porcelain(sample, "/home/user/Projects/bluecosm");
        assert_eq!(list.len(), 2);
        assert!(list[0].is_main);
        assert_eq!(list[0].branch, "main");
        assert_eq!(list[0].commit, "a588c51");
        assert!(!list[1].is_main);
        assert_eq!(list[1].branch, "detached@1234567");
    }

    #[test]
    fn classifies_pr_modes() {
        assert_eq!(
            classify_pr_files(&["crates/bluecosm-settings/src/main.rs".into()]),
            PrMode::FastSync
        );
        assert_eq!(
            classify_pr_files(&["shell/system/bluecosm-session.sh".into()]),
            PrMode::FastSync
        );
        assert_eq!(
            classify_pr_files(&["build_files/build.sh".into()]),
            PrMode::FullBuild
        );
        assert_eq!(
            classify_pr_files(&["compositor/bluecosm.patch".into()]),
            PrMode::FullBuild
        );
        assert_eq!(
            classify_pr_files(&["Containerfile".into()]),
            PrMode::FullBuild
        );
        assert_eq!(
            classify_pr_files(&["shell/Containerfile".into()]),
            PrMode::FullBuild
        );
    }

    #[test]
    fn parses_pr_and_vm_json() {
        let pr_json = r#"[{
            "number": 64,
            "title": "Fix frosted glass",
            "headRefName": "fix/glass",
            "author": {"login": "mondwind"},
            "updatedAt": "2026-12-31T10:00:00Z",
            "files": [{"path": "crates/bluecosm-panel/src/main.rs"}]
        }]"#;
        let prs = parse_prs_json(pr_json).expect("valid pr json");
        assert_eq!(prs.len(), 1);
        assert_eq!(prs[0].number, 64);
        assert_eq!(prs[0].mode, PrMode::FastSync);
        assert_eq!(prs[0].updated_at, "2026-12-31");

        let vm_json = r#"[{
            "name": "bluecosm",
            "state": "shut off",
            "dir": "/tmp/vm",
            "port": "2222",
            "size_bytes": 1073741824,
            "size_human": "1.0G",
            "revision": "main a588c51",
            "overlay": "",
            "updated_at": "2026-12-31 12:00"
        }]"#;
        let vms = parse_vms_json(vm_json).expect("valid vm json");
        assert_eq!(vms.len(), 1);
        assert_eq!(vms[0].name, "bluecosm");
        assert_eq!(format_bytes(vms[0].size_bytes), "1.0 GiB");
    }

    #[test]
    fn parses_ci_runs_json() {
        let runs_json = r#"[{
            "databaseId": 12345,
            "workflowName": "Build container image",
            "status": "completed",
            "conclusion": "success",
            "headBranch": "main",
            "displayTitle": "Merge PR #64",
            "createdAt": "2026-12-31T12:00:00Z"
        }]"#;
        let runs = parse_ci_runs_json(runs_json).expect("valid run json");
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].id, 12345);
        assert_eq!(runs[0].conclusion, "success");
        assert_eq!(runs[0].created_at, "2026-12-31");
        assert!(!BUILD_ACTIONS.is_empty());
    }

    #[test]
    fn parses_virsh_list_states() {
        let sample = "\
 Id   Name            State
--------------------------------
 4    bluecosm        running
 -    bluecosm-test   shut off
 9    bluecosm-pr-64  in shutdown
 2    other-vm        running
";
        let parsed = parse_virsh_list(sample);
        assert_eq!(
            parsed,
            vec![
                ("bluecosm".into(), "running".into()),
                ("bluecosm-test".into(), "shut off".into()),
                ("bluecosm-pr-64".into(), "in shutdown".into()),
            ]
        );
    }

    #[test]
    fn includes_shell_and_settings_preview_targets() {
        let targets = all_preview_targets();
        assert_eq!(targets.len(), SHELL_TARGETS.len() + PREVIEW_PAGES.len());
        assert!(
            targets
                .iter()
                .any(|t| t.kind == PreviewKind::Shell && t.id == "desktop")
        );
        assert!(
            targets
                .iter()
                .any(|t| t.kind == PreviewKind::Shell && t.id == "hub")
        );
        assert!(
            targets
                .iter()
                .any(|t| t.kind == PreviewKind::Settings && t.id == "appearance")
        );
    }
}
