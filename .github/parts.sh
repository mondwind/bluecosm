#!/usr/bin/env bash
# The parts of the image that are built on their own: the app, the desktop and the window manager. Each one is
# published under the hash of its folder, so the image always gets those of its own commit, and only a folder that
# changed is built again.
#
#   parts.sh tag <part> <version of COSMIC>    the tag that this commit's part has
#   parts.sh missing <version of COSMIC>       those that aren't published yet, as JSON
#   parts.sh folder <part>
set -euo pipefail

cd "$(dirname "$(realpath "$0")")/.."
registry="${IMAGE_REGISTRY:-ghcr.io/mondwind}"

folder() {
    case "$1" in
        app | shell) echo "$1" ;;
        comp) echo compositor ;;
        *) echo "There is no part $1" >&2; return 2 ;;
    esac
}

tag() {
    local hash
    hash=$(git rev-parse "HEAD:$(folder "$1")")
    # The window manager is a different one for each version of COSMIC
    if [[ "$1" == comp ]]; then
        [[ "$2" =~ ^[A-Za-z0-9._-]+$ ]] || { echo "COSMIC has no version like $2" >&2; return 2; }
        hash+="-$2"
    fi
    echo "tree-${hash}"
}

missing() {
    local part this found=()
    for part in app shell comp; do
        this=$(tag "${part}" "$1")
        # One that can't be reached is built again, which only takes longer
        skopeo inspect --no-tags "docker://${registry,,}/bluecosm-${part}:${this}" > /dev/null 2>&1 || found+=("${part}")
    done
    jq -cn '$ARGS.positional' --args "${found[@]}"
}

case "${1:-}" in
    folder | tag | missing) "$@" ;;
    *) echo "Say tag, missing or folder" >&2; exit 2 ;;
esac
