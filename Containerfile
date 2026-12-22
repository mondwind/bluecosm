# Overridden by `just build`, which passes the digest whose signature it checked.
ARG BASE_IMAGE="quay.io/fedora-remix-atomic-desktops-preview/cosmic:45"

# Build scripts and files, mounted during the build and not kept in the image
FROM scratch AS ctx
COPY build_files /
COPY system_files /system_files
COPY cosign.pub /cosign.pub
# The Bluecosm app, built from app/ by its own workflow
COPY --from=ghcr.io/mondwind/bluecosm-app:latest / /app

FROM ${BASE_IMAGE}

RUN --mount=type=bind,from=ctx,source=/,target=/ctx \
    --mount=type=cache,dst=/var/cache \
    --mount=type=cache,dst=/var/log \
    --mount=type=tmpfs,dst=/tmp \
    /ctx/build.sh

RUN bootc container lint
