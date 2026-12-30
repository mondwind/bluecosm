# Bluecosm's window manager

COSMIC's window manager, `cosmic-comp`, with title bars that Bluecosm draws. Apps that bring their own title
bar keep it. The settings are on the "Title bars" tab of Bluecosm's settings.

- `title_bars.rs` draws the title bars and follows the settings, which are in
  `~/.config/cosmic/io.github.mondwind.Bluecosm.TitleBars/v1`.
- `pop_ups.rs` hides COSMIC's display for the volume and the like on every screen with Bluecosm's panel,
  because the panel shows them itself. It stays if that is switched off in the panel's settings.
- `bluecosm.patch` connects both. COSMIC has a hook for other title bars. The patch makes their height
  variable, shows them with their new look after every change, and lets the hook read more about a window.
- `steady.rs` and `cosmic-comp.sh` are the safety net below.
- The `Containerfile` puts it all together. The system image takes the result from
  `ghcr.io/mondwind/bluecosm-comp`.

## COSMIC's own stays

`cosmic-comp.sh` is installed to `/usr/libexec/bluecosm/session-bin/cosmic-comp`, which is only on `PATH`
inside the native `Bluecosm` Wayland session. `/usr/bin/cosmic-comp` stays untouched for the login screen
and for the stock `COSMIC` session.

Inside the `Bluecosm` session, `cosmic-comp.sh` starts COSMIC's own window manager if

- `BLUECOSM_COMPOSITOR=original` is set
- Bluecosm's window manager binary is missing
- Bluecosm's stopped within ten seconds of its last start. The start after that tries it again.

## New versions of COSMIC

GitHub builds the window manager for the version of `cosmic-comp` in the base image, so a new one needs nothing
as long as the patch fits and its tests pass. Otherwise the build stops, and nobody gets an update until this is
done. `just vm-new` uses the version in the `Containerfile`. To move to a new version:

1. Clone the new tag of `cosmic-comp` and apply `bluecosm.patch` with `git apply --3way`.
2. Copy the `.rs` files to its `src/` and build it.
3. Write the patch again with `git diff`, and change `VERSION`.

If an update can't wait for that, start "Build container image" by hand on GitHub and tick the box for COSMIC's own
window manager. That image has no title bars from Bluecosm, and shows the volume twice.
