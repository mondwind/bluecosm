#!/usr/bin/env bash
# Launches the standalone ratatui developer workbench (tools/bluecosm-dev).
# Hops to the host when invoked inside a toolbox/distrobox so virsh/virt-manager work.
set -euo pipefail

self=$(realpath "$0")
repo=$(dirname "$(dirname "${self}")")

if [[ -f /run/.containerenv ]]; then
    settings=("BLUECOSM_REPO=${repo}")
    for setting in WAYLAND_DISPLAY DISPLAY XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS TERM COLORTERM; do
        [[ -z "${!setting:-}" ]] || settings+=("${setting}=${!setting}")
    done
    if command -v distrobox-host-exec >/dev/null; then
        exec distrobox-host-exec env "${settings[@]}" "${self}" "$@"
    fi
    exec flatpak-spawn --host env "${settings[@]}" "${self}" "$@"
fi

crate="${repo}/tools/bluecosm-dev"
bin="${crate}/target/release/bluecosm-dev"

needs_build=0
if [[ ! -x "${bin}" ]]; then
    needs_build=1
elif [[ -n "$(find "${crate}/src" "${crate}/Cargo.toml" -newer "${bin}" -print -quit 2>/dev/null || true)" ]]; then
    needs_build=1
fi

if ((needs_build == 1)); then
    echo "Building bluecosm-dev TUI (release)..." >&2
    if command -v cargo >/dev/null; then
        cargo build --release --manifest-path "${crate}/Cargo.toml"
    else
        toolbox run -c bluecosm cargo build --release --manifest-path "${crate}/Cargo.toml"
    fi
fi

export BLUECOSM_REPO="${repo}"
exec "${bin}" "$@"
