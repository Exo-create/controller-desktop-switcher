# Controller Desktop Switcher

Switch workspaces with your game controller while playing, without ever getting in the way of the game.

Linux / Hyprland (Omarchy) today. Application focus and a settings window are next; Windows comes after.

## Install (Arch Linux / Omarchy package)

```bash
sudo pacman -S --needed base-devel rust git github-cli
gh auth login                                   # once: the repository is private
gh repo clone Exo-create/controller-desktop-switcher
cd controller-desktop-switcher/packaging/arch
makepkg -si                                     # builds, tests and installs the package
systemctl --user start cds-daemon               # only this first time (afterwards it starts with your session)
```

No configuration needed: the default shortcuts work right away.

| | |
| --- | --- |
| Update | `git pull && cd packaging/arch && makepkg -si`, then `systemctl --user restart cds-daemon` |
| Uninstall | `sudo pacman -R controller-desktop-switcher` |
| Installed files | `pacman -Ql controller-desktop-switcher` |

The package installs `cds`, `cds-daemon`, `cds-probe` in `/usr/bin` and a systemd user service enabled for every user's graphical session. Your settings live in `~/.config/controller-desktop-switcher/` and are kept on uninstall.

## The interface: `cds`

Run `cds` in a terminal:

- **Dashboard**: service status, Hyprland, connected controllers, live service log, last buttons pressed. `t` starts / stops the service, `r` restarts it.
- **Shortcuts**: `a` adds a shortcut — press the button on your controller, choose the gesture (double click, single click, combo), choose the action. `d` deletes.
- **Settings**: double-click delay, pause between actions, current screen or all screens, emergency hold time... `←` / `→` to change.
- `s` saves and applies (the service restarts by itself). `q` quits.


## Default shortcuts

| Gesture | Action |
| --- | --- |
| double click R3 | next workspace (same screen) |
| double click L3 | previous workspace |
| Share (Xbox Series) | last workspace |
| hold View + Menu for 3 s | turn all shortcuts off / back on |

The game also receives every button press (the controller is only listened to, never intercepted). If the double click on R3 / L3 does something annoying in a game, hold View + Menu to turn shortcuts off, or pick other buttons (see Customising).

Supported controllers: anything the Linux kernel exposes as a gamepad. Tested: Xbox Series X|S (USB), Mamba with its 2.4 GHz dongle (Xbox 360 mode, no Share button).

## Everyday commands

```bash
journalctl --user -u cds-daemon -f      # live log: every recognised gesture and action
systemctl --user stop cds-daemon        # stop immediately
systemctl --user start cds-daemon       # start again
cds-daemon check                        # what is detected: Hyprland, controllers, shortcuts
```

## Customising by hand (optional)

Everything can be done in `cds`. If you prefer the file:

```bash
cds-daemon init-config                  # writes ~/.config/controller-desktop-switcher/config.toml
systemctl --user restart cds-daemon     # after editing
```

The file is commented. Gestures: `single_click`, `double_click`, `combo` (hold one button, press another). Actions: `next_workspace`, `previous_workspace`, `last_workspace`, `workspace` (with `number`). Button codes come from `cds-probe identify`. An invalid file is never applied: the service tells you which line is wrong.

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
