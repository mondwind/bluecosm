#!/usr/bin/env bash
set -ouex pipefail

# Optional CI-persisted DNF cache mounted outside /var/cache so it is not shadowed.
# Written as a temporary drop-in and removed by cleanup.sh so it never persists in the image.
if [[ -d /dnf-cache ]]; then
    install -d /etc/dnf/libdnf5.conf.d
    printf '[main]\ncachedir=/dnf-cache\nkeepcache=1\ncountme=false\n' > /etc/dnf/libdnf5.conf.d/99-ci-cache.conf
fi

cp -av /ctx/system_files/. /
cp -av /ctx/shell/. /
cp -av /ctx/brew/. /

### Packages
# just: runs the ujust commands
# jq: edits the signature policy below
# git: Homebrew needs it
# adw-gtk3-theme: gives older GNOME apps the shapes of the newer ones, for Bluecosm's desktop to colour
dnf5 install -y just jq git adw-gtk3-theme

# uupd: updates the system and Flatpaks in the background. It is not in Fedora,
# so its repository is enabled for this one package only.
dnf5 -y copr enable ublue-os/packages
dnf5 -y copr disable ublue-os/packages
dnf5 install -y --enablerepo=copr:copr.fedorainfracloud.org:ublue-os:packages uupd

/ctx/virtual-machines.sh

### Window manager
# Bluecosm's draws the title bars and lives under /usr/libexec/bluecosm, only placed on PATH inside
# the native Bluecosm session. /usr/bin/cosmic-comp stays untouched for the login screen and stock
# COSMIC. It has to be made from the version that COSMIC has here, or the two may not understand each other.
ours=$(< /ctx/comp/usr/libexec/bluecosm/cosmic-comp.version)
theirs=$(rpm -q --qf '%{VERSION}' cosmic-comp)
if [[ "${ours}" == "${theirs}" ]]; then
    cp -av /ctx/comp/. /
else
    echo "Bluecosm's window manager is for COSMIC ${ours}, and this is ${theirs}. See compositor/README.md"
    # Everybody would get this image by themselves, without the title bars and with the volume shown twice
    [[ "${ALLOW_COSMIC_COMPOSITOR:-}" == true ]] || exit 1
    echo "WARNING: This image has COSMIC's own window manager, as asked"
fi

### Homebrew
# Unpacks itself at the first start. uupd does the updates, so Homebrew's own timers
# stay off. The preset would switch them on at the first start of a new installation.
rm /usr/lib/systemd/system-preset/01-homebrew.preset
systemctl enable brew-setup.service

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

### Default wallpaper
# Fedora's defaults for COSMIC name pictures that it doesn't ship, and one has a typo
# (#true). With no picture, cosmic-bg never draws its surface, and a wallpaper chosen
# later fades in on top of it unseen until the next login.
cosmic=/usr/share/cosmic/com.system76.CosmicBackground
sed -i 's|Path(".*")|Path("/usr/share/backgrounds/default-dark.jxl")|' "${cosmic}.Dark/v1/all"
sed -i 's|Path(".*")|Path("/usr/share/backgrounds/default.jxl")|' "${cosmic}.Light/v1/all"
sed -i 's|#true|true|' "${cosmic}/v1/all"

### Apps come from Flathub and FlatPark, not Fedora's own Flatpak repository
# Flatpak adds the sources in /usr/share/flatpak/remotes.d to the system by itself. They are in system_files,
# so that their signing keys only change when someone looked at it.
if [[ -f /usr/lib/systemd/system/flatpak-add-fedora-repos.service ]]; then
    systemctl disable flatpak-add-fedora-repos.service
    systemctl mask flatpak-add-fedora-repos.service
fi
# Bazaar and Blueshell come from there too, soon after the first start. The image can't hold Flatpaks.
systemctl enable bluecosm-store.timer

### Updates need /boot at shutdown
# On some disk layouts, systemd puts an automount over /boot. It takes /boot away at shutdown before
# bootc has written its update, so updates never apply. This doesn't touch a /boot from /etc/fstab.
# In /etc, because that comes before whatever systemd generates.
ln -s /dev/null /etc/systemd/system/boot.automount

### Automatic updates: uupd replaces the timers of rpm-ostree and bootc
if [[ -f /usr/lib/systemd/system/rpm-ostreed-automatic.timer ]]; then
    systemctl disable rpm-ostreed-automatic.timer
fi
# It would restart the computer by itself
systemctl mask bootc-fetch-apply-updates.timer
systemctl enable uupd.timer

# After all other packages
/ctx/rust.sh

### Home folders in /var/home
# As Bluefin does. After the last packages, because they can bring a newer SELinux policy, which undoes this.
sed -i 's|^/var/home[[:space:]]\+/home$|/home /var/home|' \
    /etc/selinux/targeted/contexts/files/file_contexts.subs_dist
