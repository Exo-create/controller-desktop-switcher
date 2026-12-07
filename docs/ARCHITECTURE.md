# Architecture

A Rust workspace of eight crates. The pure logic (gestures, configuration, focus decisions) has no system dependency and is unit-tested on every platform. The platform code is thin and isolated behind `cfg(unix)` / `cfg(windows)`.

```text
controller ──read-only──▶ input ──events──▶ gestures ──actions──▶ daemon queue ──▶ wm ──▶ Hyprland IPC / Win32
                          (evdev, XInput)   (pure engine)          (worker thread)        (Desktop trait)
                                                   ▲
                                        config (validated TOML) ◀── cds (TUI) writes it, restarts the service
```

## Crates

| Crate | Role | Platform code |
| --- | --- | --- |
| `gestures` | Gesture engine: single click, double click, combo, trigger thresholds, debounce, cooldown, emergency toggle, actions-per-minute limit. Also the evdev-code adapter. | none |
| `input` | Passive controller reading. Linux: evdev opened read-only, `inotify` hot-plug watching. Windows: a `PadSource` is either XInput (polled) or Raw Input (HID reports received by a hidden window, converted to the same XInput-style state by a pure, tested mapping per vendor). Button bits are translated to the same evdev codes, so one configuration works on both systems. Contains the `no_grab` test that bans intrusive APIs. | evdev / XInput / Raw Input |
| `config` | TOML loading and validation (sizes, lengths, control characters, conflicts, per-platform availability), defaults, `to_toml` writer used by the TUI, and `engine_for`, which builds a controller's gesture engine (shared by the service and `cds-probe`). | config path only |
| `wm` | Window and workspace control. The `Desktop` trait (`clients`, `active_window`, `focus`, `launch`, `workspace`, `no_game_known`) has two implementations: `HyprlandClient` (Unix socket, two command syntaxes) and `WinDesktop` (EnumWindows, SetForegroundWindow). `Focuser<D>` holds the platform-independent "show app / back to the game / open cds" logic; `cds_window` finds the cds window by its title or builds the command that opens a terminal running `cds`. | Hyprland / Win32 |
| `daemon` | `cds-daemon` (service and low-level CLI: `check`, `action`, `init-config`; on Windows also `start`, `stop`, `status`) and `cds-service` (windowless Windows launcher, which also starts the `auto` update check). | systemd / Windows |
| `platform` | Windows service control: single-instance mutex, stop event, background spawn, HKCU Run autostart. Portable rotating log file. `locale`: system language (gettext rules on Linux, preferred UI languages on Windows), shared by `cds` and the service. `notify`: desktop notification without waiting (`notify-send`; on Windows a `NotifyIcon` balloon through Windows PowerShell), texts passed as separate arguments or environment variables, never through a shell. `update`: version checks with `git ls-remote` in the user's clone and installs with that clone's script (`install.sh` / `install.ps1`), with pure, tested parsing. | Win32 |
| `probe` | `cds-probe` diagnostics, gesture test mode and report; never executes an action. | evdev / XInput / Raw Input |
| `tui` | `cds`: without a command, the settings interface (ratatui + crossterm); with a command, the CLI (`cli.rs`, clap). `complete.rs` answers `cds __complete` for the bash, zsh, fish and PowerShell scripts by walking the same clap definitions, plus dynamic values (actions of this system, app names from the configuration). `system.rs` / `system_win.rs` expose the same `PlatformService` API (start, stop, state, journal, open windows, controllers). | per OS module |

## Runtime flow

**Linux.** `cds-daemon` runs as a systemd user unit. A single thread waits on all controllers and on an `inotify` hot-plug watcher with `poll`: it sleeps until an event arrives or a gesture deadline expires (no busy loop). Each controller feeds its own gesture engine. Recognised actions go to a bounded queue (16 entries). One worker thread executes them against Hyprland, so a slow Hyprland command never delays reading. If Hyprland restarts, the IPC client re-detects the socket after an error. An `flock` on a private runtime folder enforces a single instance.

**Windows.** `cds-service.exe` (no console window) starts `cds-daemon.exe run --background` at normal priority; in update mode `auto`, it then checks git and may start `install.ps1 -Update` in the background at the lowest priority. The daemon holds the `Local\cds-daemon-instance` mutex. It reads the slots of its `PadSource` every 8 ms (XInput has no events; Raw Input reports are stored by their own thread), reading empty slots only once per second. Each slot has its own gesture engine. A short cross-slot dedup window (150 ms) prevents double actions when the same pad appears twice. Actions go to the same queue design with a `WinExecutor`. `cds-daemon.exe stop` signals the `Local\cds-daemon-stop` event.

**Configuration changes.** `cds` writes `config.toml` and restarts the service. It reports "applied" only after it has seen the service running for 1.5 s. Every 2 s, `cds` also checks the file's modification time: a change made elsewhere is reloaded, or announced if this window has unsaved changes.

**Choosing a button.** While the "press a button" step is open, `cds` refreshes a small `capture` file (see `platform::capture`); the service skips recognised gestures while it is fresh (under 3 s), so choosing R3 does not also switch workspace. `cds` reads the button itself, passively, like the service.

**Controller navigation.** With Settings → Controller navigation on and the `cds` window in front (terminal focus events, plus a once-a-second check of the active window's title), `App::on_pad` maps D-pad / A / B / X / Y / LB / RB to keys (`app::nav_of`), with repeat for a held D-pad (`App::nav_tick`). The same `capture` file then says what the service must skip: `buttons <codes>` (only those buttons, "Its buttons") or `all` ("Everything"); choosing a button always writes `all`. The emergency switch is never skipped. No grab, no key injection: the terminal only receives what `cds` draws.

## Interface (`cds`)

- **One command system.** The clap tree in `cli.rs` (`cli::command()`, translated) is the only definition of the commands: the command line, the help, shell completion (`complete.rs`) and the Console all read it. `commands.rs` is the only executor: `commands::run(&Cmd, &Ctx, &mut dyn Out)`; it writes tagged lines (`output.rs`: plain, ok, warn, bad, dim, heading, command) and never prints or asks. `commands::class` says what each command is (read, config, act, destructive, terminal-only) and therefore whether it is confirmed, where it can run and whether it can be stopped. `cli.rs` keeps only what belongs to a terminal: questions, the update install, reopening cds. Child programs (`cds-daemon`, `cds-probe`, `journalctl`) stream their output through `Out` and are killed when the console asks to stop.
- `console.rs`: the Console tab's logic, with no drawing: tokenizer (quotes, Windows paths), parsing with the clap tree, help from clap, suggestions from `complete::candidates`, history (state folder, 200 lines), and jobs: each command runs on its own thread with a channel `Out`, so the window never blocks. TUI tool buttons (About, `t` in Shortcuts) type their command line into the console and submit it: the same path as typing it.
- `app.rs`: state and every interaction. Keys and mouse clicks go through the same actions (`on_key`, `on_click` → `tracked`); no page handles input on its own.
- `ui.rs`: pages and windows, assembled from `widgets.rs` (frames, lists with the `▶` cursor, checkboxes, dialog buttons, text input, labels, hints, status dots, shortcut rows, the two-part bottom bar). Pages never pick a colour or a symbol.
- Tests of the three largest files sit next to them, in `app/tests.rs`, `ui/tests.rs` (plus `ui/preview.rs`, screen previews run on demand) and `console/tests.rs`; each starts with `#![cfg(test)]`, which the no-grab test treats as test code.
- `theme.rs`: semantic styles, in the classic cds look (blue titles and focused frame, discreet frames, `▶` cursor). Plain text keeps the terminal colour; accents come from a fixed palette in a dark and a light variant (the terminal is asked for its background with `terminal-colorsaurus`, `COLORFGBG` as fallback), a 256-colour fallback, the terminal's 16 colours (Settings → Terminal theme, or automatically when the terminal has only 16), or none (`NO_COLOR`). Glyphs are Unicode or ASCII; in ASCII mode a final pass maps any remaining box character, symbol or accented letter to ASCII. Recomputed every frame from the settings.
- Mouse: while drawing, clickable elements register their area (`widgets::hit`); an open window blocks clicks elsewhere except the bottom bar. The main loop maps a click to `App::on_click`, wheel to ↑/↓, two clicks within 400 ms to a double click. Mouse capture follows the Mouse setting; terminal modes are restored on exit and on panic.
- `i18n.rs`: Fluent catalogues, language detection and the `t!` macro (see [LOCALIZATION.md](LOCALIZATION.md)).

## Design decisions

- **Passive input only.** Nothing intercepts input: no exclusive grab, no hook, no virtual device. The game gets every press. The trade-off: users must pick gestures their game does not use, and an emergency combo turns everything off.
- **Same evdev codes on Windows.** Configuration and the TUI stay identical across systems; only the set of available buttons differs, and `config` checks it (`unavailable_on`, `emergency_available`).
- **No virtual desktops on Windows.** Windows offers no public, stable API to switch them. The undocumented COM interfaces change between Windows builds.
- **Respect the Windows foreground lock** by default; an opt-in, documented workaround (`AttachThreadInput`). See [SECURITY.md](../SECURITY.md).
- **Updates with git only.** The program is built from the user's clone on both systems, like the Arch package always was: no CI, release or hosting service is involved, so moving the repository (GitHub → GitLab) changes nothing. Windows builds use Rust's GNU toolchain, which needs neither Visual Studio nor administrator rights. The user chooses the update mode: `off`, `ask` (when `cds` opens) or `auto` (Windows: silent at sign-in, after the service has started, built at the lowest priority so that it gives way to a game; Linux: without the question, but `pacman` still needs the password).
- **Own completion protocol.** clap's dynamic completion is still unstable, so `cds __complete --current=<word> -- <words>` walks the clap command tree itself. The `--current=` form keeps an empty word visible to Windows PowerShell 5.1, which drops empty arguments.
- **Two Hyprland syntaxes.** Hyprland 0.55+ with a Lua config changes `dispatch`. The client detects which one is in use and supports both.

## Tests

- Unit tests in every crate (gesture timing, configuration validation, focus planning with a fake `Desktop`, IPC against a local fake socket, TUI rendering on a test backend, XInput diffing).
- `crates/input/tests/no_grab.rs` scans all production sources for banned calls.
- CI runs the suite on Linux **and** Windows. Hardware behaviour (real controllers, a real Hyprland, real games) is covered by the manual checklist in [TESTING.md](TESTING.md). Results are in [RESULTS.md](RESULTS.md).
