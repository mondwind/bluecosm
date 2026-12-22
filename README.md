# Bluecosm

A lean Fedora image with the COSMIC desktop. It is in a testing phase: expect it to break.

- **Base:** `quay.io/fedora-remix-atomic-desktops-preview/cosmic:45`
- **Image:** `ghcr.io/mondwind/bluecosm:testing`
- **Builds:** on each change to `main`, and every Monday
- **Apps:** Flatpaks from [Flathub](https://flathub.org) and [FlatPark](https://flatpark.org), in COSMIC Store or with `flatpak install`
- **Commands on the system:** run `ujust`
- **Homebrew:** built in, for command-line tools. Try `brew install <tool>`
- **Prompt:** an optional [Starship](https://starship.rs) prompt that shows which toolbox or container you're in. Run `ujust install-starship`
- **Virtual machines:** QEMU, libvirt and Virtual Machine Manager, switched off until you turn them on in the Bluecosm app
- **App:** updates, rollback, optional apps and cleanup, in [app/](app/README.md)
- **Isle:** an optional island at the top of the screen, from [mondwind/isle](https://github.com/mondwind/isle/tree/cosmic). Run `ujust install-isle`

Working on Bluecosm: see [docs/dev-environment.md](docs/dev-environment.md).

## Installing

Run the **Build disk images** workflow, download the `anaconda-iso` result and write it to a USB stick.
Installing erases the disk you choose.

## Trying it in a VM

See step 7 of [docs/dev-environment.md](docs/dev-environment.md).

Based on Universal Blue's [image-template](https://github.com/ublue-os/image-template) (Apache-2.0).
