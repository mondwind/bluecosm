# Bluecosm

Use the `bluecosm` toolbox for this repo, not `arachne`: run commands with
`toolbox run -c bluecosm`. It has `just`, ShellCheck and a `podman` that runs the
host's. This overrides the global rule, for this repo only.

- Quick checks: `just check` and `just lint`.
- Fast dev workbench (ratatui TUI): `just dev` (worktrees, remote PRs, VMs, local UI preview).
- Instant UI preview without a VM (~2s): `just preview [target]` (`desktop`, `panel`, `hub`, `dock`, `launcher`, `quick-menu`, `lock`, `display-numbers`, or a `bluecosm-settings` page; for settings pages that share shell names, pass `just preview settings:panel` or `just preview --settings panel`).
- Fast live VM iteration (~5-20s): `just vm-sync` (incremental Rust build + `bootc usr-overlay`).
- Remote PR testing: `just vm-pr <num>` (auto-selects fast sync vs full build in a managed worktree).
- VM hygiene: `just vm-list` and `just vm-prune` (`--all` to include shut-off default VM).
- After changing OS/image layers: `just vm-new` builds the worktree into a fresh VM
  without sudo, then `just vm-test`. Look at `just vm-screenshot` for anything
  visible.
- `just vm-new` takes 10 minutes or more: run it in the background, with no time
  limit. `just vm reset` gives a clean VM from the last build in under a minute.
- `just vm` lists the other commands (type, click, key, ssh).
- Fetch first: a VM only shows what is in the local checkout.
- To hand the VM to the user: `just vm-show`. Say what `just vm status` reports
  it was built from. They may be using the VM, so ask before replacing it, or
  test in a second one: `VM_NAME=bluecosm-test VM_SSH_PORT=2223 tools/vm.sh new`.

Details: `docs/dev-environment.md`.

## Dev TUI (`tools/bluecosm-dev`)

- Standalone Rust crate (`ratatui` + `crossterm`) with its own `[workspace]` table and `Cargo.lock`. **Never** add it to the root `Cargo.toml` — that invalidates `.github/parts.sh`'s `shell` hash and pulls TUI deps into the OS image workspace.
- 4 tabs: **1 Sources** (worktrees & PRs), **2 Build & Artifacts** (ISO/QCOW2/RAW builds, GH Actions dispatch, container/toolbox builds, lint/test/format checks, local artifacts, recent CI runs), **3 VMs & Disks** (live 2s `virsh` state polling, graceful stop wait, `[S]` interactive root SSH shell), **4 Preview Studio** (nested `cosmic-comp` shell previews for Desktop, Panel, Hub, Dock, Launcher, Quick Menu, Lock, Display Numbers + live controls, plus host/nested `bluecosm-settings`). Actions requiring `sudo` or an interactive shell suspend the TUI cleanly onto the real TTY and return on Enter.
- Launch via `just dev` (`tools/dev.sh`), which hops to the host from the toolbox so `virsh`/`virt-manager` work and auto-rebuilds when `tools/bluecosm-dev/src/` or `tools/bluecosm-dev/Cargo.toml` is newer than the release binary.
- After lockfile-only dependency updates (`cargo update --manifest-path tools/bluecosm-dev/Cargo.toml`), run `cargo build --release --manifest-path tools/bluecosm-dev/Cargo.toml` once (since `tools/dev.sh` only watches `src/` and `Cargo.toml`).
- Keep `PREVIEW_PAGES` and `classify_pr_files()` in `tools/bluecosm-dev/src/data.rs` in sync when adding new `bluecosm-settings` pages or changing `pr_vm()` heuristics in `tools/vm.sh`.
- Checks: `cargo fmt --manifest-path tools/bluecosm-dev/Cargo.toml --check`, `cargo clippy --manifest-path tools/bluecosm-dev/Cargo.toml --all-targets -- --deny warnings`, and `cargo test --manifest-path tools/bluecosm-dev/Cargo.toml`.
