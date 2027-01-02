# Lock screen
lock-enter-password = Enter password
lock-too-many-tries = Too many tries
lock-account-disabled = This account can’t log in
lock-auth-failed = The password can’t be checked
lock-checking = One moment
lock-too-many-wrong = Too many wrong passwords
lock-wrong-password = That password isn’t right
lock-caps-lock = Caps Lock is on
lock-press-enter = Press Enter to unlock
lock-try-again-in = Try again in { $seconds } s
lock-notifications-waiting = { $count ->
    [one] { $shown } new, shown after unlocking
   *[other] { $shown } new, shown after unlocking
}

# Dock
dock-opening-app = Opening { $app }
dock-all-apps = All apps
dock-new-window = New window
dock-open = Open
dock-unpin = Take out of dock
dock-pin = Keep in dock
dock-close-windows = { $count ->
    [one] Close window
   *[other] Close { $shown } windows
}
dock-settings = Dock settings

# Launcher
dock-launcher-home = Home
dock-launcher-changed-today = changed today
dock-launcher-changed-yesterday = changed yesterday
dock-launcher-modified = { $folder }, { $when }
dock-launcher-placeholder = Apps, files, windows, sums
dock-launcher-copy-hint = Press Enter to copy
dock-launcher-app = App
dock-launcher-app-windows = { $count ->
    [one] App, { $shown } window
   *[other] App, { $shown } windows
}
dock-launcher-system = System
dock-launcher-settings = Settings
dock-launcher-web-search = Search the web
dock-launcher-web-search-for = For “{ $query }”
dock-launcher-window = { $app } window
dock-launcher-window-workspace = { $app } window, workspace { $workspace }
dock-launcher-on = On
dock-launcher-off = Off
dock-launcher-wifi-connected = Connected to { $network }
dock-launcher-wifi-not-connected = On, not connected
dock-launcher-verb-open = Open
dock-launcher-verb-switch = Go to it
dock-launcher-verb-search = Search
dock-launcher-verb-turn-on = Turn on
dock-launcher-verb-turn-off = Turn off
dock-launcher-verb-toggle = Switch
dock-launcher-verb-lock = Lock now
dock-launcher-verb-suspend = Suspend
dock-launcher-verb-logout = Log out…
dock-launcher-verb-restart = Restart…
dock-launcher-verb-shutdown = Shut down…

# Launcher — settings pages
dock-launcher-page-wifi-name = Wi-Fi settings
dock-launcher-page-wifi-keywords = wlan network internet
dock-launcher-page-bluetooth-name = Bluetooth settings
dock-launcher-page-bluetooth-keywords = devices headphones
dock-launcher-page-network-name = Network settings
dock-launcher-page-network-keywords = vpn cable ethernet
dock-launcher-page-appearance-name = Appearance
dock-launcher-page-appearance-keywords = theme colors fonts icons look
dock-launcher-page-wallpaper-name = Wallpaper
dock-launcher-page-wallpaper-keywords = background picture
dock-launcher-page-panel-name = Panel settings
dock-launcher-page-panel-keywords = bar islands clock
dock-launcher-page-dock-name = Dock settings
dock-launcher-page-dock-keywords = pinned apps
dock-launcher-page-displays-name = Displays
dock-launcher-page-displays-keywords = screen monitor resolution scale
dock-launcher-page-sound-name = Sound settings
dock-launcher-page-sound-keywords = volume microphone speakers audio
dock-launcher-page-notifications-name = Notification settings
dock-launcher-page-notifications-keywords = do not disturb
dock-launcher-page-power-name = Power settings
dock-launcher-page-power-keywords = battery saver energy
dock-launcher-page-keyboard-name = Keyboard settings
dock-launcher-page-keyboard-keywords = layout input language
dock-launcher-page-shortcuts-name = Keyboard shortcuts
dock-launcher-page-shortcuts-keywords = keys
dock-launcher-page-mouse-name = Mouse & touchpad
dock-launcher-page-mouse-keywords = pointer scrolling tap
dock-launcher-page-time-name = Time & language
dock-launcher-page-time-keywords = date region zone
dock-launcher-page-users-name = Users
dock-launcher-page-users-keywords = account password login
dock-launcher-page-about-name = About this computer
dock-launcher-page-about-keywords = system updates version

# Launcher — system actions
dock-launcher-action-lock-name = Lock
dock-launcher-action-lock-keywords = lock screen
dock-launcher-action-suspend-name = Suspend
dock-launcher-action-suspend-keywords = sleep standby
dock-launcher-action-logout-name = Log out
dock-launcher-action-logout-keywords = sign off leave
dock-launcher-action-restart-name = Restart
dock-launcher-action-restart-keywords = reboot
dock-launcher-action-shutdown-name = Shut down
dock-launcher-action-shutdown-keywords = power off turn off

# Launcher — quick toggles
dock-launcher-toggle-wifi-name = Wi-Fi
dock-launcher-toggle-wifi-keywords = wifi wlan network internet
dock-launcher-toggle-bluetooth-name = Bluetooth
dock-launcher-toggle-bluetooth-keywords = headphones
dock-launcher-toggle-airplane-name = Airplane mode
dock-launcher-toggle-airplane-keywords = flight radio
dock-launcher-toggle-dark-name = Dark mode
dock-launcher-toggle-dark-keywords = light mode night theme
dock-launcher-toggle-dnd-name = Do Not Disturb
dock-launcher-toggle-dnd-keywords = dnd quiet silent notifications

# Panel — applets
panel-applet-workspaces = Workspaces
panel-applet-hub = Hub
panel-applet-quick-menu = Quick menu
panel-applet-applications = Applications
panel-applet-launcher = Launcher
panel-applet-overview = Overview
panel-applet-app-list = App list
panel-applet-minimized = Minimized windows
panel-applet-tiling = Tiling
panel-applet-status-area = Status area
panel-applet-input-source = Input source
panel-applet-screen-keyboard = On-screen keyboard
panel-applet-accessibility = Accessibility
panel-applet-date-time = Date and time
panel-applet-notifications = Notifications
panel-applet-network = Network
panel-applet-bluetooth = Bluetooth
panel-applet-sound = Sound
panel-applet-battery = Battery
panel-applet-power = Power
panel-applet-window-name = Window name
panel-applet-system-load = System load
panel-applet-clipboard = Clipboard
panel-applet-stay-awake = Stay awake

# Panel — places
panel-place-far-left = Far left
panel-place-left-of-hub = Left of the hub
panel-place-middle = Middle
panel-place-right-of-hub = Right of the hub
panel-place-far-right = Far right
panel-place-with-menu = When a menu opens

# Panel — common & arranging
panel-today = Today
panel-tomorrow = Tomorrow
panel-yesterday = Yesterday
panel-time-settings = Time settings
panel-keyboard-settings = Keyboard settings
panel-notification-settings = Notification settings
panel-power-settings = Power settings
panel-tiling-tiled = Tiled
panel-tiling-floating = Floating
panel-tiling-tile-all = Tile all
panel-tiling-float-all = Float all
panel-workspace-name = Workspace { $name }
panel-workspace-empty = Empty
panel-awake-on = Awake
panel-arrange-show-words = Show words
panel-arrange-remove = Remove from the panel
panel-arrange-title = Arrange the panel
panel-arrange-hint = Drag applets to move them, or away from the panel to remove them.
panel-arrange-spare = Not in the panel
panel-shape-islands = Islands
panel-shape-notches = Notches
panel-shape-one-line = One line
panel-arrange-all-settings = All panel settings
panel-arrange-reset = Back to how it was at first

# Panel — menus
panel-close-window = Close this window
panel-load-processor = Processor
panel-load-memory = Memory
panel-load-memory-value = { $used } of { $total } GB
panel-dnd = Do Not Disturb
panel-dnd-on = On
panel-dnd-off = Off
panel-dnd-until = Until { $time }
panel-dnd-until-off = Until turned off
panel-dnd-for-hour = For an hour
panel-dnd-until-morning = Until the morning
panel-battery-left = { $duration } left
panel-battery-discharging = On battery
panel-battery-full-in = Full in { $duration }
panel-battery-charging = Charging
panel-battery-full = Full
panel-battery-not-charging = Plugged in, not charging
panel-power-mode-saver = Saver
panel-power-mode-balanced = Balanced
panel-power-mode-fast = Fast
panel-power-lock = Lock
panel-power-sleep = Sleep
panel-power-logout = Log out…
panel-power-restart = Restart…
panel-power-shutdown = Shut down…
panel-duration-min = { $minutes } min
panel-duration-hours-min = { $hours } h { $minutes } min

# Panel — clipboard & notifications
panel-clipboard-empty = What is copied shows up here.
panel-clipboard-clear = Clear clipboard
panel-cleared-count = { $count ->
    [one] { $shown } cleared
   *[other] { $shown } cleared
}
panel-undo = Undo
panel-notifications-empty = No notifications
panel-notifications-more-from = { $count ->
    [one] { $shown } more from { $app }
   *[other] { $shown } more from { $app }
}
panel-notifications-clear-app = Clear all from { $app }
panel-notifications-clear-all = Clear all notifications

# Panel — pop-ups
panel-pop-minutes = { $count ->
    [one] { $shown } minute
   *[other] { $shown } minutes
}
panel-pop-power-saver-on = Power saver on
panel-pop-mic-off = Microphone off
panel-pop-mic-on = Microphone on
panel-pop-airplane-on = Airplane mode on
panel-pop-airplane-off = Airplane mode off
panel-pop-battery-full-at = Full at { $time }
panel-pop-battery-not-charging = Not charging
panel-pop-battery-percent-left = { $percent } % left
panel-pop-save-power = Save power
panel-pop-quiet-sharing = Quiet while sharing
panel-pop-quiet-until = Quiet until { $time }
panel-pop-dnd-on = Do Not Disturb on
panel-pop-dnd-off = Do Not Disturb off
panel-pop-touchpad-off = Touchpad off
panel-pop-touchpad-on = Touchpad on
panel-pop-note-open = Open
panel-pop-note-dismiss = Dismiss
panel-pop-kbd-off = Off
panel-pop-kbd-on = On
panel-pop-kbd-low = Low
panel-pop-kbd-medium = Medium
panel-pop-kbd-high = High

# Panel — hub tabs & common
panel-hub-tab-music = Music
panel-hub-tab-weather = Weather
panel-hub-tab-timer = Timer
panel-hub-tab-todo = To-do
panel-hub-tab-shelf = Shelf
panel-hub-tab-bluetooth = Bluetooth
panel-hub-tab-calendar = Calendar
panel-hub-settings = Settings
panel-hub-put-back = Put back
panel-hub-clear = Clear
panel-hub-cancel = Cancel

# Panel — hub Bluetooth
panel-hub-bt-none-title = No Bluetooth
panel-hub-bt-none-body = This computer has none, or it can’t be reached.
panel-hub-bt-nothing = Nothing yet
panel-hub-bt-off = Bluetooth is off
panel-hub-bt-add = Add a device
panel-hub-bt-not-connected = Not connected
panel-hub-bt-connected = Connected
panel-hub-bt-disconnecting = Disconnecting…
panel-hub-bt-disconnect = Disconnect
panel-hub-bt-no-battery = No battery level
panel-hub-bt-connecting = Connecting…
panel-hub-bt-connect = Connect

# Panel — hub calendar
panel-hub-calendar-todo = To-do
panel-hub-calendar-nothing = Nothing planned
panel-hub-calendar-coming-up = Coming up
panel-hub-tomorrow-inline = tomorrow
panel-hub-calendar-until = Until { $when }
panel-hub-calendar-all-day = All day
panel-hub-calendar-range = { $start } to { $end }

# Panel — hub music
panel-hub-music-empty-title = Nothing plays
panel-hub-music-empty-body = Music from any app shows up here.

# Panel — hub shelf
panel-hub-shelf-choose-title = Put on the shelf
panel-hub-shelf-all-files = All files
panel-hub-shelf-copied = Copied, paste it anywhere
panel-hub-shelf-copied-lately = Copied lately
panel-hub-shelf-files = Files
panel-hub-shelf-drop-here = Drop here
panel-hub-shelf-picture = Picture

# Panel — hub timer & stopwatch
panel-hub-timer-done-glance = Done
panel-hub-timer-running = Running
panel-hub-timer-paused = Paused
panel-hub-stopwatch = Stopwatch
panel-hub-timer-done = Time is up
panel-hub-timer-ends-at = Ends at { $time }
panel-hub-timer-would-end-at = Would end at { $time }
panel-hub-timer-pause = Pause
panel-hub-timer-resume = Go on
panel-hub-timer-again = Again
panel-hub-timer-start = Start
panel-hub-stopwatch-lap = Lap
panel-hub-stopwatch-clear = Clear
panel-hub-stopwatch-lap-number = Lap { $number }
panel-hub-stopwatch-laps-empty = Laps appear here
panel-hub-timer = Timer

# Panel — hub to-do
panel-hub-todo-clear-done = { $count ->
    [one] Clear { $shown } done
   *[other] Clear { $shown } done
}
panel-hub-todo-placeholder = Add something
panel-hub-todo-when = When?

# Panel — hub weather
panel-hub-weather-none-title = No weather
panel-hub-weather-none-body = It can’t be reached. Open the hub again to try once more.
panel-hub-weather-loading = Looking outside…
panel-hub-weather-feels = Feels like { $temp }
panel-hub-weather-feels-wind = Feels like { $temp }, wind { $wind }
panel-hub-weather-now = Now
panel-hub-weather-at = { $sky } at { $time }
panel-hub-weather-until = { $sky } until { $time }
panel-hub-weather-from = { $sky } from { $time }
panel-hub-weather-sky-clear = Clear
panel-hub-weather-sky-partly = Partly cloudy
panel-hub-weather-sky-cloudy = Cloudy
panel-hub-weather-sky-fog = Fog
panel-hub-weather-sky-rain = Rain
panel-hub-weather-sky-snow = Snow
panel-hub-weather-sky-storm = Thunderstorm
panel-hub-weather-place-placeholder = Which town?
panel-hub-weather-searching = Looking it up…
panel-hub-weather-search-failed = That didn’t work. Is the computer online?
panel-hub-weather-search-hint = Press Enter to look. Only the town goes to Open-Meteo.com.
panel-hub-weather-no-results = There is no place with that name.
lock-pam-password-word = password
