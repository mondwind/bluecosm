#!/usr/bin/env bash
# Remove transient build and RPM state before linting and committing layers.
set -ouex pipefail

rm -rf /var/lib/rpm-state /var/cache/libdnf5/* /tmp/*
