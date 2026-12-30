#!/usr/bin/env bash
set -ouex pipefail

cp -av /ctx/system_files/. /
cp -av /ctx/app/. /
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

### Lock screen
# COSMIC's session starts its lock screen by name. This one starts Bluecosm's for those who turned on
# its desktop, and COSMIC's own for everybody else and for the login screen.
# A shell that was built before it had a lock screen leaves COSMIC's as it is.
if [[ -x /usr/libexec/bluecosm/lock-screen ]]; then
    mv /usr/bin/cosmic-greeter /usr/libexec/bluecosm/cosmic-greeter
    ln -s ../libexec/bluecosm/lock-screen /usr/bin/cosmic-greeter
fi

### Notifications
# In the same way, COSMIC's own step back while Bluecosm's panel receives them
if [[ -x /usr/libexec/bluecosm/notifications ]]; then
    mv /usr/bin/cosmic-notifications /usr/libexec/bluecosm/cosmic-notifications
    ln -s ../libexec/bluecosm/notifications /usr/bin/cosmic-notifications
fi

### Window manager
# Bluecosm's draws the title bars. It goes beside COSMIC's own, and a script starts one of them. It has to
# be made from the version that COSMIC has here, or the two may not understand each other.
ours=$(< /ctx/comp/usr/libexec/bluecosm/cosmic-comp.version)
theirs=$(rpm -q --qf '%{VERSION}' cosmic-comp)
if [[ "${ours}" == "${theirs}" ]]; then
    cp -av /ctx/comp/. /
    install -d /usr/libexec/bluecosm/original
    mv /usr/bin/cosmic-comp /usr/libexec/bluecosm/original/cosmic-comp
    mv /usr/libexec/bluecosm/start-compositor /usr/bin/cosmic-comp
else
    echo "Bluecosm's window manager is for COSMIC ${ours}, and this is ${theirs}. See compositor/README.md"
    # Everybody would get this image by themselves, without the title bars and with the volume shown twice
    [[ "${ALLOW_COSMIC_COMPOSITOR:-}" == true ]] || exit 1
    echo "WARNING: This image has COSMIC's own window manager, as asked"
    # The login screen crashes for someone whose last session is gone
    cp -av /ctx/comp/usr/share/wayland-sessions/. /usr/share/wayland-sessions/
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

/ctx/tests.sh
