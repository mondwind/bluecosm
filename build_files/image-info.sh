#!/usr/bin/env bash
# Stamp structured image metadata and customize /usr/lib/os-release while
# keeping ID and VERSION_ID intact for bootc-image-builder and Fedora tooling.
set -ouex pipefail

OS_RELEASE="/usr/lib/os-release"
IMAGE_INFO="/usr/share/bluecosm/image-info.json"

image_name="${IMAGE_NAME:-bluecosm}"
image_vendor="${IMAGE_VENDOR:-mondwind}"
image_tag="${IMAGE_TAG:-testing}"
sha_short="${SHA_HEAD_SHORT:-local}"
image_version="${VERSION:-${image_tag}}"
build_date="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

get_field() {
    local key="$1"
    sed -n "s/^${key}=//p" "${OS_RELEASE}" | head -n1 | tr -d "\"'"
}

base_id="$(get_field ID)"
fedora_version="$(get_field VERSION_ID)"
base_ostree_version="$(get_field OSTREE_VERSION)"
id_like="$(get_field ID_LIKE)"
ansi_color="$(get_field ANSI_COLOR)"
logo="$(get_field LOGO)"
cpe_name="$(get_field CPE_NAME)"
support_end="$(get_field SUPPORT_END)"

mkdir -p "$(dirname "${IMAGE_INFO}")"
jq -n \
    --arg name "${image_name}" \
    --arg vendor "${image_vendor}" \
    --arg ref "ostree-image-signed:docker://ghcr.io/${image_vendor}/${image_name}" \
    --arg tag "${image_tag}" \
    --arg version "${image_version}" \
    --arg commit "${sha_short}" \
    --arg fedora "${fedora_version}" \
    --arg base_ostree "${base_ostree_version}" \
    --arg build_date "${build_date}" \
    '{
        "image-name": $name,
        "image-vendor": $vendor,
        "image-ref": $ref,
        "image-tag": $tag,
        "image-version": $version,
        "commit": $commit,
        "fedora-version": $fedora,
        "base-ostree-version": $base_ostree,
        "build-date": $build_date
    }' > "${IMAGE_INFO}"

cat > "${OS_RELEASE}" << EOF
NAME="Bluecosm"
VERSION="${image_version} (COSMIC)"
RELEASE_TYPE="development"
ID="${base_id:-fedora-remix}"
ID_LIKE="${id_like:-fedora}"
VERSION_ID=${fedora_version:-45}
VERSION_CODENAME=""
PRETTY_NAME="Bluecosm (${image_version})"
ANSI_COLOR="${ansi_color:-0;38;2;60;110;180}"
LOGO="${logo:-fedora-logo-icon}"
CPE_NAME="${cpe_name:-cpe:/o:fedora-remix:cosmic:${fedora_version:-45}}"
DEFAULT_HOSTNAME="bluecosm"
HOME_URL="https://github.com/${image_vendor}/${image_name}"
DOCUMENTATION_URL="https://github.com/${image_vendor}/${image_name}/blob/main/README.md"
SUPPORT_URL="https://github.com/${image_vendor}/${image_name}/issues"
BUG_REPORT_URL="https://github.com/${image_vendor}/${image_name}/issues"
SUPPORT_END=${support_end}
VARIANT="COSMIC (Bluecosm)"
VARIANT_ID="bluecosm"
BUILD_ID="${sha_short}"
IMAGE_ID="${image_name}"
IMAGE_VERSION="${image_version}"
OSTREE_VERSION='${base_ostree_version}'
EOF
