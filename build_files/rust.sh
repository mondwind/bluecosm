#!/usr/bin/env bash
# Rust tools: uutils in place of GNU coreutils, sudo-rs in place of sudo, and a few
# command-line tools. Runs after every other package, because it replaces files that
# belong to Fedora's packages.
set -ouex pipefail

dnf5 install -y uutils-coreutils sudo-rs
dnf5 install -y eza bat ripgrep fd-find zoxide

### uutils
# Fedora installs uutils as uu_ls, uu_cp and so on, next to GNU's ls and cp. The GNU
# programs go and their names point to uutils. The coreutils package itself stays
# listed as installed, because other packages depend on it.
#
# GNU's cp stays: bootupd copies the bootloader to the EFI partition with `cp -rp`,
# and uutils 0.9 fails there ("Operation not supported"), because FAT has no access
# control lists. Without it Bluecosm can't be installed. GNU's mv and rm stay too, as
# in Ubuntu 26.04: files that change while they work could mislead the ones of uutils.
# uutils' own are uu_cp, uu_mv and uu_rm.
mapfile -t gnu < <(rpm -qa 'coreutils*' | xargs rpm -ql | grep -E '^/usr/s?bin/' |
    grep -vE '/(coreutils|cp|mv|rm)$' | sort -u)
missing=()
for file in "${gnu[@]}"; do
    [[ -x "/usr/bin/uu_${file##*/}" ]] || missing+=("${file##*/}")
done
if [[ ${#gnu[@]} -eq 0 || ${#missing[@]} -gt 0 ]]; then
    echo "uutils can't replace GNU coreutils. Missing commands: ${missing[*]:-could not list the GNU ones}"
    exit 1
fi
# By its uu_ name, because ln is among the commands being replaced
# Relative links, because bootc's lint takes absolute ones as leading out of the image
for file in "${gnu[@]}"; do
    /usr/bin/uu_ln -sf "uu_${file##*/}" "${file}"
done
rm -rf /usr/bin/coreutils /usr/libexec/coreutils

### sudo-rs
# Moved and not linked, so that they get the security labels of the real names.
# sudo's own package stays for /etc/sudoers and its PAM settings. run0 comes with
# systemd and is the way back in if sudo-rs breaks.
for name in sudo su visudo; do
    mv -f "/usr/bin/${name}-rs" "/usr/bin/${name}"
    ln -s "${name}" "/usr/bin/${name}-rs"
done
chown root:root /usr/bin/sudo /usr/bin/su /usr/bin/visudo
chmod 4755 /usr/bin/sudo /usr/bin/su
chmod 755 /usr/bin/visudo
ln -sf sudo /usr/bin/sudoedit
rm -rf /usr/bin/cvtsudoers /usr/bin/sudoreplay /usr/libexec/sudo
