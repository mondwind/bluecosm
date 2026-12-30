#!/usr/bin/env bash
# Stops the build when something step 1 relies on is missing.
set -ouex pipefail

rpm -q just uupd cosmic-session cosmic-greeter
# A new installation goes by the preset at its first start, which is the last column
for unit in uupd.timer brew-setup.service bluecosm-store.timer; do
    systemctl list-unit-files --no-legend "${unit}" | awk '{print $2, $3}' | grep -x 'enabled enabled'
done
for unit in brew-update.timer brew-upgrade.timer; do
    systemctl list-unit-files --no-legend "${unit}" | awk '{print $2, $3}' | grep -x 'disabled disabled'
done
[[ "$(systemctl is-enabled bootc-fetch-apply-updates.timer || true)" == masked ]]
# Home folders are in /var/home, and get their security labels there
grep -xE '/home[[:space:]]+/var/home' /etc/selinux/targeted/contexts/files/file_contexts.subs_dist
systemctl is-enabled cosmic-greeter.service
ujust --list
# Flatpak takes both app sources from the image
flatpak_dir=$(mktemp -d)
sources=$(FLATPAK_SYSTEM_DIR="${flatpak_dir}/flatpak" flatpak remotes --system --columns=name,url)
grep -P '^flathub\thttps://dl.flathub.org/repo/$' <<< "${sources}"
grep -P '^flatpark\thttps://dl.flatpark.org/$' <<< "${sources}"
# Their files hold only the published keys. FlatPark has the current one and its successor:
# https://github.com/flatpark/flatpark/blob/main/docs/reference/signing-key-rotation.md
keys_of() {
    sed -n 's/^GPGKey=//p' "/usr/share/flatpak/remotes.d/$1.flatpakrepo" | base64 -d |
        GNUPGHOME="${flatpak_dir}" gpg --show-keys --with-colons |
        awk -F: '$1 == "pub" {pub = 1} $1 == "fpr" && pub {print $10; pub = 0}' | sort | paste -sd' '
}
[[ "$(keys_of flathub)" == 6E5C05D979C76DAF93C081354184DD4D907A7CAE ]]
[[ "$(keys_of flatpark)" == "A2A6AE245C8B2FC3A5CCCC5487283E7A6DFC22BC C7907AB1A4C3CF08614A882FCB843F54736642EF" ]]
rm -rf "${flatpak_dir}"
# The app store and the terminal
for app in io.github.kolunmi.Bazaar org.tunaos.blueshell; do
    grep -Fx "[Flatpak Preinstall ${app}]" /usr/share/flatpak/preinstall.d/bluecosm.preinstall
done
systemd-tmpfiles --create --dry-run /usr/lib/tmpfiles.d/bluecosm-bazaar.conf
test -s /usr/share/bluecosm/bazaar/override
test -s /etc/bazaar/bazaar.yaml
policy=/etc/containers/policy.json
[[ -f "${policy}" ]] || policy=/usr/share/containers/policy.json
jq -e '.transports.docker["ghcr.io/mondwind/bluecosm"][0].type == "sigstoreSigned"' "${policy}"
# bootc switch --enforce-container-sigpolicy needs a default that is not "accept anything"
jq -e '.default[0].type == "reject"' "${policy}"
jq -e '.transports.docker[""][0].type == "insecureAcceptAnything"' "${policy}"

### Privileged helpers (standalone Bluecosm app retired)
command -v pkexec
[[ ! -e /usr/bin/bluecosm ]]
helper=/usr/libexec/bluecosm/bluecosm-helper
for file in "${helper}" /usr/libexec/bluecosm-auto-login; do
    [[ "$(stat -c '%a %U' "${file}")" == "755 root" ]]
    libraries=$(ldd "${file}")
    [[ "${libraries}" != *"not found"* ]] || { echo "${libraries}"; exit 1; }
    for forbidden in libwayland libvulkan libflatpak; do
        [[ "${libraries}" != *"${forbidden}"* ]] || { echo "${file} unexpectedly links ${forbidden}"; exit 1; }
    done
done
# The helper runs as root, so anything but its fixed words must fail
if "${helper}" something-else; then
    echo "bluecosm-helper accepted an unknown action"
    exit 1
fi
test -s /usr/share/polkit-1/actions/io.github.mondwind.Bluecosm.policy

### Bluecosm's desktop, turned on per user by `ujust install-bluecosm-desktop`
for name in panel quick-settings settings saver; do
    test -x "/usr/bin/bluecosm-${name}"
done
desktop=(/usr/bin/bluecosm-* /usr/libexec/bluecosm-auto-login)
for file in "${desktop[@]}"; do
    [[ "$(stat -c '%a %U' "${file}")" == "755 root" ]]
    libraries=$(ldd "${file}")
    [[ "${libraries}" != *"not found"* ]] || { echo "${libraries}"; exit 1; }
done
# Libraries that the programs open while they run
for library in libwayland-client.so.0 libxkbcommon.so.0 libvulkan.so.1; do
    ldconfig -p | grep -F "${library}"
done
test -s /usr/share/polkit-1/actions/org.bluecosm.auto-login.policy
test -s /usr/share/polkit-1/rules.d/bluecosm-time-zone.rules
test -s /etc/geoclue/conf.d/90-bluecosm.conf
# Off for everybody until they turn it on
for name in panel saver; do
    [[ "$(systemctl --global is-enabled "bluecosm-${name}.service" || true)" == disabled ]]
done
# COSMIC's panel and dock come back when a session ends, so that an older version of the system has them
steps=(hide show)
if [[ -e /usr/lib/systemd/user/bluecosm-hand-back.service ]]; then
    grep -x 'Wants=bluecosm-hand-back.service' /usr/lib/systemd/user/bluecosm-panel.service
    steps+=(hide leave)
fi
# Its settings take the place of COSMIC's by the name of this file, so COSMIC has to keep it
entry=com.system76.CosmicSettings.desktop
test -s "/usr/share/applications/${entry}"
test -s "/usr/share/bluecosm/desktop/${entry}"
# What it gives to GNOME's apps
test -s /usr/share/icons/Bluecosm/index.theme
test -s /usr/share/icons/Bluecosm/symbolic/window-close-symbolic.svg
for theme in adw-gtk3 adw-gtk3-dark; do
    test -s "/usr/share/themes/${theme}/gtk-3.0/gtk.css"
done
command -v gsettings
fc-list | grep -F 'Adwaita Sans'
ujust --summary | grep -w install-bluecosm-desktop
ujust --summary | grep -w uninstall-bluecosm-desktop
# COSMIC's panel goes and comes back, and the dock stays
home=$(mktemp -d)
entries="${home}/.config/cosmic/com.system76.CosmicPanel/v1/entries"
for step in "${steps[@]}"; do
    HOME="${home}" /usr/libexec/bluecosm/cosmic-panel "${step}"
    cat "${entries}"
    grep '"Dock"' "${entries}"
    if [[ "${step}" == hide ]]; then
        ! grep '"Panel"' "${entries}" || exit 1
    else
        grep '"Panel"' "${entries}"
    fi
done
rm -r "${home}"
# The login screen and the lock screen of everybody else stay COSMIC's
if [[ -x /usr/bin/bluecosm-lock ]]; then
    [[ "$(realpath /usr/bin/cosmic-greeter)" == /usr/libexec/bluecosm/lock-screen ]]
    [[ "$(stat -c '%a %U' /usr/libexec/bluecosm/lock-screen)" == "755 root" ]]
    [[ -x /usr/libexec/bluecosm/cosmic-greeter && ! -L /usr/libexec/bluecosm/cosmic-greeter ]]
    # What it asks who may unlock
    test -s /usr/lib/pam.d/cosmic-greeter || test -s /etc/pam.d/cosmic-greeter
fi
# So do the notifications of everybody else
if [[ -x /usr/libexec/bluecosm/notifications ]]; then
    [[ "$(realpath /usr/bin/cosmic-notifications)" == /usr/libexec/bluecosm/notifications ]]
    [[ -x /usr/libexec/bluecosm/cosmic-notifications && ! -L /usr/libexec/bluecosm/cosmic-notifications ]]
fi

### Window manager
if [[ -e /usr/libexec/bluecosm/cosmic-comp ]]; then
    for file in /usr/bin/cosmic-comp /usr/libexec/bluecosm/{,original/}cosmic-comp; do
        [[ "$(stat -c '%a %U' "${file}")" == "755 root" ]]
    done
    bash -n /usr/bin/cosmic-comp
    libraries=$(ldd /usr/libexec/bluecosm/cosmic-comp)
    [[ "${libraries}" != *"not found"* ]] || { echo "${libraries}"; exit 1; }
else
    # COSMIC has another version, and its own window manager stays
    rpm -V --nomtime cosmic-comp
fi
# The login screen crashes for someone whose last session is gone, so this one stays in any case
test -s /usr/share/wayland-sessions/cosmic-original.desktop
# The login screen takes the first name, unless someone chose another
grep -h '^Name=' /usr/share/wayland-sessions/*.desktop | sort | head -n1 | grep -x 'Name=COSMIC'

### Updates
[[ "$(readlink /etc/systemd/system/boot.automount)" == /dev/null ]]

### Homebrew
# Unpack it with the same commands as brew-setup.service
mkdir /tmp/brew
tar --zstd -xf /usr/share/homebrew.tar.zst -C /tmp/brew
cp -R -n /tmp/brew/home/linuxbrew/.linuxbrew /tmp/brew/copy
[[ -L /tmp/brew/copy/bin/brew && -x /tmp/brew/copy/bin/brew ]]
rm -r /tmp/brew
command -v git

### Virtual machines
virsh --version
virt-install --version
qemu-system-x86_64 --version
test -s /usr/share/applications/virt-manager.desktop
# Everything is off, and stays off at the first start of a new installation, which
# goes by the preset in the last column
units=$(systemctl list-unit-files --no-legend 'virt*d.service' 'virt*d*.socket' 'libvirt*')
echo "${units}"
grep '^virtqemud.service' <<< "${units}"
if awk '$2 == "enabled" || $3 == "enabled"' <<< "${units}" | grep .; then
    echo "Virtual machine services are switched on"
    exit 1
fi
# The units that the app's switch turns on
for name in qemu network storage nodedev nwfilter secret interface; do
    grep "^virt${name}d.service" <<< "${units}"
    grep "^virt${name}d.socket" <<< "${units}"
done
# Accounts and folders that an installed system gets at its next start
folders=/usr/lib/tmpfiles.d/bluecosm-virtual-machines.conf
grep '^d /var/lib/libvirt/images ' "${folders}"
grep '^d /var/lib/libvirt/qemu .* qemu qemu ' "${folders}"
systemd-tmpfiles --create --dry-run "${folders}"
systemd-sysusers --dry-run
grep '192.168.150.1' /etc/libvirt/qemu/networks/autostart/default.xml

### Rust tools
# GNU coreutils' commands all lead to uutils, except cp, mv and rm; rust.sh says why
rpm -qa 'coreutils*' | xargs rpm -ql | grep -E '^/usr/s?bin/' | grep -vE '/(coreutils|cp|mv|rm)$' | while read -r file; do
    [[ "$(readlink "${file}")" == "uu_${file##*/}" && -x "${file}" ]] || { echo "${file} is not uutils"; exit 1; }
done
[[ ! -e /usr/bin/coreutils ]]
version=$(ls --version)
grep uutils <<< "${version}"
for name in cp mv rm; do
    "${name}" --version | grep 'GNU coreutils'
done
[[ "$(printf 'b\na\n' | sort | head -n1)" == a ]]
[[ "$(stdbuf -oL echo works)" == works ]]
[[ "$(date -u -d @0 +%Y-%m-%d)" == 1970-01-01 ]]

# sudo-rs says "sudo-rs" in its version and must be setuid root
sudo --version | grep sudo-rs
[[ "$(stat -c '%a %U' /usr/bin/sudo)" == "4755 root" ]]
[[ "$(stat -c '%a %U' /usr/bin/su)" == "4755 root" ]]
su --version 2>&1 | grep su-rs
sudoedit --version | grep sudo-rs
visudo -c
test -x /usr/bin/run0
# Only a warning, because PAM can behave differently in a build container
[[ "$(sudo -n id -u)" == 0 ]] || echo "WARNING: sudo didn't run in the build container"

command -v eza bat rg fd zoxide
# As a new user's terminal starts: ~/.bashrc loads /etc/bashrc, which loads profile.d
aliases=$(HOME=/etc/skel bash -ic 'alias ll cat; type -t z')
grep 'eza' <<< "${aliases}"
grep 'bat' <<< "${aliases}"
grep 'function' <<< "${aliases}"
# ls stays the usual one, because eza has other meanings for options such as -t
if HOME=/etc/skel bash -ic 'alias ls' | grep eza; then
    exit 1
fi

### Starship prompt, installed per user by `ujust install-starship`
bash -n /usr/share/bluecosm/starship/starship.sh
test -s /usr/share/bluecosm/starship/starship.toml
ujust --summary | grep -w install-starship
ujust --summary | grep -w uninstall-starship
