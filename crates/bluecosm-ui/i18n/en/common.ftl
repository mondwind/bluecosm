# Shared basics
common-units-metric = Kilometres, °C
common-units-imperial = Miles, °F
common-units-uk = Miles, °C
common-paper-a4 = A4
common-paper-letter = Letter
common-settings = Settings
common-cancel = Cancel
common-done = Done
common-add = Add
common-added = Added
common-save = Save
common-change = Change
common-remove = Remove
common-replace = Replace
common-on = On
common-off = Off
common-auto = Auto
common-disconnect = Disconnect
common-connect = Connect
common-connected = Connected
common-not-connected = Not connected
common-didnt-connect = Didn’t connect
common-try-again = Try again
common-copied = Copied
common-in-use = In use
common-muted = Muted
common-test = Test
common-left = Left
common-right = Right
common-middle = Middle
common-balance = Balance
common-less = less
common-more = more
common-never = Never
common-now = Now
common-noon = Noon
common-midnight = Midnight
common-lock = Lock
common-log-out = Log out
common-shut-down = Shut down
common-not-yet = Not yet
common-turn-on = Turn on
common-turn-off = Turn off
common-go-online = Go online
common-go-offline = Go offline

# Quick menu
common-quick-wifi = Wi-Fi
common-quick-bluetooth = Bluetooth
common-quick-keyboard-light = Keyboard light
common-quick-microphone = Microphone
common-quick-dnd = Do Not Disturb
common-quick-dark-mode = Dark mode
common-quick-airplane = Airplane mode
common-quick-screenshot = Screenshot
common-quick-spare-title = Not in this menu
common-quick-vpn-on = { $name } VPN is on
common-quick-edit = Add or remove settings
common-quick-take-screenshot = Take a screenshot
common-quick-mute = Mute
common-quick-unmute = Unmute
common-quick-banners-wait = Banners wait
common-quick-banners-allow = Let banners in
common-quick-banners-hold = Hold banners back
common-quick-turn-light = Turn light
common-quick-turn-dark = Turn dark
common-quick-of-screen = Of the screen
common-quick-take-one = Take one
common-quick-take-out = Take out
common-quick-networks = Networks
common-quick-networks-count = { $count ->
    [one] 1 network
   *[other] { $count } networks
}
common-quick-devices-count = { $count ->
    [one] 1 device
   *[other] { $count } devices
}
common-quick-inputs-count = { $count ->
    [one] 1 input
   *[other] { $count } inputs
}
common-quick-brightness = Brightness
common-quick-kbd-settings = Keyboard settings
common-quick-sound-settings = Sound settings
common-quick-wifi-settings = Wi-Fi settings
common-quick-bt-settings = Bluetooth settings
common-quick-turn-on-wifi = Turn on Wi-Fi
common-quick-looking-networks = Looking for networks
common-quick-turn-on-bt = Turn on Bluetooth
common-quick-no-paired-bt = No paired devices
common-quick-mode-saver = Saver
common-quick-mode-balanced = Balanced
common-quick-mode-fast = Fast
common-quick-kbd-low = Low
common-quick-kbd-medium = Medium
common-quick-kbd-high = High

# Default app roles
common-role-web = Web browser
common-role-files = File manager
common-role-mail = Mail client
common-role-music = Music
common-role-video = Video
common-role-photos = Photos
common-role-calendar = Calendar
common-role-terminal = Terminal
common-role-text = Text Editor
common-role-things-web = Links
common-role-things-files = Folders
common-role-things-mail = Mail links
common-role-things-music = Music
common-role-things-video = Videos
common-role-things-photos = Photos
common-role-things-calendar = Calendar files
common-role-things-terminal = The terminal shortcut
common-role-things-text = Text files

# User-facing errors
common-error-theme-missing = There is no theme “{ $name }” any more.
common-error-theme-invalid = This file isn’t a COSMIC theme.
common-error-hash-password = Password hashing failed on this system
common-error-draw-avatar = Account picture could not be created
common-error-status-busy = System updates are currently busy. Try again in a moment.
common-error-status-parse = Could not read the system status: { $detail }
common-error-update-failed = The update didn’t finish. Details: journalctl -eu { $unit }
common-error-unit-watch-lost = Lost connection while watching { $unit }.
common-error-start-failed = Could not start { $program }: { $detail }
common-error-empty-failure = The command failed without a message.
common-error-vms-running = Shut down running virtual machines first, then switch this off.
common-error-installed-apps = Could not read the installed apps: { $detail }
common-error-unused-flatpaks = Could not look for unused Flatpak parts: { $detail }

# Displays
common-display-standard = Standard
common-display-rotate-90 = Rotate 90°
common-display-rotate-180 = Rotate 180°
common-display-rotate-270 = Rotate 270°
common-display-flipped = Flipped
common-display-external = { $inches }{ $id } external display
common-display-laptop = Laptop display
common-display-laptop-sized = { $inches }laptop display
common-display-laptop-short = Laptop
common-display-laptop-short-sized = { $inches }laptop

# Sound
common-sound-speakers = the speakers
common-sound-headphones = the headphones
common-sound-display = the display
common-sound-headphones-gone = Headphones gone
common-sound-device-gone = { $title } gone
common-sound-input-level = Input level
common-sound-nothing-playing = Nothing playing
common-sound-applications = Applications

# Notification age
common-age-now = now
common-age-min = { $minutes } min
common-age-hours = { $hours } h
common-age-days = { $days } d

# Almanac / logout prompt
common-leave-title = Log out now?
common-leave-body = Open apps close. Save work first.

# Power / battery / charge
common-unit-days = { $count ->
    [one] { $shown } day
   *[other] { $shown } days
}
common-unit-hours = { $count ->
    [one] { $shown } hour
   *[other] { $shown } hours
}
common-unit-minutes = { $count ->
    [one] { $shown } minute
   *[other] { $shown } minutes
}
common-charge-cycles = { $count ->
    [one] { $shown } charge cycle
   *[other] { $shown } charge cycles
}
common-charge-hours-and-minutes = { $hours } and { $minutes }
common-charge-about-5-min = about { $minutes } min
common-charge-about-min = about { $minutes } min
common-charge-about-h = about { $hours } h
common-charge-about-h-min = about { $hours } h { $minutes } min
common-charge-ago-30m = { $minutes } minutes ago
common-charge-ago-hours = { $count ->
    [one] { $shown } hour ago
   *[other] { $shown } hours ago
}
common-charge-ago-half-hours = { $hours }½ hours ago
common-charge-away-screen-and-sleep-on = { $when ->
    [always] When stepping away: the screen and computer stay on.
    [battery] On battery, when stepping away: the screen and computer stay on.
   *[plugged] Plugged in, when stepping away: the screen and computer stay on.
}
common-charge-away-sleep-screen-on = { $when ->
    [always] When stepping away: the computer sleeps after { $sleep }, with the screen on until then.
    [battery] On battery, when stepping away: the computer sleeps after { $sleep }, with the screen on until then.
   *[plugged] Plugged in, when stepping away: the computer sleeps after { $sleep }, with the screen on until then.
}
common-charge-away-sleep-first = { $when ->
    [always] When stepping away: the computer sleeps after { $sleep }, before the screen would turn off.
    [battery] On battery, when stepping away: the computer sleeps after { $sleep }, before the screen would turn off.
   *[plugged] Plugged in, when stepping away: the computer sleeps after { $sleep }, before the screen would turn off.
}
common-charge-away-screen-only = { $when ->
    [always] When stepping away: the screen turns off after { $screen } and the computer stays on.
    [battery] On battery, when stepping away: the screen turns off after { $screen } and the computer stays on.
   *[plugged] Plugged in, when stepping away: the screen turns off after { $screen } and the computer stays on.
}
common-charge-away-screen-and-sleep = { $when ->
    [always] When stepping away: the screen turns off after { $screen } and the computer sleeps after { $sleep }.
    [battery] On battery, when stepping away: the screen turns off after { $screen } and the computer sleeps after { $sleep }.
   *[plugged] Plugged in, when stepping away: the screen turns off after { $screen } and the computer sleeps after { $sleep }.
}
common-charge-full = Fully charged
common-charge-not-charging = Not charging
common-charge-until-full = { $duration } until full
common-charge-until-empty = { $duration } until empty
common-charge-on-battery = On battery
common-charge-charging = Charging
common-charge-plugged-in = Plugged in
common-charge-past-value = { $when }: { $percent }%
common-charge-past-unknown = { $when }: not known
common-charge-past-legend = Green while charging
common-charge-12h-ago-short = { $hours } h ago
common-charge-12h-ago = { $hours } hours ago
common-charge-health-good = Good
common-charge-health-good-note = Working as expected
common-charge-health-worn = Worn
common-charge-health-worn-note = Runs shorter than when new
common-charge-health-replace = Replace soon
common-charge-health-replace-note = Holds little charge
common-charge-capacity = Capacity
common-charge-holds = Holds { $holds } Wh, { $new } Wh when new
common-charge-mode-name-saver = Extended battery life
common-charge-mode-name-balanced = Balanced
common-charge-mode-name-fast = High performance
common-charge-mode-saver = Reduced power usage and silent performance
common-charge-mode-balanced = Quiet performance and moderate power usage
common-charge-mode-fast = Peak performance and power usage

# Gallery
common-gallery-empty = Nothing matches that.
common-gallery-customize = Customize
common-gallery-back-to-now = Back to now
common-gallery-next-now = Next now
common-gallery-colour = Colour

# Mouse & touchpad preview (hands)
common-hands-dir-up = up
common-hands-dir-down = down
common-hands-side-left = left
common-hands-side-right = right
common-hands-first-left = The left
common-hands-first-right = The right
common-hands-touchpad-off-apply = These settings apply when the touchpad is on
common-hands-mouse-unplugged = No mouse plugged in. These apply when one is plugged in.
common-hands-mouse-scroll = Roll towards you and the page goes { $direction }
common-hands-scroll-edge-right = One finger up the right edge
common-hands-scroll-edge = One finger up
common-hands-scroll-two = Two fingers up
common-hands-touchpad-scroll = { $fingers }, the page goes { $direction }
common-hands-accel = Slow moves stay precise, quick ones travel further
common-hands-linear-mouse = The pointer follows hand movement evenly
common-hands-linear-touchpad = The pointer follows finger movement evenly
common-hands-primary-touchpad = The buttons: the { $left } button clicks, the { $right } one opens menus
common-hands-primary-mouse = { $first } button clicks, the { $right } one opens menus
common-hands-finger-clicks = Press with one, two or three fingers
common-hands-tap-on = Tap with one, two or three fingers
common-hands-tap-off = Only pressing the pad down clicks
common-hands-area-clicks = Press in a marked spot for the menu or a middle click
common-hands-with-fingers = Click with two fingers for the menu, three for a middle click
common-hands-drag = Tap, then tap again and hold to drag
common-hands-drag-lock-on = Lift to keep dragging
common-hands-drag-lock-off = Lifting drops what is dragged
common-hands-gesture-vertical = Four fingers up or down switch workspaces
common-hands-gesture-horizontal = Four fingers sideways switch workspaces
common-hands-typing-on = A stray palm will not move the pointer
common-hands-typing-off = The touchpad stays awake while typing
common-hands-zone-click = Click
common-hands-zone-menu = Menu
common-hands-rest-taps-off = Taps do nothing
common-hands-rest-typing = Resting while typing
common-hands-chart-hand-speed = Hand speed
common-hands-chart-pointer = Pointer

# Keys & shortcuts
common-key-tab = Tab
common-key-caps = Caps
common-key-enter = Enter
common-key-shift = Shift
common-key-ctrl = Ctrl
common-key-super = Super
common-key-alt = Alt
common-key-menu = Menu
common-keys-gives = gives
common-keys-show-extended = Show extended input sources
common-keys-none = No input sources match that search.
common-keys-try-hint = Rest the pointer on the key to hold it down
common-keys-changed = Changed
common-keys-disabled = Disabled
common-keys-type-combo = Type key combination
common-keys-replace-title = Replace shortcut?

# Miniature previews
common-mini-dock-off = The dock is off
common-mini-dock-hidden = A window covers it, so it hides. Point at the thin line to bring it back.
common-mini-dock-preview = The dock, as it will look
common-mini-type-a = You type “a”
common-mini-workspaces = Workspaces
common-mini-own-header = Own header
common-mini-notes = Notes
common-mini-files = Files

# Notices
common-notices-send-test = Send a test
common-notices-test-title = Test notification

# Drawing / pen test
common-paper-drawing = Drawing
common-paper-pressure-hint = Press harder for a thicker line
common-paper-draw-here = Draw here with a pen
common-paper-try-pen = Try a pen
common-paper-pressure = Pressure

# Users / people
common-people-admin = Admin
common-people-standard = Standard
common-people-picture = Picture
common-people-password-mismatch = Password and confirmation must match
common-people-pw-weak = Weak
common-people-pw-fair = Fair
common-people-pw-good = Good
common-people-pw-strong = Strong
common-people-password = Password
common-people-confirm-password = Confirm password
common-people-remove-keep-note = The account is removed. Its files stay on this computer.
common-people-remove-delete-note = The account and everything in its home folder are deleted. This can’t be undone.
common-people-keep-files = Keep files
common-people-delete-files = Delete files
common-people-remove-title = Remove { $name }?

# Shelf / apps / X11 preview
common-shelf-not-installed = Not installed
common-shelf-no-apps = No apps match that search.
common-shelf-remove-app = Remove app
common-shelf-x11-game = X11 game
common-shelf-x11-game-fullscreen = X11 game, full screen
common-shelf-settings-saved = Settings saved
common-shelf-sample-sentence = The quick brown fox
common-shelf-wayland-app = Wayland app
common-shelf-x11-app = X11 app
common-shelf-mouse = Mouse

# Tile
common-tile-fold-away = Fold away
