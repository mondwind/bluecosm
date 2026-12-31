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

/// All pages supported by `bluecosm-settings`.
pub const PREVIEW_PAGES: &[(&str, &str)] = &[
    ("appearance", "Theme, colors, and style"),
    ("wallpaper", "Built-in & custom wallpapers"),
    ("panel", "Top bar layout, shape & opacity"),
    ("dock", "Dock position, size & behavior"),
    ("workspaces", "Workspace layout & overview"),
    ("windows", "Title bars & window behavior"),
    ("displays", "Resolution, scale & arrangement"),
    ("notifications", "Notification banners & DND"),
    ("wifi", "Wi-Fi networks & passwords"),
    ("bluetooth", "Bluetooth adapters & devices"),
    ("network", "Wired & VPN networking"),
    ("sound", "Output, input & alert volume"),
    ("power", "Battery, sleep & profiles"),
    ("keyboard", "Layouts & shortcuts"),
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

/// Locale presets for rapid i18n verification in Preview Studio.
pub const LOCALE_PRESETS: &[(&str, &str)] = &[
    ("", "System default"),
    ("en_US.UTF-8", "English (US)"),
    ("de_DE.UTF-8", "Deutsch (DE)"),
    ("qps_PLOC.UTF-8", "Pseudolocale (qps-ploc)"),
];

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
}
