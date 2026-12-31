# Bluecosm

Bluecosm is a hobby experiment in building a lean, atomic Fedora desktop (`bootc`) with its own Rust/Wayland shell written on plain [iced](https://iced.rs), sitting on top of COSMIC's compositor and session services. It also swaps in Rust userland tools (`uutils-coreutils`, `sudo-rs`, `eza`, `bat`, `rg`, `fd`, `zoxide`) and leaves stock `COSMIC` untouched in the login screen as a fallback.

> [!WARNING]
> **Not even close to production ready.** Bluecosm is early pre-release software with no `:stable` channel, no external users, and no upgrade/migration guarantees. Expect breaking changes on `main`, rough edges in the UI, and missing hardware support (NVIDIA/`akmods`/Secure Boot are deferred for later). Play with it in a VM — don't put it on a machine you rely on.

![Bluecosm desktop in dark mode with floating island panel, dock, and the Music Hub open](shell/screenshots/desktop-dark.webp)

## A Quick Look

| Quick Settings | Live Title-Bar Preview |
| :---: | :---: |
| ![Quick Settings in dark mode, expanded Wi-Fi view, edit mode, and light mode](shell/screenshots/quick-settings.png) | ![Settings showing live title-bar button styles](shell/screenshots/settings-title-bars.webp) |

| Lock Screen | Panel Shapes |
| :---: | :---: |
| ![Lock screen with clock, day timeline, password line, and media controls](shell/screenshots/lock-screen.webp) | ![Panel in islands, notches, and full-width bar modes](shell/screenshots/panel-shapes.webp) |

A few small ideas running through the UI:

- **The clock doubles as a hub:** Hover/click opens the 7-tab Hub (music, weather, calendar, timer, to-dos, shelf, Bluetooth), and volume/brightness bars or notifications briefly take its place instead of spawning random pop-ups.
- **Dots vs. dashes:** Dotted tracks are interactive controls; dashed tracks are read-only meters.
- **Shared theming:** `bluecosm-saver` keeps GTK 3/4 apps, icons, and the Blueshell terminal in sync with the active palette.

More screenshots live in [shell/screenshots/](shell/screenshots/).

## How It Works

A few choices shape most of the repo:

- **Clean session boundary:** `Bluecosm` is the default Wayland session (`Name=Bluecosm`). Session wrappers and `.desktop` overrides stay scoped to `/usr/libexec/bluecosm/session-bin` and `/usr/share/bluecosm/session`, so `/usr/bin/cosmic-*` stays unmodified (`rpm -V` clean) and you can always log into stock `COSMIC`.
- **Content-addressed monorepo parts:** Instead of splitting configs across multiple repos, Bluecosm hashes the git trees for `bluecosm-shell` (the Rust workspace) and `bluecosm-comp` (a small patch on `pop-os/cosmic-comp` pinned to the exact RPM version in the base image). Unchanged parts are reused from GHCR after Cosign verification; local builds swap them in cleanly with `--build-context`.
- **Event-driven UI & strict isolation:** No polling loops at rest (`clippy.toml` forbids periodic timers unless justified), no file I/O in `view()`, privileged operations isolated in GUI-free Polkit helpers, and PAM isolated in a short-lived zeroized worker (`bluecosm-pam-worker`) so `bluecosm-lock` never links `libpam`.
- **Atomic image & Rust userland:** Built directly on `quay.io/fedora-remix-atomic-desktops-preview/cosmic:45` (no `ublue-os/main` base layer), keeping GNU `cp`, `mv`, and `rm` alongside `uutils-coreutils` for FAT/race safety. The Containerfile splits online builds from offline (`--network=none`) finalization (`image-info.sh`, `cleanup.sh`, `test-uutils.sh`, `tests.sh`) and `bootc container lint --fatal-warnings`. CI persists DNF cache, rechunks with Chunkah, attaches a Syft SPDX SBOM via `cosign attest`, and runs booted QEMU E2E tests (`vm_test`) on `main`. Updates run via `uupd` (system, Flatpaks, Homebrew), with rollbacks via Settings or `ujust rollback`.

```mermaid
flowchart TB
    subgraph inputs["Upstream & Monorepo Inputs"]
        base_img["quay.io/fedora-remix-atomic-desktops-preview/cosmic:45<br/>(digest-pinned & Cosign-verified)"]
        brew["ghcr.io/ublue-os/brew<br/>(digest-pinned)"]
        comp_up["pop-os/cosmic-comp<br/>+ compositor/bluecosm.patch & *.rs"]
        shell_src["Root Cargo Workspace<br/>(crates/, shell/, i18n/)"]
    end

    subgraph parts["Content-Addressed Parts (.github/parts.sh)"]
        plan["plan job<br/>Verify base + check cosmic-comp RPM version<br/>+ look up signed GHCR part hashes"]
        build_shell["bluecosm-shell:tree-&lt;hash&gt;<br/>(shell/Containerfile → FROM scratch)"]
        build_comp["bluecosm-comp:tree-&lt;hash&gt;-&lt;ver&gt;<br/>(compositor/Containerfile → FROM scratch)"]
        check_shell["check_shell<br/>fmt, clippy, test, checks/at-rest.sh"]
    end

    subgraph os_build["bootc Image Build (Containerfile)"]
        online["Online build (build_files/build.sh)<br/>packages, optional CI /dnf-cache, uupd,<br/>QEMU/libvirt (off by default), strict policy.json,<br/>Flathub + FlatPark, rust.sh"]
        offline["Offline finalize (--network=none)<br/>image-info.sh, cleanup.sh, test-uutils.sh,<br/>tests.sh, bootc container lint --fatal-warnings"]
        ship["Rechunk (Chunkah) → Syft SPDX SBOM<br/>→ Cosign sign & attest → GHCR<br/>ghcr.io/mondwind/bluecosm:testing"]
        e2e["vm_test on main<br/>bib qcow2 → headless QEMU → tests/vm.sh"]
    end

    subgraph dev["Local Dev Loop (just dev)"]
        tui["bluecosm-dev (ratatui TUI)<br/>Sources · Build & Artifacts · VMs · Preview"]
        preview["just preview (~2s)<br/>host bluecosm-settings"]
        sync["just vm-sync (~5-20s)<br/>cargo build → bootc usr-overlay"]
        vm["just vm-new<br/>Rootless bcvk → qemu:///session"]
    end

    base_img --> plan
    shell_src --> check_shell
    shell_src --> build_shell
    comp_up --> build_comp
    plan --> build_shell
    plan --> build_comp
    brew --> online
    build_shell --> online
    build_comp --> online
    base_img --> online
    online --> offline --> ship --> e2e
    tui --> preview
    tui --> sync
    tui --> vm
    online -.-> vm
```

## Repo Map

| Path | What's in it |
| --- | --- |
| `crates/` | 11-crate Rust 2024 workspace (`core`, `ui`, `shell`, `helpers`, `panel`, `dock`, `lock`, `quick-settings`, `settings`, `display-numbers`, `saver`) |
| `shell/` | Session entrypoint, wrappers, systemd user units, `shell/Containerfile`, [PERFORMANCE.md](shell/PERFORMANCE.md), and [shell/README.md](shell/README.md) |
| `compositor/` | Minimal `cosmic-comp` patch, title bars, pop-up handling, and crash-fallback wrapper ([compositor/README.md](compositor/README.md)) |
| `build_files/` & `system_files/` | `bootc` image build scripts, metadata (`image-info.sh`), `cleanup.sh`, `test-uutils.sh`, `tests.sh`, Flatpak remotes/preinstalls, and `ujust` recipes |
| `tools/` | Standalone `ratatui` dev workbench (`tools/bluecosm-dev`, `tools/dev.sh`), rootless VM & fast-sync engine (`tools/vm.sh`), toolbox Containerfile, and `iso-repos` helper |
| `i18n/` | Fluent localization glossary and conventions ([i18n/GLOSSARY.md](i18n/GLOSSARY.md)) |
| `checks/` & `tests/` | Headless Sway at-rest wakeup/draw checks (`checks/at-rest.sh`) and booted VM tests (`tests/vm.sh`) |

## Hacking on It

Full setup (Fedora 45 dev toolbox, Rust, `bcvk`, signing key) is in [docs/dev-environment.md](docs/dev-environment.md). Most day-to-day work runs through the 4-tab `ratatui` workbench (`just dev`), which handles worktrees/PRs, ISO/disk/container builds, lint/test checks, VM lifecycle + SSH, and instant UI previews:

```sh
just dev                 # interactive ratatui TUI (Sources, Build & Artifacts, VMs & Disks, Preview)
just preview appearance  # open bluecosm-settings directly on the host (~2s, no VM)
just vm-sync             # incremental cargo build + live bootc usr-overlay in the VM (~5-20s)
just vm-pr <num>         # fetch a PR into output/worktrees/pr-<num> & auto sync or build a VM
just vm-list             # show all VMs, live overlays, SSH ports, and disk usage
just vm-prune            # remove shut-off non-default VMs, orphans, and clean PR worktrees
```

When touching OS/image layers or running full checks:

```sh
just check && just lint
cargo fmt --check && cargo clippy --all-targets --locked -- --deny warnings && cargo test --locked
just vm-new              # build the current worktree into a fresh rootless VM (no sudo, ~10+ min)
just vm-test             # run tests/vm.sh inside the VM
just vm-show             # open virt-manager (login: test / test)
just vm reset            # revert VM changes and clear any live overlay without rebuilding
```

<details>
<summary>Trying the published image outside a VM (at your own risk)</summary>

Run the **Build disk images** GitHub Actions workflow to get an `anaconda-iso`, or switch an existing `bootc` machine:

```sh
sudo bootc switch --enforce-container-sigpolicy ghcr.io/mondwind/bluecosm:testing
```

Installing from the ISO erases the target disk. There is no `:stable` stream yet.

</details>

## How You Can Help

Issues and PRs are very welcome — especially if you enjoy Rust/Wayland plumbing, atomic Linux builds, or chasing down tiny UI papercuts. Good places to jump in:

- **UI polish & bugs:** Smooth animations, frosted glass / panel opacity leaks, toast positioning, and responsive layouts down to 400×300 in `bluecosm-settings`. Keep things event-driven (see [shell/PERFORMANCE.md](shell/PERFORMANCE.md)).
- **Compositor patch maintenance:** Keeping `compositor/bluecosm.patch` as small and clean as possible when Fedora bumps `cosmic-comp`.
- **Translations & i18n QA:** Updating English/German Fluent catalogs (`i18n/GLOSSARY.md`) or checking truncation with the `qps-ploc` pseudo-locale (`BLUECOSM_LANG=qps-ploc`).
- **`uutils-coreutils` & `sudo-rs` edge cases:** Reporting quirks, broken flags, or SELinux regressions and adding checks to `build_files/test-uutils.sh` or `tests/vm.sh`.
- **VM testing & bug reports:** Trying branches via `just dev` / `just vm-sync` / `just vm-new` (and `just vm-test`), or reporting anything weird in the session, lock screen, or `bootc` updates.

Ground rules are pretty lightweight: keep PRs focused, follow the workspace Clippy lints (`unwrap_used`, `todo`, `dbg_macro`, and `undocumented_unsafe_blocks` are denied), run `just check && just lint`, and don't worry about backwards-compatibility shims while we're still pre-release.

## License

The Rust workspace crates are `GPL-3.0-only`. The OS image scaffolding is based on Universal Blue's [image-template](https://github.com/ublue-os/image-template) (`Apache-2.0`).
