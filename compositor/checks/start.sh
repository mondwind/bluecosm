#!/usr/bin/env bash
# Checks which window manager cosmic-comp.sh starts.
set -euo pipefail

script="$(dirname "$(realpath "$0")")/../cosmic-comp.sh"
folder=$(mktemp -d)
trap 'rm -r "${folder}"' EXIT
ours="${folder}/cosmic-comp"
original="${folder}/original-cosmic-comp"
printf '#!/bin/sh\necho "ours $*"\n' > "${ours}"
printf '#!/bin/sh\necho "original $*"\n' > "${original}"
chmod +x "${ours}" "${original}"
starts="${folder}/state/bluecosm/compositor-starts"

# expect <result> [name=value...]
expect() {
    local wanted="$1" got
    shift
    got=$(env "XDG_STATE_HOME=${folder}/state" \
        "BLUECOSM_COMP_BIN=${ours}" \
        "BLUECOSM_ORIGINAL_COMP_BIN=${original}" \
        "$@" "${script}" --some words 2> /dev/null)
    [[ "${got}" == "${wanted} --some words" ]] || {
        echo "Expected ${wanted}, got ${got}: $*"
        exit 1
    }
}

expect original BLUECOSM_COMPOSITOR=original
expect original "BLUECOSM_COMP_BIN=${folder}/missing"
[[ ! -e "${starts}" ]]
expect ours
# It didn't run long enough to remove the file, so COSMIC's own is next, once
[[ -e "${starts}" ]]
expect original
[[ ! -e "${starts}" ]]
expect ours
rm "${starts}"
expect ours
expect original XDG_STATE_HOME=/proc/nowhere
