# Overridden by `just build`, which passes the digest whose signature it checked.
ARG BASE_IMAGE="quay.io/fedora-remix-atomic-desktops-preview/cosmic:45"

# Build scripts and files, mounted during the build and not kept in the image
FROM scratch AS ctx
COPY build_files /
COPY system_files /system_files
COPY cosign.pub /cosign.pub
# The Bluecosm app, built from app/. GitHub replaces "latest" with the one of the same commit,
# and so does tools/vm.sh. That holds for the next two as well.
COPY --from=ghcr.io/mondwind/bluecosm-app:latest / /app
# Bluecosm's desktop, built from shell/
COPY --from=ghcr.io/mondwind/bluecosm-shell:latest / /shell
# COSMIC's window manager with Bluecosm's title bars, built from compositor/
COPY --from=ghcr.io/mondwind/bluecosm-comp:latest / /comp
# Homebrew, packed by Universal Blue: https://github.com/ublue-os/brew
# The digest only fixes the version it starts with. Homebrew updates itself after that.
COPY --from=ghcr.io/ublue-os/brew:latest@sha256:f125ff47eccf26582d808605a6ec432e9c26fd1a98f1f45658fcd29e683abd4b /system_files /brew

FROM ${BASE_IMAGE}

# "true" builds an image with COSMIC's own window manager if Bluecosm's is for another version of COSMIC.
# Otherwise that stops the build. See compositor/README.md.
ARG ALLOW_COSMIC_COMPOSITOR=""

RUN --mount=type=bind,from=ctx,source=/,target=/ctx \
    --mount=type=cache,dst=/var/cache \
    --mount=type=cache,dst=/var/log \
    --mount=type=tmpfs,dst=/tmp \
    /ctx/build.sh

RUN bootc container lint
