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
| `input` | Passive controller reading. Linux: evdev opened read-only, `inotify` hot-plug watching. Windows: XInput polling, with button bits translated to the same evdev codes so one configuration works on both systems. Contains the `no_grab` test that bans intrusive APIs. | evdev / XInput |
| `config` | TOML loading and validation (sizes, lengths, control characters, conflicts, per-platform availability), defaults, `to_toml` writer used by the TUI. | config path only |
| `wm` | Window and workspace control. The `Desktop` trait (`clients`, `active_window`, `focus`, `launch`, `workspace`, `no_game_known`) has two implementations: `HyprlandClient` (Unix socket, two command syntaxes) and `WinDesktop` (EnumWindows, SetForegroundWindow). `Focuser<D>` holds the platform-independent "show app / back to the game" logic. | Hyprland / Win32 |
| `daemon` | `cds-daemon` (service and CLI: `check`, `action`, `init-config`; on Windows also `start`, `stop`, `status`) and `cds-service` (windowless Windows launcher). | systemd / Windows |
| `platform` | Windows service control: single-instance mutex, stop event, background spawn, HKCU Run autostart. Portable rotating log file. | Win32 |
| `probe` | `cds-probe` diagnostics; never executes an action. | evdev / XInput |
| `tui` | `cds` settings interface (ratatui + crossterm). `system.rs` / `system_win.rs` expose the same `PlatformService` API (start, stop, state, journal, open windows, controllers). | per OS module |

## Runtime flow

**Linux.** `cds-daemon` runs as a systemd user unit. A single thread waits on all controllers and on an `inotify` hot-plug watcher with `poll`: it sleeps until an event arrives or a gesture deadline expires (no busy loop). Each controller feeds its own gesture engine. Recognised actions go to a bounded queue (16 entries). One worker thread executes them against Hyprland, so a slow Hyprland command never delays reading. If Hyprland restarts, the IPC client re-detects the socket after an error. An `flock` on a private runtime folder enforces a single instance.

**Windows.** `cds-service.exe` (no console window) starts `cds-daemon.exe run --background`. The daemon holds the `Local\cds-daemon-instance` mutex. It polls the four XInput slots every 8 ms (XInput has no events), polling empty slots only once per second. Each slot has its own gesture engine. A short cross-slot dedup window (150 ms) prevents double actions when the same pad appears twice. Actions go to the same queue design with a `WinExecutor`. `cds-daemon.exe stop` signals the `Local\cds-daemon-stop` event.

**Configuration changes.** `cds` writes `config.toml` and restarts the service. It reports "applied" only after it has seen the service running for 1.5 s.

## Design decisions

- **Passive input only.** Nothing intercepts input: no exclusive grab, no hook, no virtual device. The game gets every press. The trade-off: users must pick gestures their game does not use, and an emergency combo turns everything off.
- **Same evdev codes on Windows.** Configuration and the TUI stay identical across systems; only the set of available buttons differs, and `config` checks it (`unavailable_on`, `emergency_available`).
- **No virtual desktops on Windows.** Windows offers no public, stable API to switch them. The undocumented COM interfaces change between Windows builds.
- **Respect the Windows foreground lock** by default; an opt-in, documented workaround (`AttachThreadInput`). See [SECURITY.md](../SECURITY.md).
- **Two Hyprland syntaxes.** Hyprland 0.55+ with a Lua config changes `dispatch`. The client detects which one is in use and supports both.

## Tests

- Unit tests in every crate (gesture timing, configuration validation, focus planning with a fake `Desktop`, IPC against a local fake socket, TUI rendering on a test backend, XInput diffing).
- `crates/input/tests/no_grab.rs` scans all production sources for banned calls.
- CI runs the suite on Linux **and** Windows. Hardware behaviour (real controllers, a real Hyprland, real games) is covered by the manual checklist in [TESTING.md](TESTING.md). Results are in [RESULTS.md](RESULTS.md).
