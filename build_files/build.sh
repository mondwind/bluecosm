#!/usr/bin/env bash
set -ouex pipefail

cp -av /ctx/system_files/. /
cp -av /ctx/app/. /

### Packages
# just: runs the ujust commands
# jq: edits the signature policy below
dnf5 install -y just jq

# uupd: updates the system and Flatpaks in the background. It is not in Fedora,
# so its repository is enabled for this one package only.
dnf5 -y copr enable ublue-os/packages
dnf5 -y copr disable ublue-os/packages
dnf5 install -y --enablerepo=copr:copr.fedorainfracloud.org:ublue-os:packages uupd

### Signatures
# Accept Bluecosm and its base image only when they are signed with the right key.
# bootc's --enforce-container-sigpolicy refuses a policy whose default accepts
# everything, so the default is "reject" and each source other than the signed
# ones is allowed by name, as Aurora does.
install -Dm644 /ctx/cosign.pub /usr/lib/pki/containers/bluecosm.pub
policy=/etc/containers/policy.json
[[ -f "${policy}" ]] || policy=/usr/share/containers/policy.json
jq '
  def signed(key): [{
    type: "sigstoreSigned",
    keyPath: ("/usr/lib/pki/containers/" + key),
    signedIdentity: {type: "matchRepository"}
  }];
  .default = [{type: "reject"}]
  | reduce ("docker", "docker-daemon", "docker-archive", "atomic", "containers-storage",
      "dir", "oci", "oci-archive", "tarball") as $source
      (.; .transports[$source][""] //= [{type: "insecureAcceptAnything"}])
  | .transports.docker["ghcr.io/mondwind/bluecosm"] = signed("bluecosm.pub")
  | .transports.docker["quay.io/fedora-remix-atomic-desktops-preview"]
      = signed("quay.io-fedora-remix-atomic-desktops-preview.pub")
' "${policy}" > /tmp/policy.json
install -m644 /tmp/policy.json "${policy}"

### Apps come from Flathub and FlatPark, not Fedora's own Flatpak repository
# Flatpak adds the sources in this folder to the system by itself
install -d /usr/share/flatpak/remotes.d
curl -fsSL --retry 3 -o /usr/share/flatpak/remotes.d/flathub.flatpakrepo \
    https://dl.flathub.org/repo/flathub.flatpakrepo
curl -fsSL --retry 3 -o /usr/share/flatpak/remotes.d/flatpark.flatpakrepo \
    https://dl.flatpark.org/flatpark.flatpakrepo
if [[ -f /usr/lib/systemd/system/flatpak-add-fedora-repos.service ]]; then
    systemctl disable flatpak-add-fedora-repos.service
    systemctl mask flatpak-add-fedora-repos.service
fi

### Automatic updates: uupd replaces rpm-ostree's own timer
if [[ -f /usr/lib/systemd/system/rpm-ostreed-automatic.timer ]]; then
    systemctl disable rpm-ostreed-automatic.timer
fi
systemctl enable uupd.timer

# After all other packages
/ctx/rust.sh

/ctx/tests.sh
