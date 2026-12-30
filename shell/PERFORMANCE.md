# How light the shell is

The shell runs all day, on battery too. Whoever uses the computer should never notice that it does. These
rules are for everything that stays on screen or in the background: the panel, its menus, the
dock, the lock screen and `bluecosm-saver`. They follow the example of [Isle](https://github.com/mondwind/isle).

## Rules

1. **At rest it wakes up once a minute**, for the clock. The clock wakes it up every second only if it shows
   seconds, or a timer or stopwatch that runs.
2. **It never asks again and again for what can be told.** Settings are files, so watch them
   (`watch::follow`). Networks, Bluetooth, batteries and brightness send signals (`system::follow`,
   `power::follow`, `bus::changes`). Windows and workspaces come from the compositor (`desk::follow`).
3. **It draws only if somebody could see a difference.** A message that brings news is in `is_quiet` in
   `crates/bluecosm-panel/src/main.rs`, and sets `draws` if it changed something on screen.
4. **A closed menu asks for nothing.** It reads what it shows when it opens, and listens until it closes. Only
   what the panel itself shows is followed all the time.
5. **Movements follow the display** (`window::frames`), and end when they arrive. No timer draws them.
   What opens, closes or changes its size in the panel uses a `motion::Spring`, which keeps its speed when it
   turns around. Nothing appears, disappears or changes its size at once.
6. **Drawing reads no files** and starts nothing. What `view` needs is there already.
7. **What isn't in the panel doesn't run.** An applet that was removed costs nothing.
8. **What fails is tried less and less often**, not at the same pace for ever.

## Exceptions

- The wave under a song moves while Music is open in the hub and the song plays, 30 times a second. In the closed
  hub, the bars beside a song stand still.
- The weather and calendars are asked for only while somebody looks at them, and at most every half hour. For the
  lock screen `bluecosm-saver --coming` does that and ends, because the program with the password stays off the web.
- Previews of the files on the shelf are made once, when the shelf is first looked at. Dropped files are heard
  about through the panel's own connection to the compositor, which says nothing while nobody drags anything.
- The dock takes pictures of an app's windows when the pointer rests on it, once each time. The launcher looks
  for apps and files when it opens, not before.
- What takes the place of the clock moves only when it comes and goes. While it rests there, nothing draws, and
  one timer waits for its end. Changes that come one after another, such as a key held down, take the place of
  each other.
- The lock screen reads the wallpaper again each time it locks, and keeps nothing of it in memory while the
  screen is open. The wallpaper in the display's size is a file in the cache.
- The unlock animation moves pictures that are finished: the wallpaper, and the clock in a few sizes. The
  graphics card has them before anything moves.
- How busy the computer is can only be measured, every three seconds, and only with that applet in the panel.
- The settings still look every two seconds whether something changed, while their window is open.

## How this is checked

- `clippy.toml` forbids `iced::time::every`. An exception needs an `#[expect]` that says why.
- `checks/at-rest.sh` runs the panel, the dock, the lock screen and `bluecosm-saver` without a screen and counts how often each wakes up and draws in a minute.
  Every pull request that changes the shell runs it. It fails above 120 times (one new minute takes 35 to 70, since threads wake each other) and 6 pictures.

That check has no networks, batteries or sound to follow, and no windows. So also try a change on a real
computer.
