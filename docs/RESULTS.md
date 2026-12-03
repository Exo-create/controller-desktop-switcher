# Results on real hardware

Only tests actually run on the real machine are listed. "Not run" does not mean "passed".

Machine: Omarchy, Hyprland v0.56.2 (Lua `dispatch` syntax), Rust 1.95. Date: 3 December 2026.

## Controllers

| | Xbox Series X (wired) | Mamba (2.4 GHz dongle) |
| --- | --- | --- |
| VID:PID | 045e:0b12 | 045e:028e (Xbox 360 id, XInput mode) |
| Name reported | Microsoft Xbox Series S\|X Controller | Microsoft X-Box 360 pad |
| USB maker / product | not recorded | ZhiXu / Controller |
| Driver | xpad | xpad |
| Access without sudo | not recorded | yes (uaccess) |

Mamba buttons actually exposed: A, B, X, Y, LB, RB, LT (ABS_Z), RT (ABS_RZ), View, Menu, Home (BTN_MODE), L3, R3, d-pad (hat). **No Share button** in this mode; **back paddles and an extra center button send no distinct event.**

## Tests

| Test | Result |
| --- | --- |
| Automatic tests (`cargo test --workspace`) | passed (version 0.2.0: 87 tests) |
| Both controllers detected and told apart | passed |
| Mamba button identification | passed |
| Double click R3 recognised (Xbox, Mamba) | passed |
| Passive reading check (Xbox): two readers, identical events | passed: 1196 events, 38 presses |
| Hyprland found, version and workspaces read | passed |
| `action next_workspace` on the real Hyprland (Lua syntax) | passed |
| Service (dry run): double click R3 / L3 on both controllers | passed |
| Controller switched on while the service runs | passed: picked up automatically |
| Cooldown between actions | passed |
| Next workspace limited to the current screen (`m+1`) | not run |
| One-command install, service at login | not run |
| Shortcuts in active mode with the controller | not run |
| Share (Xbox), emergency combo, unplug during service | not run |
| With a game running | not run |
