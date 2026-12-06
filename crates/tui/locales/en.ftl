# Controller Desktop Switcher — English (reference language).
# Every key used by the program exists here; fr.ftl has the same keys.
# Keys are grouped by context: tab-, hint-, key-, dialog-, notice-, setting-, help-, cli-…
# `.short` is the shorter text used by the bottom bar when the terminal is narrow.

## Tests (used by the translation tests only)
test-plural = { $n ->
    [one] { $n } shortcut
   *[other] { $n } shortcuts
}
test-english-only = English fallback

## Tabs
tab-dashboard = Dashboard
tab-shortcuts = Shortcuts
tab-apps = Apps
tab-settings = Settings

## Settings
section-interface = Interface
section-general = General
section-controller = Controller
section-emergency = Emergency switch
section-behavior = Behavior
section-linux = Linux (Hyprland)
section-windows = Windows
section-about = About
setting-language = Language
setting-colors = Colors
setting-look = Look
setting-mouse = Mouse
setting-terminal-theme = Terminal theme
setting-autosave = Autosave
setting-updates = Automatic updates
setting-double-click = Double-click speed
setting-emergency = Hold time
setting-emergency-enabled = Enabled
setting-emergency-buttons = Buttons
setting-emergency-notify = Notification
setting-cooldown = Pause between actions
setting-rate-limit = Safety limit
setting-workspaces = Workspace switching
setting-steam-copies = Steam virtual controllers
setting-controller-input = Controller reading
setting-focus-assist = Focus assist
setting-about = Version and help
setting-language-summary = Language of cds.
setting-colors-summary = Colors of cds, adapted to your terminal.
setting-look-summary = How cds draws its panels and symbols.
setting-mouse-summary = Click, double-click and scroll in cds.
setting-terminal-theme-summary = Use the colors of your terminal theme instead of those of cds.
setting-autosave-summary = Saves and applies your changes without pressing s.
setting-updates-summary = Checks for new versions and installs them according to your preference.
setting-double-click-summary = Longest pause between the two presses of a double click.
setting-emergency-summary = How long to hold both buttons to turn every shortcut off or back on.
setting-emergency-enabled-summary = A button combo that turns every controller shortcut off, then back on.
setting-emergency-buttons-summary = The two buttons to hold together.
setting-emergency-notify-summary = Show a notification when the shortcuts turn off or back on.
setting-cooldown-summary = Shortest time between two actions, so one burst of presses acts only once.
setting-rate-limit-summary = Shortcuts pause if more actions than this happen in one minute.
setting-workspaces-summary = Which workspaces "next" and "previous" go through.
setting-steam-copies-summary = What to do with the copies of your controller made by Steam Input.
setting-controller-input-summary = How cds reads your controller.
setting-focus-assist-summary = Helps when Windows refuses to bring an app to the front.
setting-about-summary = Version, system, updates, documentation and diagnostics.
setting-language-more = Auto follows your system language; English is used when it is not available.
setting-colors-more = Auto asks your terminal whether its background is light or dark. If colors look wrong, choose Dark or Light.
setting-look-more = Rounded needs a Nerd Font in your terminal. If you see boxes or question marks, choose Square, or ASCII.
setting-mouse-more = With the mouse on, most terminals still select text while you hold Shift.
setting-terminal-theme-more = On: cds matches your terminal (Omarchy theme…). Some themes make states hard to tell apart; then turn it off.
setting-autosave-more = Never in the middle of a form, a question or a value being adjusted. Quitting saves first.
setting-updates-more = New versions are new commits on main, fetched with git in your clone. Check now: cds update --check.
setting-double-click-more = Raise it if double clicks are missed. Lower it if a single press on the same button feels slow.
setting-emergency-more = Long enough not to happen by accident in a game.
setting-emergency-enabled-more = Handy when a shortcut gets in the way of a game: hold the combo, play, hold it again.
setting-emergency-buttons-more = Pick two buttons your games rarely hold together. "Other buttons…" lets you press any two on the controller.
setting-emergency-notify-more = Linux: shown by your notification daemon (notify-send; Omarchy has it). Windows: a notification from the taskbar.
setting-cooldown-more = 0 turns the pause off.
setting-rate-limit-more = Protects against a stuck button or a loop. Hold the emergency combo to turn shortcuts back on.
setting-steam-copies-more = Steam Input copies your controller; reading both makes one press act twice.
setting-controller-input-more = Test it: cds-probe background-check (add --rawinput to try Raw Input).
setting-focus-assist-more = It briefly attaches to the input of the window in front, and is skipped if that window does not respond.
choice-auto = Auto
choice-on = On
choice-off = Off
choice-language-auto = Follow the system language.
choice-language-en = English interface.
choice-language-fr = French interface.
choice-colors-auto = Follows your terminal: light or dark background, number of colors.
choice-colors-dark = Dark
choice-colors-dark-text = Colors made for a dark background.
choice-colors-light = Light
choice-colors-light-text = Colors made for a light background.
choice-colors-terminal = Terminal
choice-colors-none = None
choice-colors-none-text = No colors: bold and reversed text only.
choice-look-auto = Rounded if your terminal font allows it, square otherwise.
choice-look-rounded = Rounded
choice-look-rounded-text = Rounded corners and badges.
choice-look-square = Square
choice-look-square-text = Plain corners; works with most fonts.
choice-look-ascii-text = Letters and + - | only, for terminals that show boxes.
choice-mouse-on = Click tabs, rows, values and buttons; scroll with the wheel.
choice-mouse-off = Keyboard only; the terminal keeps its own text selection.
choice-terminal-theme-off = The classic cds colors, readable with any terminal theme.
choice-terminal-theme-on = The 16 colors of your terminal theme.
choice-autosave-off = Changes wait until you press s.
choice-autosave-on = Saved and applied 1 second after your last change.
choice-updates-off = Never install updates automatically.
choice-updates-ask = Ask
choice-updates-ask-text = Ask for confirmation before installing each update.
choice-updates-auto-windows = Check at sign-in and install silently in the background.
choice-updates-auto-linux = Check when cds opens and install. Your password may be requested.
choice-workspaces-monitor = Current screen
choice-workspaces-monitor-text = Only the workspaces of the screen you are on.
choice-workspaces-all = All screens
choice-workspaces-all-text = Every workspace, on every screen.
choice-steam-ignore = Ignore
choice-steam-ignore-text = Recommended: one press, one action.
choice-steam-use = Use
choice-steam-use-text = Read them too, only if your real controller is not seen.
choice-input-xinput = Xbox and compatible controllers. Recommended.
choice-input-rawinput = PlayStation and other controllers, or if XInput fails in the background.
choice-focus-off = Respect Windows' focus protection. Recommended.
choice-focus-on = Work around it when the app's taskbar button only blinks.
unit-per-minute = { $n } per minute

## Interface: states, gestures, actions, bottom bar, messages, questions, help
checking = checking…
service-running = running
service-stopped = stopped
service-failed = failed (see the log below)
service-starting = starting…
service-not-installed = not installed (see INSTALL.md)
service-unknown = unknown ({ $detail })
gesture-single = single click
gesture-double = double click
gesture-combo = combo (hold { $hold })
wizard-gesture-combo = combo (hold another button, then this one)
wizard-action-workspace-number = workspace number…
wizard-action-show-app = show an app…
action-next-workspace = next workspace
action-previous-workspace = previous workspace
action-last-workspace = last workspace
action-workspace = workspace { $n }
action-show-app = show { $name }
action-show-missing-app = show an app (removed)
action-back-to-game = back to the game
action-open-cds = open Controller Desktop Switcher
if-focused-back-sentence = when pressed again, goes back to the game
if-focused-stay-sentence = when pressed again, stays on the app
hint-close-help = close help
    .short = close
hint-choose = choose
hint-confirm = confirm
hint-cancel = cancel
hint-press-button = press a button
    .short = press
hint-type = type
hint-add = add
hint-move = move
hint-remove-selected = remove selected
    .short = remove
hint-remove-this-one = remove this one
    .short = remove
hint-select = select
hint-select-none = select none
hint-select-all = select all
hint-change = change
hint-done = done
hint-stop-service = stop service
    .short = stop
hint-restart-service = restart service
    .short = restart
hint-start-service = start service
    .short = start
hint-disable = disable
hint-enable = enable
hint-delete = delete
hint-add-shortcut = add shortcut
    .short = shortcut
hint-add-app = add app
    .short = add
hint-remove-shortcut = remove shortcut
    .short = remove
hint-remove-shortcuts = remove shortcuts
    .short = remove
hint-rename = rename
hint-change-pressed-again = change pressed again
    .short = pressed again
hint-change-if-closed = change if closed
    .short = if closed
hint-delete-app = delete app
    .short = delete
    .short = hide
hint-reset = reset
    .short = reset
hint-save = save
hint-tabs = tabs
hint-help = help
hint-quit = quit
notice-hold-must-differ = The button to hold must be different: press another one.
notice-shortcut-disabled = "{ $name }" disabled: kept, but it does nothing.
notice-cannot-enable = Can't enable "{ $name }": "{ $other }" already uses it. Disable that one first.
notice-shortcut-enabled-app-off = "{ $name }" enabled, but { $app } is disabled: enable it in Apps.
notice-shortcut-enabled = "{ $name }" enabled.
notice-app-enabled = { $name } enabled.
notice-app-disabled =
    { $n ->
        [0] { $name } disabled.
        [one] { $name } disabled: its shortcut does nothing until you enable it.
       *[other] { $name } disabled: its { $n } shortcuts do nothing until you enable it.
    }
notice-gesture-taken = "{ $gesture }" is already used ({ $action }).
notice-emergency-combo = This combo is the emergency combo: pick other buttons.
notice-shortcut-added = Shortcut added.
notice-shortcut-added-shared = Shortcut added. Careful: your game also receives { $buttons }.
notice-cancelled = Cancelled.
notice-no-app-yet = No app yet: add one in the Apps tab first (open the app, then press a there).
notice-workspace-number = Type a workspace number from 1 to 99.
notice-app-added = Added { $name }. Press Enter to give it a controller shortcut.
notice-app-added-no-launch = Added { $name }. Press Enter to give it a shortcut (l: what to start if it is closed, optional).
notice-name-empty = The name cannot be empty.
notice-name-taken = "{ $name }" is already used by another app.
notice-renamed = Renamed.
notice-if-closed-changed = Changed what happens if it is closed.
notice-no-new-window = No new window found: open the app (Discord, browser…), then press a again.
notice-app-is-disabled = This app is disabled: press e to enable it first.
notice-if-focused = { $name }: { $what }.
notice-no-shortcut-to-remove = { $name } has no shortcut to remove.
notice-capture-failed = Your existing shortcuts could not be paused ({ $detail }): pressing one of their buttons now also triggers it.
notice-shortcuts-removed =
    { $removed ->
        [one] Shortcut removed
       *[other] { $removed } shortcuts removed
    }: { $left ->
        [0] { $name } has none now. Press Enter to give it one.
       *[other] { $name } has { $left } left.
    }
conflict-duplicate-second = same gesture as "{ $other }", which comes first: this one is never used
conflict-duplicate-first = "{ $other }" uses the same gesture and is never used
conflict-emergency = uses the emergency buttons: pick other buttons
conflict-single-delayed = waits for the double-click delay before firing, because "{ $other }" exists
conflict-delays-single = "{ $other }" waits for the double-click delay before firing
question-delete-shortcut = Delete the shortcut "{ $gesture }" → { $action }?
question-delete-this-shortcut = Delete this shortcut?
question-delete-app =
    { $n ->
        [0] Delete { $name }?
        [one] Delete { $name } and its shortcut?
       *[other] Delete { $name } and its { $n } shortcuts?
    }
question-remove-one = Remove the shortcut { $gesture } from { $name }? { $name } stays in your apps.
question-remove-all = Remove the { $n } shortcuts of { $name }? { $name } stays in your apps.
question-reset-autosave = Back to the defaults: only the settings (your apps and shortcuts stay), or everything? Autosave will save it right away.
question-reset = Back to the defaults: only the settings (your apps and shortcuts stay), or everything? Nothing is written until you save.
question-quit = Close the cds window?
notice-shortcut-deleted = Removed "{ $gesture }".
notice-app-deleted =
    { $n ->
        [0] Removed { $name }.
        [one] Removed { $name } and its shortcut.
       *[other] Removed { $name } and its { $n } shortcuts.
    }
notice-nothing-removed = Nothing removed.
notice-reset-done = Everything is back to the defaults.
notice-reset-settings-done = Settings are back to the defaults; apps and shortcuts are unchanged.
notice-reset-unsaved = Press s to save, or q to quit without saving.
notice-nothing-changed = Nothing changed.
notice-nothing-deleted = Nothing deleted.
button-save-and-quit = Save and quit
button-quit-without-saving = Quit without saving
button-cancel = Cancel
button-reset-settings = Settings only
button-reset-everything = Everything
button-quit = Quit
button-yes = Yes
button-no = No
notice-nothing-to-save = Nothing to save.
notice-file-changed-unsaved = The settings file was changed outside this window (another cds window, or cds config). Saving here replaces those changes.
notice-file-reloaded = Settings were changed outside this window: reloaded.
notice-file-changed-error = The settings file was changed outside this window and has an error: { $error }
notice-not-saved = Not saved: { $error }
notice-saved = Saved.
notice-saved-not-installed = Saved, but the service is not installed, so the settings are not in use yet (see INSTALL.md).
notice-saved-stopped = Saved. The service is stopped: press t on the dashboard to start it.
notice-saved-restarting = Saved. Restarting the service…
notice-saved-applied = Saved and applied: the service runs with your settings.
notice-saved-restart-failed = Saved, but the service could not be restarted: { $error }
notice-stopping = Stopping the service…
notice-stopped = Service stopped.
notice-stop-failed = Could not stop the service: { $error }
notice-starting = Starting the service…
notice-started = Service started.
notice-start-failed = Could not start the service: { $error }
notice-restarting = Restarting the service…
notice-restarted = Service restarted.
notice-restart-failed = Could not restart the service: { $error }
help-dashboard-t = start or stop the background service
help-dashboard-r = restart the service
help-dashboard-activity = Activity: what the service did with your presses, and the messages of this window
help-shortcuts-a = add a shortcut: press the controller button, pick the gesture, then the action
help-shortcuts-e = disable or enable the selected shortcut (kept, but does nothing while disabled)
help-shortcuts-d = delete the selected shortcut (asks first)
help-shortcuts-game = The game also receives every press: prefer buttons your game does not use
help-apps-enter = give the selected app a controller shortcut (press the button, pick the gesture)
help-apps-a = add an app: open it first, then pick its window
help-apps-x = remove shortcuts of the app: one, several or all (the app stays)
help-apps-n = rename the selected app
help-apps-f = change what pressing the shortcut again does: go back to the game, or stay on the app
help-apps-l = change what happens if the app is closed: the command that starts it (empty = nothing)
help-apps-e = disable or enable the app: while disabled its shortcuts do nothing
help-apps-d = delete the app and its shortcuts (asks first)
help-settings-up-down = choose a setting
help-settings-enter = change it with ←/→, then Enter
help-settings-plus-minus = change it directly
help-settings-r = back to the defaults: settings only, or everything (asks first)
help-s = save and apply
help-tabs = switch tab
help-esc = close what is open; otherwise asks to quit
help-q = quit now (asks only about unsaved changes); the background service keeps running
help-mouse = Mouse: click a tab, a row, a value or a button; double-click opens; the wheel scrolls

## Pages and windows
key-enter = Enter
key-esc = Esc
key-space = Space
key-tab = Tab
key-controller = controller
badge-service-applying = ● SERVICE: APPLYING…
badge-service-on = ● SERVICE ON
badge-service-starting = ● SERVICE STARTING
badge-service-off = ○ SERVICE OFF
badge-service-failed = ✗ SERVICE FAILED
badge-service-not-installed = ✗ SERVICE NOT INSTALLED
badge-service-unknown = ? SERVICE
badge-editing = ● EDITING
badge-saving = ● SAVING…
badge-unsaved = ● UNSAVED CHANGES (s)
badge-saved = ✓ SAVED
toast-dismiss = any key to dismiss
status-service = Service
status-system = System
status-hyprland = Hyprland
status-settings = Settings
status-built-in-defaults = built-in defaults
panel-status = Status
panel-your-shortcuts = Your shortcuts
panel-controllers = Controllers
panel-activity = Activity
panel-last-buttons = Last buttons
panel-selected-shortcut = Selected shortcut
panel-your-apps = Your apps
panel-details = Details
panel-how-it-works = How it works
dashboard-no-shortcut = No shortcut yet: add one in the Shortcuts tab.
dashboard-no-controller = No controller plugged in.
dashboard-no-activity = Nothing yet. Use a shortcut on your controller and it shows up here.
dashboard-no-press = Press a button on a controller…
linux-only = Linux only
state-on = on
state-off = off
shortcuts-empty = No shortcut yet. Press `a` to add one.
column-button = BUTTON
column-gesture = GESTURE
column-action = ACTION
column-app = APP
column-shortcuts = SHORTCUTS
detail-state = State
detail-press = Press
detail-does = Does
detail-game = Game
detail-conflicts = Conflicts
detail-conflicts-none = none
detail-emergency = Emergency
detail-emergency-hold = hold
detail-emergency-for = for { $seconds } s: every shortcut off / on
detail-emergency-off = off (Settings → Emergency switch)
detail-game-rarely = rarely uses this button
detail-game-also = also receives
detail-status = Status
detail-window = Window
detail-window-class = class "{ $class }"
hint-to-disable = to disable
hint-to-enable = to enable
hint-to-add-one = to add one
hint-to-change = to change
hint-to-set-command = to set a command
apps-empty = No app yet.
apps-empty-how = Open Discord, your browser… then press `a` and pick its window.
apps-select-one = Select an app to see what its shortcut does.
apps-and-more = and { $n } more
apps-no-shortcut = no shortcut yet
how-step-1 = `1` Open the app, press `a` here and pick its window.
how-step-2 = `2` Select it, press `Enter`, then the controller button you want.
how-step-2-save = `s` to save.
how-nothing-sent-windows = Nothing is sent to the game: Windows only changes which window is in front.
how-nothing-sent-hyprland = Nothing is sent to the game: Hyprland only changes which window is in front.
app-off-detail = off: its shortcuts do nothing
app-open = open
app-not-open = not open
app-none-yet = none yet
app-shortcuts-keys = `Enter` to add, `x` to remove
behavior-shortcut = Shortcut
behavior-brings-to-front = brings { $name } to the front
behavior-back-to-game = goes back to the game
behavior-stays = stays on the app
behavior-pressed-again = Pressed again
behavior-if-closed = If closed
behavior-starts = starts { $command }
behavior-nothing-happens = nothing happens
setting-range = from { $min } to { $max }
setting-edit-keys = `←/→` change   `Enter` done
setting-change-key = `Enter` change
about-not-installed = not installed by the install script
about-system = System
about-terminal = Terminal
about-installed = Installed
about-updates = Updates
about-updates-value = { $mode } · check now: cds update --check
about-settings-file = Settings file
about-user-guide = User guide
about-diagnostics = Diagnostics
wizard-title = Add a shortcut
wizard-gesture = Gesture
wizard-button = Button
wizard-no-controller = No controller is connected: plug one in, or press Esc.
wizard-press-button = Press the button you want to use on your controller.
wizard-paused = Existing shortcuts are paused meanwhile.
wizard-how-press = How do you press it?
wizard-combo-with = Combo with
wizard-press-hold = Now press the button to HOLD first
wizard-hold-example = (for example View).
wizard-what = What should it do?
wizard-workspace-number = Workspace number (1-99)
wizard-which-app = Which app?
form-pick-window = Pick the window of the app to add:
form-add-app-title = Add an app
form-new-name = New name for { $name }:
form-launch-command = Command that starts { $name } when it is closed
form-launch-empty = (empty = never start it)
form-rename-title = Rename
form-remove-which = Which shortcuts of { $name } do you want to remove?
form-remove-none-selected = Nothing selected: Enter removes the highlighted shortcut.
form-remove-selected = { $n } of { $total } selected: Enter removes them. { $name } stays in your apps.
form-remove-title = Remove shortcuts
quit-service-keeps-running = The background service keeps running: your controller shortcuts keep working.
quit-service-not-installed = The background service is not installed.
quit-service-stopped = The background service is stopped: shortcuts do nothing until you start it.
quit-unsaved = You have unsaved changes.
quit-saved-first = Your last changes are saved first.
dialog-reset-title = Reset
dialog-remove-title = Remove shortcut
dialog-delete-title = Delete
help-tab-title = { $tab } tab
help-title = Help

## Status, controllers, terminal, startup
age-just-now = just now
age-seconds = { $n } s ago
age-minutes = { $n } min ago
notice-service-failed-to-start = The service failed to start: see the activity log on the dashboard.
notice-service-not-running-now = The service is not running (now: { $now }).
notice-service-not-stopped-now = The service is not stopped (now: { $now }).
controller-used = used
controller-used-missing = used · not available here: { $buttons }
controller-ignored-virtual = ignored: virtual controller (Steam Input…)
controller-ignored-permissions = ignored: missing permissions (see cds-probe info)
controller-ignored-only = ignored: not in [controllers] only
status-windows-summary = Windows · app focus (no virtual desktops)
service-did-not-stop = the service did not stop within 3 s
terminal-colors-24 = 24-bit colors
terminal-colors-256 = 256 colors
terminal-colors-16 = 16 colors
terminal-background-dark = dark background
terminal-background-light = light background
terminal-background-unknown = background unknown (dark assumed)
error-no-config-folder = cannot find the configuration folder (HOME or APPDATA is not set)
notice-settings-error = Your settings file has an error, so the defaults are shown ({ $error }). Saving replaces it; the old file is kept as .bak.
notice-startup-service-stopped = The service is not running, so your controller does nothing yet. Press t on the dashboard to start it.
notice-startup-not-installed = The background service is not installed: see INSTALL.md.

## Command line
cli-about = Controller Desktop Switcher: show your apps, go back to the game (and switch Hyprland workspaces) with your controller.
cli-long-about =
    Controller Desktop Switcher: show your apps, go back to the game (and switch Hyprland workspaces) with your game controller.

    Run cds without a command to open the settings window. The background service listens to your controllers without ever intercepting them: the game keeps every press.
cli-heading-commands = Commands
cli-flag-help = Print help
cli-flag-version = Print version
cli-examples-heading = Examples:
cli-examples-linux =
    cds                          open the settings window
    cds status                   is the service running? which controllers?
    cds action next_workspace    test a workspace switch without the controller
    cds action focus_app Discord  bring Discord to the front now
    cds logs -f                  follow what the service does
    cds update                   install the latest version (asks your password once)
    cds config updates ask       be asked about new versions when cds opens
cli-examples-windows =
    cds                          open the settings window
    cds status                   is the service running? which controllers?
    cds action focus_app Discord  bring Discord to the front now
    cds update                   install the latest version
    cds config updates auto      update automatically at every sign-in (silent)
    cds report -o report.txt     diagnostic report to share
cli-examples-footer-linux =
    Tab completion is installed for bash, zsh and fish by the package.
    More help: cds help <command>  ·  /usr/share/doc/controller-desktop-switcher/USER_GUIDE.md
cli-examples-footer-windows =
    Tab completion (PowerShell):  cds completions powershell | Out-String | Invoke-Expression
    More help: cds help <command>  ·  docs\USER_GUIDE.md
cli-cmd-ui = Open the settings window (same as cds without a command)
cli-cmd-status = Show the service, controllers, shortcuts and configuration at a glance
cli-cmd-start = Start the background service
cli-cmd-stop = Stop the background service
cli-cmd-restart = Restart the service (applies a configuration edited by hand)
cli-cmd-check = Check what is detected: desktop, controllers, shortcuts, apps (executes nothing)
cli-cmd-action = Run one action now, without the controller
cli-cmd-logs = Show what the service did (recognised gestures, actions, errors)
cli-cmd-update = Look for a new version and install it
cli-cmd-config = Configuration: where it is, show it, reset it, automatic updates
cli-cmd-report = Write a diagnostic report to share when something does not work (no serial numbers, no window titles)
cli-cmd-completions = Print the tab-completion script for a shell
cli-arg-action = Action to run (Tab lists them)
cli-arg-action-value = App name for focus_app, number for workspace
cli-arg-logs-follow = Keep printing new lines (Ctrl+C to stop)
cli-arg-logs-lines = Number of lines to show
cli-arg-update-check = Only tell whether a new version exists
cli-arg-update-yes = Do not ask before installing
cli-arg-report-output = Write the report to this file instead of the screen
cli-arg-completions-shell = Shell to print the script for
cli-config-path = Print the path of the configuration file
cli-config-show = Print the configuration in use
cli-config-reset = Put everything back to the defaults (a .bak copy of your file is kept)
cli-arg-config-reset-yes = Do not ask for confirmation
cli-config-updates = How updates are installed: show, or choose off, ask or auto
cli-arg-config-updates-mode = off, ask or auto (nothing: show the current choice)
cli-update-choice-off = Never look for updates
cli-update-choice-ask = Every time cds opens, look and ask before installing
cli-update-choice-auto = Windows: at sign-in, in the background, silently. Linux: when cds opens, without asking
cli-updates-off = off
cli-updates-ask = ask when cds opens
cli-updates-auto-windows = automatic (at sign-in, in the background, silent)
cli-updates-auto-linux = automatic (when cds opens, no question; pacman asks your password)
cli-action-focus-app = bring an app to the front (or start it)
cli-action-last-workspace = the workspace you were on before
cli-action-workspace = workspace number N
cli-actions-heading = Actions:
cli-actions-apps-note = Apps are the names from the Apps tab of cds (Tab completes them).
cli-update-help-windows =
    Asks git for the latest commit of main (in your clone, with your usual git access), then runs
    install.ps1 from your clone: git pull, build, install for your user (no administrator rights).
cli-update-help-linux =
    Asks git for the latest commit of main (in your clone, with your usual git access), then runs ./install.sh
    from your clone: git pull, build, install the package (password asked once).
cli-prompt-default-yes = [Y/n]
cli-prompt-default-no = [y/N]
cli-config-error =
    { $error }
    Fix the file, or start over with: cds config reset
cli-cannot-run = cannot run { $program }: { $error }
cli-service-failed = failed
cli-service-not-installed = not installed
cli-see-install = see INSTALL.md
cli-row-desktop = Desktop
cli-none-connected = none connected
cli-shortcuts-count =
    { $off ->
        [0] { $active } active
       *[other] { $active } active, { $off } disabled
    }
cli-no-apps = none (Apps tab in cds)
cli-row-config = Config
cli-config-not-written = not written yet: defaults
cli-row-note = Note
cli-error-not-installed = the service is not installed (see INSTALL.md).
cli-no-log-yet = no log yet ({ $path }): { $error }
cli-looking-for-update = Looking for a new version…
cli-up-to-date = Up to date
cli-update-available = New version available:
cli-install-with = Install it with: cds update
cli-install-now = Install it now?
cli-install-now-password = Install it now? (your password is asked once)
cli-not-installed = Not installed.
cli-updating-from = Updating from { $dir }
cli-updated = Updated.
cli-config-defaults-used = { $path } does not exist yet: these defaults are used.
cli-reset-question = Reset ALL settings, apps and shortcuts to the defaults?
cli-defaults-written = Defaults written to
cli-previous-kept = Your previous file is kept as { $path }
cli-restarted-new-config = Service restarted with the new configuration.
cli-looking-before-open = Looking for a new version before opening cds…
cli-updated-reopening = Updated. Opening the new version…
cli-update-failed = Update failed:
cli-open-anyway = Press Enter to open cds anyway.
cli-cannot-reopen = cannot open the new cds: { $error }
cli-error-prefix = error:
cli-complete-app = app from your configuration

## About
about-guide-in-repo = docs/USER_GUIDE.md in the repository

## Update channel
setting-update-channel = Update channel
setting-update-channel-summary = Which versions updates install.
setting-update-channel-more = Releases are tagged versions (vX.Y.Z). An update never goes back to an older version. One-off: cds update --dev.
choice-channel-stable = Releases
choice-channel-stable-text = Published versions only. Recommended.
choice-channel-dev = Development
choice-channel-dev-text = Every new commit on main: newest, less tested.
cli-arg-update-dev = Development version: the latest commit of main instead of the latest release (this time only)
cli-config-channel = What updates follow: releases (stable) or every commit of main (dev)
cli-arg-config-channel = stable or dev (nothing: show the current choice)
cli-channel-stable = releases (published versions)
cli-channel-dev = development (every commit of main)
cli-looking-for-dev = Looking for a new development version (main)…
cli-no-release = No release is published yet: you keep { $current }. Development version: cds update --dev

# Arrêt d'urgence (Settings)
choice-emergency-on = Hold the combo to turn every shortcut off or back on.
choice-emergency-off = No combo: shortcuts stay on, the buttons are free.
choice-emergency-view-menu = The two small buttons in the middle (default).
choice-emergency-sticks = Press both sticks.
choice-emergency-bumpers = Both bumpers.
choice-emergency-other = Other buttons…
choice-emergency-other-text = Press the two buttons you want on your controller.
choice-emergency-notify-on = A notification confirms each change.
choice-emergency-notify-off = No notification; the change is in the activity log.

# Console intégrée
console-stopped = Stopped.
console-terminal-only = This command needs the real terminal.
console-cmd-help = Show the commands, or the help of one (help config)
console-cmd-clear = Clear the console
console-unclosed-quote = A quote is not closed: add the missing " or '.
console-hidden = "{ $command }" only makes sense in a terminal: run cds { $command } there.
console-error-hint = Type help, help <command>, or ? while typing.
console-help-title = Commands (type them without cds):
console-help-footer = ↑/↓ choose · Tab completes · Enter runs · ? help for what you are typing · Esc leaves the line
console-help-unknown = Unknown command "{ $command }".
console-job-lost = The command stopped without an answer.
console-busy = A command is still running: wait for it, or press Esc to stop it.
console-exit-code = Finished with code { $code }.
tab-console = Console
console-welcome = Results appear here. Choose a command in the list below (↑/↓ then Enter), or type it: the list narrows as you type.
console-scrolled = { $n } lines below (PgDn)
console-more-suggestions = …and { $n } more
console-running = Running { $command }…
console-running-stop = Running { $command }… Esc stops it
console-input-title = Command
console-placeholder = type a command, or choose one below
console-cannot-stop = This command changes something: it cannot be stopped half-way. Wait for it.
console-not-run = Not run.
question-run-command = Run "{ $command }"? It is hard to undo.
dialog-run-title = Run
hint-stop = stop
hint-run = run
hint-complete = complete
hint-back = back
hint-clear = clear
help-console-enter = run the command; on an unfinished one, take the suggestion and show what comes next
help-console-tab = take the highlighted suggestion (the grey text)
help-console-question = help for the command being typed (help, help <command> also work)
help-console-scroll = scroll the output
help-console-esc = stop a command that only reads; empty the line; leave the line (Tab and 1-5 change tab again)
help-console-note = Only cds commands run here, with the same rules as the command line. The update install opens the terminal (it asks your password).
console-press-enter = Press Enter to go back to cds.
about-tools = Tools (they run in the Console)
tool-check = Check the configuration
tool-update-check = Look for a new version
tool-update = Install the new version
tool-report = Write a diagnostic report
tool-logs = Show the service log
tool-config = Show the configuration file
hint-test = test
help-shortcuts-t = test the selected shortcut now (its action runs, as with the controller)
help-settings-tools = in About: the tools (check, updates, report, log, configuration)
notice-testing = Testing: { $command }
console-group-recent = Recent
console-group-service = Service
console-group-diagnostics = Diagnostics
console-group-configuration = Configuration
console-group-updates = Updates
console-group-actions = Actions
console-group-console = Console
console-group-next = Next
console-recent = used recently
console-arg-command = command
console-commands = Commands
console-suggestions = Suggestions
console-details = Details
console-detail-empty = Choose a command to see what it does.
console-detail-choose = Choose:
console-detail-parameters = Parameters:
console-detail-required = required
console-detail-optional = optional
console-detail-values = values:
console-detail-options = Options:
console-detail-default = default
console-detail-example = Example:
console-class-read = Only reads: changes nothing (Esc stops it).
console-class-config = Changes a setting.
console-class-act = Acts on the service or the desktop.
console-class-destructive = Hard to undo: asks first.
console-class-terminal = Runs in the terminal (your password is asked).
console-incomplete = Not finished: choose what comes next in the list.
console-input-unfocused = Press Enter (or click here) to type a command
hint-type-command = type a command
hint-scroll = scroll
hint-leave-line = leave the line
help-console-focus = give the command line the focus (from any tab: ":")
help-console-choose = choose in the list (all commands, recent ones first; it narrows as you type)
wizard-emergency-title = Emergency switch buttons
wizard-emergency-first = Press the FIRST button of the emergency switch on your controller.
wizard-emergency-first-was = First button:
wizard-emergency-second = Now press the SECOND button.
wizard-emergency-note = Shortcuts are paused while you choose. Esc cancels.
notice-emergency-buttons = Emergency switch: hold { $pair }.
notice-equivalent = (Console: { $command })
console-legend-more = subcommands
setting-controller-nav = Controller navigation
setting-controller-nav-summary = Use cds with the controller while its window is in front.
setting-controller-nav-more = D-pad moves (hold to repeat), A confirms, B goes back, X next choice, Y help, LB / RB change tab.
choice-controller-nav-off = The controller only does your shortcuts.
choice-controller-nav-buttons = Its buttons
choice-controller-nav-buttons-text = D-pad, A, B, X, Y, LB, RB drive cds; your other shortcuts keep working.
choice-controller-nav-all = Everything
choice-controller-nav-all-text = Every shortcut paused while cds is in front (except the emergency switch).
