#!/usr/bin/env bash
# Checks which window manager cosmic-comp.sh starts.
set -euo pipefail

script="$(dirname "$(realpath "$0")")/../cosmic-comp.sh"
folder=$(mktemp -d)
trap 'rm -r "${folder}"' EXIT
mkdir -p "${folder}/bin" "${folder}/original"
printf '#!/bin/sh\necho "ours $*"\n' > "${folder}/cosmic-comp"
printf '#!/bin/sh\necho "original $*"\n' > "${folder}/original/cosmic-comp"
# Says whether Bluecosm's desktop is on
# shellcheck disable=SC2016
printf '#!/bin/sh\n[ "${DESKTOP}" = on ]\n' > "${folder}/bin/systemctl"
chmod +x "${folder}"/{cosmic-comp,original/cosmic-comp,bin/systemctl}
starts="${folder}/state/bluecosm/compositor-starts"

# expect <result> [name=value...]
expect() {
    local wanted="$1" got
    shift
    got=$(env DESKTOP=on "PATH=${folder}/bin:${PATH}" "XDG_STATE_HOME=${folder}/state" \
        "BLUECOSM_COMPOSITORS=${folder}" "$@" "${script}" --some words 2> /dev/null)
    [[ "${got}" == "${wanted} --some words" ]] || { echo "Expected ${wanted}, got ${got}: $*"; exit 1; }
}

expect original DESKTOP=off
expect original BLUECOSM_COMPOSITOR=original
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
