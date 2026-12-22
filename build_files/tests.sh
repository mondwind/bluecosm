#!/usr/bin/env bash
# Stops the build when something step 1 relies on is missing.
set -ouex pipefail

rpm -q just uupd cosmic-session cosmic-greeter
systemctl is-enabled uupd.timer
systemctl is-enabled cosmic-greeter.service
ujust --list
test -s /usr/share/flatpak/remotes.d/flathub.flatpakrepo
policy=/etc/containers/policy.json
[[ -f "${policy}" ]] || policy=/usr/share/containers/policy.json
jq -e '.transports.docker["ghcr.io/mondwind/bluecosm"][0].type == "sigstoreSigned"' "${policy}"
# bootc switch --enforce-container-sigpolicy needs a default that is not "accept anything"
jq -e '.default[0].type == "reject"' "${policy}"
jq -e '.transports.docker[""][0].type == "insecureAcceptAnything"' "${policy}"
