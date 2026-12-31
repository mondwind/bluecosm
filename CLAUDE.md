# Bluecosm

Use the `bluecosm` toolbox for this repo, not `arachne`: run commands with
`toolbox run -c bluecosm`. It has `just`, ShellCheck and a `podman` that runs the
host's. This overrides the global rule, for this repo only.

- Quick checks: `just check` and `just lint`.
- Fast dev workbench (ratatui TUI): `just dev` (worktrees, remote PRs, VMs, local UI preview).
- Instant settings preview without a VM (~2s): `just preview [page]`.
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
