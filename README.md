# Bluecosm

A lean Fedora image with the COSMIC desktop. It is in a testing phase: expect it to break.

- **Base:** `quay.io/fedora-remix-atomic-desktops-preview/cosmic:45`
- **Image:** `ghcr.io/mondwind/bluecosm:testing`
- **Builds:** on each change to `main`, and every Monday
- **Apps:** Flatpaks from [Flathub](https://flathub.org) and [FlatPark](https://flatpark.org), in Bazaar, which installs itself soon after the first start, in COSMIC Store or with `flatpak install`
- **Commands on the system:** run `ujust`
- **Homebrew:** built in, for command-line tools. Try `brew install <tool>`
- **Terminal:** Blueshell from [FlatPark](https://flatpark.org), which opens toolboxes and shows pictures, for example in Yazi. It installs itself with Bazaar, and COSMIC's terminal stays
- **Prompt:** an optional [Starship](https://starship.rs) prompt that shows which toolbox or container you're in. Run `ujust install-starship`
- **Virtual machines:** QEMU, libvirt and Virtual Machine Manager, switched off until you turn them on in the Bluecosm app, or in the settings of Bluecosm's own desktop
- **Bluecosm's own desktop:** an optional panel, quick menu and settings on top of COSMIC, and one look for its apps and GNOME's, in [shell/](shell/README.md). Run `ujust install-bluecosm-desktop` to turn it on, and `ujust uninstall-bluecosm-desktop` to go back
- **App:** updates, rollback, optional apps and cleanup, in [app/](app/README.md)


Working on Bluecosm: see [docs/dev-environment.md](docs/dev-environment.md).

## Installing

Run the **Build disk images** workflow, download the `anaconda-iso` result and write it to a USB stick.
Installing erases the disk you choose.

## Trying it in a VM

See step 7 of [docs/dev-environment.md](docs/dev-environment.md).

Based on Universal Blue's [image-template](https://github.com/ublue-os/image-template) (Apache-2.0).
