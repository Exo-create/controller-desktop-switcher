# User guide

Controller Desktop Switcher turns controller gestures (a double click on R3, a combo such as View + R3…) into desktop actions: bring an app to the front, go back to the game, and on Hyprland switch workspaces. Two programs are involved:

- **the service** (`cds-daemon`), which listens to your controllers in the background and does the actions;
- **`cds`**, the settings window, which runs in a terminal. You only need it to change settings.

Installation: see [INSTALL.md](../INSTALL.md).

## First launch

Open `cds` (Start menu on Windows; type `cds` in a terminal on Omarchy).

- The **top bar** shows the version, the service state (`SERVICE ON` / `OFF`) and `UNSAVED CHANGES` when you have changes that are not saved.
- The **bottom bar** lists only the keys that do something right now. `?` explains the current tab.
- `←` / `→` (or `Tab`, `1`–`4`) switch tabs. `s` saves and applies. `q` quits; it asks first if something is not saved.

If the service is off, press `t` on the Dashboard. "Saved and applied" only appears once the service has been seen running with your new settings. If it fails to start, the message says so.

### Default shortcuts

| Gesture | Linux / Hyprland | Windows |
| --- | --- | --- |
| double click R3 | next workspace (current screen) | back to the game |
| double click L3 | previous workspace | — |
| Share (Xbox Series) | last workspace | — |
| hold View + Menu for 3 s | all shortcuts off / back on | same |

## Tabs

### Dashboard

Service state, Hyprland state (Linux), your shortcuts at a glance, connected controllers, the last buttons pressed, and an activity log: what the service did (`[OK]`, `[IGNORED]`, `[FAILED]`) and the messages of this window. `t` starts or stops the service, `r` restarts it.

### Shortcuts

- `a` adds a shortcut. Press the button on your controller, then choose the gesture (single click, double click, combo), then the action.
- `e` (or space) disables or enables a shortcut without deleting it. Re-enabling one is refused if another active shortcut already uses the same gesture.
- `d` deletes it; you are asked to confirm.

Actions available: next / previous / last / numbered workspace (Hyprland only), **show an app**, **back to the game**. On Windows only the last two are offered.

### Apps

Apps are windows you want to call with the controller: Discord, a browser, Spotify…

1. Open the app, then in `cds` → **Apps** press `a` and pick its window.
2. Press `Enter` on the app, press the controller button you want, and choose the gesture. That is its shortcut.
3. `s` to save.

Other keys: `n` renames, `l` sets the command that starts the app when it is closed (filled in for you when possible; empty means never start it), `f` chooses what a second press does (go back to the game, or stay on the app), `e` disables or enables the app (its shortcuts do nothing while it is off), `d` deletes it and its shortcuts.

### Settings

`↑` / `↓` choose a setting; `Enter` to edit, `←` / `→` to adjust, `Enter` when done (`+` / `-` also adjust directly).

| Setting | What it does |
| --- | --- |
| Double-click delay | maximum time between the two presses of a double click (150–600 ms) |
| Pause between actions | minimum time between two actions, so a burst of presses cannot switch twice |
| Workspaces | "current screen only" or "all screens" (Hyprland) |
| Emergency hold | how long to hold View + Menu to turn shortcuts off / on |
| Ignore virtual controllers | ignores copies created by Steam Input, to avoid double actions |
| Max actions per minute | safety limit; beyond it, shortcuts pause |
| Look | rounded (needs a Nerd Font), square, or auto |
| Windows focus assist | Windows only, off by default: see Troubleshooting |

## How "show an app" and "back to the game" behave

- The shortcut brings the app to the front. On Hyprland it switches to the app's workspace, or shows it from a special workspace. If the app is closed and a start command is set, it is started.
- Pressing the same shortcut again goes back to the window you were on (normally the game). You can change this with `f`.
- A **back to the game** shortcut works from anywhere. It returns to the remembered window. Without one: on Linux it picks a Steam game window (`steam_app_*`), then a fullscreen window, then the previous workspace; on Windows it picks a window covering the whole screen, and otherwise tells you that no game window is known yet (show an app from the game once first).

**The game also receives every press.** The controller is only listened to. Choose buttons your game does not use, or use combos with View. If a shortcut gets in the way during a game, hold View + Menu for 3 seconds to turn them all off.

## Supported controllers

- **Linux:** any device the kernel exposes as a gamepad. Verified on real hardware: Xbox Series X|S (USB), Mamba with its 2.4 GHz dongle (Xbox 360 mode, no Share button).
- **Windows:** XInput controllers, up to four. Windows does not report Share, the Xbox button or back paddles through XInput. **Not yet verified with a real controller.**

## Editing the configuration file (optional)

Everything can be done in `cds`. The file is:

- Linux: `~/.config/controller-desktop-switcher/config.toml` (`cds-daemon init-config` writes a commented default);
- Windows: `%APPDATA%\controller-desktop-switcher\config.toml`.

Gestures: `single_click`, `double_click`, `combo`. Actions: `next_workspace`, `previous_workspace`, `last_workspace`, `workspace` (with `number`), `focus_app` (with `app = "Name"`), `back_to_game`. Apps are `[[apps]]` entries with `name`, `class` (window class on Linux, executable name on Windows; case-insensitive; a trailing `*` matches a prefix), optional `launch`, and `if_focused = "back"` or `"stay"`. A shortcut or app can carry `enabled = false`. An invalid file is never applied: the service refuses it and the error names the faulty part (`cds-daemon check` shows it too). Restart the service after editing by hand (`r` in `cds`).

## Command line

| Command | Linux | Windows |
| --- | --- | --- |
| what is detected (desktop, controllers, shortcuts, apps) | `cds-daemon check` | `cds-daemon.exe check` |
| test an action without the controller | `cds-daemon action focus_app Discord`, `cds-daemon action back_to_game` | same |
| start / stop / state of the service | `systemctl --user start\|stop\|status cds-daemon` | `cds-daemon.exe start\|stop\|status` |
| live log | `journalctl --user -u cds-daemon -f` | `%LOCALAPPDATA%\controller-desktop-switcher\cds-daemon.log` |
| run without doing anything (gestures are only logged) | `cds-daemon --dry-run` | — |

Diagnostics (`cds-probe`), which never perform any action:

| Linux | Windows | Purpose |
| --- | --- | --- |
| `cds-probe list` (`--all`) | `cds-probe.exe list` | detected controllers |
| `cds-probe info N` | — | details of `/dev/input/eventN` |
| `cds-probe monitor N` | `cds-probe.exe monitor [seconds]` | live button events |
| `cds-probe passive-check N` | — | proves two readers receive the same events |
| — | `cds-probe.exe background-check [seconds]` | checks that the controller is still read while another window is in front |
| `cds-probe identify N --output pad.toml` | — | press each button to identify it |
| `cds-probe gestures N` | — | shows recognised gestures, executes nothing |
| `cds-probe report --output report.txt` | — | report for troubleshooting (no serial numbers) |

## Troubleshooting

| Problem | What to do |
| --- | --- |
| Nothing happens when I press | Is the top bar `SERVICE ON`? Is the controller listed on the Dashboard? Are shortcuts turned off (View + Menu)? Look at the activity log. |
| Double clicks are missed | Raise the double-click delay in Settings. |
| Actions happen twice (Steam) | Keep "Ignore virtual controllers" on. |
| Linux: "Hyprland not found" | Workspaces and app focus need Hyprland. Other desktops are not supported. |
| Windows: the app's taskbar button blinks but the app does not come forward | Windows refused to give the focus to a background program. Try again from the game, or enable **Windows focus assist** in Settings (see [SECURITY.md](../SECURITY.md#windows-foreground-lock)). |
| Windows: the game minimises when the app appears | The game uses exclusive fullscreen. Switch it to borderless windowed. |
| Windows: nothing happens while a game is in front | Run `cds-probe.exe background-check`; report the result if it says `FAILED`. |
| Boxes or question marks in `cds` | Settings → Look → square (or `NERD_FONTS=0`). |
| Colours look wrong | `cds` uses true colour when the terminal announces it (`COLORTERM`), otherwise 16 colours. `NO_COLOR=1` turns colours off. |
