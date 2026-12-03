# Controller Desktop Switcher

Switch workspaces and bring Discord, your browser or Spotify to the front with your game controller, then jump back to the game, without ever getting in the way of the game.

Linux / Hyprland (Omarchy): workspaces and apps. Windows 10 / 11: apps only (Windows has no public API for virtual desktops).

## Install (Arch Linux / Omarchy package)

```bash
sudo pacman -S --needed github-cli && gh auth login     # once: the repository is private
gh repo clone Exo-create/controller-desktop-switcher
cd controller-desktop-switcher
./install.sh
```

`./install.sh` pulls the latest version, builds a real pacman package (`makepkg -si`), starts the service and opens the interface. Run the same command to **update**.

**Uninstall:** `sudo pacman -R controller-desktop-switcher`  ·  **Installed files:** `pacman -Ql controller-desktop-switcher`

The package installs `cds`, `cds-daemon`, `cds-probe` in `/usr/bin` and a systemd user service enabled for every user's graphical session. No configuration needed. Your settings live in `~/.config/controller-desktop-switcher/` and are kept on uninstall.

## Install (Windows)

1. On GitHub, open **Actions** → the latest green **ci** run → download **controller-desktop-switcher-windows** (a zip).
2. Unzip it into a folder of your choice, for example `%LOCALAPPDATA%\Programs\cds`.
3. Open **Windows Terminal** in that folder and run `.\cds.exe`.
4. In `cds`, press `t` on the dashboard: the service starts, and from now on it starts with Windows (stop it with `t` again).

To uninstall: in `cds`, `t` to stop (this also removes the start-with-Windows entry), then delete the folder. Settings live in `%APPDATA%\controller-desktop-switcher`, the log in `%LOCALAPPDATA%\controller-desktop-switcher`.

What works on Windows: "show an app" (Discord, browser, Spotify...) and "back to the game", with the same gestures as on Linux. Controllers are read through XInput (Xbox controllers and XInput-mode controllers such as the Mamba dongle). Windows does not report Share, the Xbox button or back paddles through XInput. Fullscreen-exclusive games are minimised when another window comes to the front: prefer borderless windowed mode.

Before relying on it, run `.\cds-probe.exe background-check` once (see [docs/TESTING.md](docs/TESTING.md), section W).

## The interface: `cds`

Run `cds` in a terminal. The top bar always shows whether the service runs and whether you have unsaved changes; the bottom bar lists only the keys that do something right now, and `?` explains the current tab.

- **Dashboard**: service status, Hyprland, your shortcuts at a glance, connected controllers, activity log (service actions and messages of this window), last buttons pressed. `t` starts / stops the service, `r` restarts it.
- **Shortcuts**: `a` adds a shortcut — press the button on your controller, choose the gesture (double click, single click, combo), choose the action (workspace, "show an app...", "back to the game"). `d` deletes. `e` (or space) disables / enables a shortcut without deleting it.
- **Apps**: open the app (Discord, browser...), press `a` and pick its window. Then `Enter` on it and press the controller button you want: that is its shortcut. `n` renames, `l` sets the command that starts it when it is closed (filled in for you when possible), `f` chooses what a second press does (go back to the game, or stay), `e` disables / enables an app (its shortcuts do nothing while it is off), `d` deletes.
- **Settings**: look (rounded or square, see below), double-click delay, pause between actions, current screen or all screens, emergency hold time... `Enter` to change a value with `←` / `→`, `Enter` again when done.
- `←` / `→` (or `Tab`, `1`-`4`) switch tabs everywhere. `s` saves and applies: "Saved and applied" only appears once the service is seen running with the new settings. `q` quits (asks first if something is not saved). Deleting always asks for confirmation.


### Rounded or square look

`cds` draws rounded badges and panels with the half-circle glyphs of Nerd Fonts (Omarchy's default font is a Nerd Font). With "auto", it reads your terminal's font (Alacritty, Kitty, Ghostty config, or `omarchy-font-current`) and falls back to square corners when no Nerd Font is found. If you see boxes or question marks, set Settings → Look to "square". `NERD_FONTS=0` / `NERD_FONTS=1` also force it.

## Default shortcuts

| Gesture | Action |
| --- | --- |
| double click R3 | next workspace (same screen) |
| double click L3 | previous workspace |
| Share (Xbox Series) | last workspace |
| hold View + Menu for 3 s | turn all shortcuts off / back on |

### Showing an app and going back to the game

1. Open Discord, then in `cds` → **Apps**: `a`, pick the Discord window.
2. Still in **Apps**, `Enter` on Discord, press a controller button and pick the gesture (for example View + R3 as a combo). `s` to save.

In game, the shortcut brings Discord to the front (Hyprland switches to its workspace, or opens it from a special workspace). If Discord is closed, it is started. Pressing the same shortcut again goes back to the window you were on (the game). A "back to the game" shortcut does the same from anywhere; without a remembered window it picks a Steam game window (`steam_app_*`), then a fullscreen window, then the previous workspace.

The game also receives every button press (the controller is only listened to, never intercepted). If the double click on R3 / L3 does something annoying in a game, hold View + Menu to turn shortcuts off, or pick other buttons (see Customising).

Supported controllers: anything the Linux kernel exposes as a gamepad. Tested: Xbox Series X|S (USB), Mamba with its 2.4 GHz dongle (Xbox 360 mode, no Share button).

## Everyday commands

```bash
journalctl --user -u cds-daemon -f      # live log: every recognised gesture and action
systemctl --user stop cds-daemon        # stop immediately
systemctl --user start cds-daemon       # start again
cds-daemon check                        # what is detected: Hyprland, controllers, shortcuts, apps
cds-daemon action focus_app Discord     # test an app without the controller
cds-daemon action back_to_game
```

## Customising by hand (optional)

Everything can be done in `cds`. If you prefer the file:

```bash
cds-daemon init-config                  # writes ~/.config/controller-desktop-switcher/config.toml
systemctl --user restart cds-daemon     # after editing
```

The file is commented. Gestures: `single_click`, `double_click`, `combo` (hold one button, press another). Actions: `next_workspace`, `previous_workspace`, `last_workspace`, `workspace` (with `number`), `focus_app` (with `app = "Name"`), `back_to_game`. Apps are `[[apps]]` entries with `name`, `class` (window class, case-insensitive, a trailing `*` matches a prefix), optional `launch` and `if_focused = "back"` or `"stay"`. Button codes come from `cds-probe identify`. An invalid file is never applied: the service tells you which line is wrong.

## Safety for the game (enforced by the code)

- Controllers are opened **read-only**; the kernel confirms it on every open, otherwise the controller is skipped.
- **Never** an exclusive grab, never a write to the controller, never a virtual controller, never injected keys. `crates/input/tests/no_grab.rs` fails if such an operation appears in the code.
- Hyprland is only reached through its official socket, one short connection per command, 500 ms timeout. A slow command never delays controller reading.
- No overlay, no busy loop (the service sleeps until an event arrives), one instance at a time. The systemd unit caps CPU at 5 % and memory at 64 MB.
- Hyprland 0.55+ with a Lua config uses a new `dispatch` syntax: both syntaxes are supported automatically.

## Diagnostics (`cds-probe`)

| Command | Purpose |
| --- | --- |
| `cds-probe list` | detected controllers (node, VID:PID, bus, driver); `--all` for every input device |
| `cds-probe info 5` | details of `/dev/input/event5`: maker, connection, buttons and axes |
| `cds-probe monitor 5` | live events, automatic reconnection |
| `cds-probe passive-check 5` | proves two readers receive the same events (shared reading) |
| `cds-probe identify 5 --output pad.toml` | wizard: press each button to identify it |
| `cds-probe gestures 5` | test mode: shows recognised gestures, executes nothing |
| `cds-probe report --output report.txt` | full report for troubleshooting (no serial numbers) |

`cds-daemon --dry-run` runs the service without executing anything (gestures are only logged).

## Development

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

```text
crates/gestures/   gesture engine and evdev adapter, no system dependency
crates/input/      passive evdev reading, hot-plug watching (Linux)
crates/config/     validated TOML configuration
crates/wm/         Hyprland control (official socket)
crates/daemon/     cds-daemon service
crates/probe/      cds-probe diagnostics
crates/tui/        cds terminal interface (ratatui)
packaging/         systemd user unit, Arch PKGBUILD
docs/              testing checklist, real-hardware results
```

Manual test checklist: [docs/TESTING.md](docs/TESTING.md). Results on real hardware: [docs/RESULTS.md](docs/RESULTS.md).
