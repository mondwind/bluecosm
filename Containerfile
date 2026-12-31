# Overridden by `just build` and CI, which resolve and Cosign-verify the digest
# (pass SKIP_BASE_VERIFY=1 for local unverified builds).
ARG BASE_IMAGE="quay.io/fedora-remix-atomic-desktops-preview/cosmic:45"

# Build scripts and files, mounted during the build and not kept in the image
FROM scratch AS ctx
COPY build_files /
COPY system_files /system_files
COPY cosign.pub /cosign.pub
# Bluecosm's desktop and helpers, built from the root Cargo workspace via shell/Containerfile.
# GitHub replaces "latest" with the one of the same commit, and so does tools/vm.sh.
COPY --from=ghcr.io/mondwind/bluecosm-shell:latest / /shell
# COSMIC's window manager with Bluecosm's title bars, built from compositor/
COPY --from=ghcr.io/mondwind/bluecosm-comp:latest / /comp
# Homebrew, packed by Universal Blue: https://github.com/ublue-os/brew
# The digest only fixes the version it starts with. Homebrew updates itself after that.
COPY --from=ghcr.io/ublue-os/brew:latest@sha256:f125ff47eccf26582d808605a6ec432e9c26fd1a98f1f45658fcd29e683abd4b /system_files /brew

FROM ${BASE_IMAGE}

ARG IMAGE_NAME="bluecosm"
ARG IMAGE_VENDOR="mondwind"
ARG IMAGE_TAG="testing"
ARG SHA_HEAD_SHORT=""
ARG VERSION=""
# "true" builds an image with COSMIC's own window manager if Bluecosm's is for another version of COSMIC.
# Otherwise that stops the build. See compositor/README.md.
ARG ALLOW_COSMIC_COMPOSITOR=""

# Online build phase: packages, overlays, compositor, and system configuration.
RUN --mount=type=bind,from=ctx,source=/,target=/ctx \
    --mount=type=cache,dst=/var/cache \
    --mount=type=cache,dst=/var/log \
    --mount=type=tmpfs,dst=/tmp \
    --mount=type=tmpfs,dst=/run \
    /ctx/build.sh

# Offline finalization phase: metadata stamping, cleanup, and invariant tests.
RUN --network=none \
    --mount=type=bind,from=ctx,source=/,target=/ctx \
    --mount=type=tmpfs,dst=/tmp \
    --mount=type=tmpfs,dst=/run \
    /ctx/image-info.sh \
    && /ctx/cleanup.sh \
    && /ctx/tests.sh

RUN --network=none \
    --mount=type=tmpfs,dst=/run \
    bootc container lint --fatal-warnings --no-truncate
