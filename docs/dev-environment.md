# Bluecosm dev environment (Fedora 45)

A from-scratch recipe for working on Bluecosm: the code and its tools live in a
**toolbox built from a Containerfile**, the project notes live in an **Obsidian
vault** on the host, and both are reachable from the host, from inside the
toolbox, and by Claude.

Run the steps top to bottom on a fresh machine. Each block says where it runs:
**host** (a normal terminal) or **toolbox** (after `toolbox enter bluecosm`).

## Layout

| What | Where | Why there |
| - | - | - |
| Repository | `~/Projects/bluecosm/` | Code only. `git clean` and branch switches never touch anything else. |
| Obsidian vault | `~/Vaults/Bluecosm/` | Outside the repo, so notes never show up in `git status` and `git clean -fdx` can't delete them. |
| Toolbox Containerfile | `~/Projects/bluecosm/tools/toolbox/Containerfile` | Versioned with the code. The one at the top of the repo builds the OS itself. |
| Signing key | `~/.config/bluecosm-signing/` | Outside the repo, so the private key can't be committed by accident. |
| Built OS images | The host's podman storage | Shared by the host and the toolbox. |
| Rust toolchain | `~/.rustup/`, `~/.cargo/` | Per user, shared with Arachne, survives rebuilding the toolbox. |
| Claude Code | `~/.local/bin/claude`, `~/.claude/` | Same binary and settings on the host and in the toolbox. |

A toolbox shares your home folder with the host at the same paths. Nothing
needs mounting.

### What runs where

| Task | Where | Why |
| - | - | - |
| Editing, git, script checks, Rust | toolbox | All the tools are there. |
| `just build` (the OS image) | toolbox | `podman` in the toolbox is a small wrapper that runs the host's podman. |
| `just build-qcow2`, `just build-iso` | **host** | They need `sudo podman`, and `sudo` in a toolbox is not root on the host. |
| Test VMs (Virtual Machine Manager) | **host** | They use the host's KVM. |

## 1. Host packages

**host**

```sh
sudo dnf install -y toolbox podman git gh just jq flatpak \
  virt-manager virt-install libvirt-daemon-kvm passt
flatpak remote-add --if-not-exists --user flathub https://dl.flathub.org/repo/flathub.flatpakrepo
ls -l /dev/kvm      # must exist to run VMs; if not, turn on virtualization in the BIOS
df -h ~ /var        # images are large, and a test VM's disk can grow to 64 GB
```

## 2. Folders and the repository

**host**

```sh
mkdir -p ~/Projects ~/Vaults/Bluecosm
git clone https://github.com/mondwind/bluecosm.git ~/Projects/bluecosm
```

**Only while the repo is still empty:** unpack the step 1 draft into it. Commit
nothing yet, because the first push starts a build that needs the signing key
from step 5.

```sh
tar -xzf ~/Downloads/bluecosm-step1-draft.tar.gz --strip-components=1 -C ~/Projects/bluecosm
```

## 3. Build the toolbox

The Containerfile is in the repo at `tools/toolbox/Containerfile`. It starts
from Fedora's official `fedora-toolbox:45` image and adds:

- **Image work:** `just`, ShellCheck, `shfmt`, `yamllint`, `skopeo` and
  `cosign`, plus the wrapper that reaches the host's podman.
- **COSMIC apps:** compilers, libcosmic's Linux libraries, Vulkan with Mesa
  drivers, and `rustup`. These are for the Bluecosm app and Isle.
- **Everyday tools:** `git`, `gh`, `ripgrep`, `jq`, `xdg-utils`.

**host**

```sh
cd ~/Projects/bluecosm
podman build -t localhost/bluecosm-toolbox:45 tools/toolbox
toolbox create --image localhost/bluecosm-toolbox:45 bluecosm
toolbox enter bluecosm
```

Check that the toolbox reaches the host's podman. The list should include
`localhost/bluecosm-toolbox`:

**toolbox**

```sh
podman images
```

To rebuild after changing the Containerfile (your files and the Rust toolchain
live in `$HOME`, so nothing is lost):

**host**

```sh
toolbox rm -f bluecosm
podman build --pull -t localhost/bluecosm-toolbox:45 ~/Projects/bluecosm/tools/toolbox
toolbox create --image localhost/bluecosm-toolbox:45 bluecosm
```

Do the same every few weeks to pick up Fedora updates (`--pull` refreshes the
base image), or run `sudo dnf upgrade` inside the toolbox in between.

## 4. GitHub

The toolbox shares your home folder and the host's keyring, so one login covers
both. If you're already logged in from Arachne, skip `gh auth login`.

**toolbox**

```sh
gh auth status
gh auth login          # only if the line above says you're not logged in
gh auth refresh -h github.com -s workflow   # lets you push changes to the build workflows
gh auth setup-git      # lets git push over HTTPS with the same login
```

Tell git who you are. The repo is public, so this uses GitHub's private
"noreply" address instead of your real email:

**toolbox**

```sh
git config --global user.name "$(gh api user --jq .login)"
git config --global user.email "$(gh api user --jq '"\(.id)+\(.login)@users.noreply.github.com"')"
```

If the toolbox still can't see the host's login, use the `gh` wrapper from step
7 of the Arachne guide.

Don't put a token in `GH_TOKEN` in `~/.bashrc` to make this work: that file is
read by every shell and every tool, and the keyring is the safer place.

## 5. Signing key (once per project)

GitHub signs each image with the private key, and your PC accepts only images
that match the public one. Do this once for the project, not on each machine.
The password is empty because the build workflow can't type one.

**toolbox**

```sh
mkdir -p -m 700 ~/.config/bluecosm-signing
cd ~/.config/bluecosm-signing
COSIGN_PASSWORD="" cosign generate-key-pair
gh secret set SIGNING_SECRET --repo mondwind/bluecosm < cosign.key
cp cosign.pub ~/Projects/bluecosm/cosign.pub
```

- `cosign.pub` belongs in the repo. The image doesn't build without it.
- `cosign.key` is private. Never commit it, paste it in a chat or put it in the
  vault.
- Keep a copy of `cosign.key` in your password manager. GitHub won't show a
  secret again, and installed systems reject updates signed with a new key.

## 6. Check and build the image

**toolbox**

```sh
cd ~/Projects/bluecosm
just check       # Justfile and ujust syntax
just lint        # ShellCheck on the build scripts
just build       # builds localhost/bluecosm:testing
```

The first build downloads the whole COSMIC base image, so it takes a while.
Later builds reuse it.

`just build` doesn't check the base image's signature. The GitHub workflow
does. To check it by hand:

**toolbox**

```sh
cosign verify --new-bundle-format=false \
  --key system_files/usr/lib/pki/containers/quay.io-fedora-remix-atomic-desktops-preview.pub \
  quay.io/fedora-remix-atomic-desktops-preview/cosmic:45
```

### First push (only while the repo is empty)

This starts the first build on GitHub and publishes the files. Make sure
`cosign.key` is not in the list that `git status` prints.

**toolbox**

```sh
cd ~/Projects/bluecosm
git add -A && git status
git commit -m "Start Bluecosm"
git push -u origin main
```

Follow the build on the repo's **Actions** page. When it is done, the image is at
`ghcr.io/mondwind/bluecosm:testing`. The package should be public, like the repo.
If it isn't, make it public in its settings, or a VM or PC can't download it
without a login.

## 7. Try it in a VM

Everything in this step runs on the **host**. If your prompt starts with `⬢`,
you're still in the toolbox: type `exit` first.

Turn the image from step 6 into a VM disk. This asks for your password:

**host**

```sh
cd ~/Projects/bluecosm
just build-qcow2
```

Set up the VM once, then open it in Virtual Machine Manager:

**host**

```sh
virt-install --connect qemu:///session --name bluecosm \
  --memory 8192 --vcpus 4 --cpu host-passthrough \
  --osinfo detect=on,require=off --boot uefi --import \
  --disk ~/Projects/bluecosm/output/qcow2/disk.qcow2,bus=virtio \
  --network passt,model=virtio --graphics spice --video virtio --noautoconsole
virt-manager --connect qemu:///session --show-domain-console bluecosm
```

Log in as `test` with the password `test`. That user exists only in the VM disk.
You can ignore the warning about osinfo detection.

To copy text out of the VM, open its text console in a host terminal. Press Enter
to get the login prompt, and Ctrl+] to leave:

**host**

```sh
virsh --connect qemu:///session console bluecosm
```

To change the VM's settings, remove it and run `virt-install` again. The disk
stays. Run these one at a time; `destroy` only switches the VM off:

**host**

```sh
virsh --connect qemu:///session destroy bluecosm
virsh --connect qemu:///session undefine bluecosm --nvram
```

### After changing the image

Shut the VM down first, because the rebuild replaces its disk and everything on
it. `rebuild-qcow2` runs `just build` for you:

**host**

```sh
cd ~/Projects/bluecosm
just rebuild-qcow2
virsh --connect qemu:///session start bluecosm
```

### Testing updates and rollback

A VM made this way remembers where its image came from: `localhost`, meaning
your own podman. Inside the VM nothing answers there, so `sudo bootc upgrade`
fails with `443 connection refused`, and automatic updates fail too. Point the VM
at the published image once:

**inside the VM**

```sh
sudo bootc switch --enforce-container-sigpolicy ghcr.io/mondwind/bluecosm:testing
systemctl reboot
```

From then on `sudo bootc upgrade` and `ujust update` work. To test going back,
run `ujust rollback` and restart. The version you return to is the local one, so
you need the switch again after that. Each `just rebuild-qcow2` also resets it.

A system installed from the ISO follows the published image from the start and
doesn't need this.

### Other ways to run it

- `just run-vm-qcow2` runs the same disk without Virtual Machine Manager. The
  terminal shows only a text console; the desktop is in your browser at the
  `localhost` address it prints. Never run both VMs at once, because they share
  one disk.
- `just build-iso` and `just run-vm-iso` test the installer.

If something fails:

- **`dbus-launch` or `sudoif failed` during `just build-qcow2`:** you're in the
  toolbox. Run it on the host.
- **`requested repository not found: for distribution "fedora-remix-45"` during
  `just build-iso`:** the ISO builder is too new. Versions from 24 November 2026
  on don't recognize our base's name ([bug report](https://github.com/osbuild/image-builder/issues/2866)).
  `BIB_IMAGE` in `image-template.env` is pinned to an older one; go back to
  `:latest` once the bug is fixed.
- **`There are no enabled repositories` during `just build-iso`:** Fedora 45 moved
  its repository files to `/usr/share/dnf5/repos.d`, and the ISO builder looks
  only in `/etc/yum.repos.d`. The recipe works around it with a helper image from
  `tools/iso-repos`. That image never ends up on an installed system.
- **A D-Bus error from `podman` in the toolbox:** the wrapper
  needs your desktop session. Leave the toolbox and enter it again from a normal
  terminal, not over SSH.
- **No network in the VM:** check that it was created with `--network passt`. The
  older `--network user` mode didn't work here. Test with
  `curl -I https://1.1.1.1`.
- **"Disk is already in use by other guests":** a VM with that disk still exists.
  Remove it with the two commands above.
- **`/dev/kvm` errors:** see the check in step 1.
- **Disk full:** `podman image prune` clears old builds. The VM steps keep a
  second copy for root, which `sudo podman image prune` clears.

## 8. Rust (needed for the Bluecosm app and Isle)

You can leave this until step 4 of the build order. If Rust is already set up
for Arachne, skip the first line.

**toolbox**

```sh
rustup-init -y --default-toolchain none --no-modify-path
source /etc/profile.d/bluecosm-rust.sh   # or open a new shell
rustup toolchain install stable
rustup default stable                    # a repo's rust-toolchain.toml still wins
vulkaninfo --summary                     # should list the Intel GPU, not only llvmpipe
```

### The Bluecosm app

**toolbox**

```sh
cd ~/Projects/bluecosm/app
cargo test
cargo run --bin bluecosm
```

If the build says it can't find `flatpak`, rebuild the toolbox as in step 3: the app
needs a library that older toolboxes don't have.

In the toolbox the window opens but says "The system status isn't known": the app
needs its helper and polkit rules, which only exist on an installed Bluecosm. That
is enough to work on how it looks.

The OS image doesn't build the app. It copies the one GitHub published from `main`,
so a change to the app reaches the image after it is merged and the image is built
again: every Monday, or by running **Build container image** by hand.

## 9. Obsidian and the vault

**host**

```sh
flatpak install --user -y flathub md.obsidian.Obsidian
flatpak override --user --filesystem=~/Vaults/Bluecosm md.obsidian.Obsidian
```

Open Obsidian, choose **Open folder as vault**, and pick `~/Vaults/Bluecosm`.
The Arachne vault stays as it is.

Put the vault under git so every change, yours or Claude's, can be seen and
undone:

**host or toolbox**

```sh
cd ~/Vaults/Bluecosm
git init
printf '%s\n' '.obsidian/workspace*.json' '.obsidian/cache' '.trash/' > .gitignore
git add -A && git commit -m "Start Bluecosm vault"
```

## 10. Claude Code

Install it once with the native installer. Skip this if you have it from
Arachne.

**host**

```sh
curl -fsSL https://claude.ai/install.sh | bash
claude --version
```

Work from inside the toolbox, so Claude's commands run with all the tools:

**toolbox**

```sh
cd ~/Projects/bluecosm
claude --add-dir ~/Vaults/Bluecosm
```

To give the vault to every session in this repo without the flag, create
`~/Projects/bluecosm/.claude/settings.local.json` (the repo's `.gitignore`
keeps it out of commits). Use the full path; replace `you` with your user name
(`echo $HOME` prints it):

```json
{
  "permissions": {
    "additionalDirectories": ["/home/you/Vaults/Bluecosm"]
  }
}
```

The podman wrapper gives anything in the toolbox, Claude included, the host's
podman. Read a `podman` command before you approve it.

### Remote Control (driving it from claude.ai or the phone)

**toolbox**

```sh
cd ~/Projects/bluecosm
claude remote-control
```

Leave it running. Sessions started from claude.ai/code or the Claude app then
run inside the toolbox. The VM steps still have to run on the host.

## Before you install Bluecosm on this PC

A fresh install erases the disk you choose. First push both repos, and copy the
vaults and `~/.config/bluecosm-signing/` somewhere else.

Afterwards, this guide still works with one change: Bluecosm has no `dnf install`
on the host. Toolbox, podman and `just` should already be there. Check with
`command -v toolbox podman just git gh jq`.

## Quick reference

```sh
toolbox enter bluecosm                        # get in
just check && just lint                       # toolbox: quick checks
just build                                    # toolbox: build the OS image
just rebuild-qcow2                            # host: rebuild the VM disk (VM shut down)
virt-manager --connect qemu:///session --show-domain-console bluecosm   # host: open the VM
claude --add-dir ~/Vaults/Bluecosm            # toolbox: Claude with code + notes
claude remote-control                         # toolbox: drive it from claude.ai
podman build --pull -t localhost/bluecosm-toolbox:45 tools/toolbox   # host: rebuild the toolbox
```
