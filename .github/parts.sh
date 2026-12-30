#!/usr/bin/env bash
# The parts of the image that are built on their own: the desktop/helpers workspace and the window manager.
# Each one is published under the hash of what it is made from, so the image always gets those of its own
# commit, and only one that changed is built again.
#
#   parts.sh tag <part> <version of COSMIC>     the tag that this commit's part has
#   parts.sh missing <version of COSMIC>        those that aren't published yet, as JSON
#   parts.sh digest <part> <version of COSMIC>  where exactly it is published. Fails if it isn't, or not signed
#   parts.sh folder <part>
#   parts.sh context <part>
#   parts.sh containerfile <part>
set -euo pipefail

cd "$(dirname "$(realpath "$0")")/.."
registry="${IMAGE_REGISTRY:-ghcr.io/mondwind}"

folder() {
    case "$1" in
        shell) echo shell ;;
        comp) echo compositor ;;
        *) echo "There is no part $1" >&2; return 2 ;;
    esac
}

context() {
    case "$1" in
        shell) echo . ;;
        comp) echo compositor ;;
        *) echo "There is no part $1" >&2; return 2 ;;
    esac
}

containerfile() {
    case "$1" in
        shell) echo shell/Containerfile ;;
        comp) echo compositor/Containerfile ;;
        *) echo "There is no part $1" >&2; return 2 ;;
    esac
}

# Everything that a part is made from. What several parts share goes here too, such as a workspace's Cargo.lock.
inputs() {
    case "$1" in
        shell) printf '%s\n' Cargo.toml Cargo.lock clippy.toml crates i18n shell ;;
        comp) echo compositor ;;
        *) echo "There is no part $1" >&2; return 2 ;;
    esac
}

tag() {
    local hash path paths
    mapfile -t paths < <(inputs "$1")
    [[ ${#paths[@]} -gt 0 ]] || return 2
    # A path that isn't there would leave the hash as it is, so it stops
    for path in "${paths[@]}"; do git rev-parse --verify --quiet "HEAD:${path}" > /dev/null || return; done
    hash=$(git ls-tree HEAD -- "${paths[@]}" | git hash-object --stdin)
    # The window manager is a different one for each version of COSMIC
    if [[ "$1" == comp ]]; then
        [[ "$2" =~ ^[A-Za-z0-9._-]+$ ]] || { echo "COSMIC has no version like $2" >&2; return 2; }
        hash+="-$2"
    fi
    echo "tree-${hash}"
}

digest() {
    # Bash doesn't stop at errors in here when it is part of a condition, so each one does it by hand
    local image this exact
    image="${registry,,}/bluecosm-$1"
    this=$(tag "$1" "$2") || return
    exact=$(skopeo inspect --no-tags --format '{{.Digest}}' "docker://${image}:${this}" 2> /dev/null) || return
    # The exact image and not the tag, which could move in between
    cosign verify --new-bundle-format=false --key cosign.pub "${image}@${exact}" > /dev/null 2>&1 || return
    echo "${image}@${exact}"
}

missing() {
    local part found=()
    for part in shell comp; do
        # One that can't be reached or isn't signed is built again, which only takes longer
        digest "${part}" "$1" > /dev/null || found+=("${part}")
    done
    jq -cn '$ARGS.positional' --args "${found[@]}"
}

case "${1:-}" in
    folder | context | containerfile | tag | digest | missing) "$@" ;;
    *) echo "Say tag, digest, missing, folder, context or containerfile" >&2; exit 2 ;;
esac
