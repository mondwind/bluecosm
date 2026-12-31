#!/usr/bin/env bash
# Remove transient build and RPM state before linting and committing layers.
set -ouex pipefail

rm -rf /etc/dnf/libdnf5.conf.d/99-ci-cache.conf /var/lib/dnf/repos /var/lib/rpm-state /var/cache/libdnf5/* /tmp/*
