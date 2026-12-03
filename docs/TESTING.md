# Manual test checklist

Tick a box only after running the test. An empty box means "not run", never "passed".

## 1. Install

```bash
git pull && ./install.sh
```

- [ ] 1.1 The script ends with "Done: the service is running" and prints the `cds-daemon check` report.
- [ ] 1.2 The report lists Hyprland, its version, your workspaces and both controllers as `[used]`.
- [ ] 1.3 If an old French configuration existed, the log says it was moved to `config.toml.old-french`.

## 2. Shortcuts (watch `journalctl --user -u cds-daemon -f` in a terminal)

Open two workspaces on the same screen, each with a window.

- [ ] 2.1 Double click R3 (Xbox): next workspace on the same screen. Log: `[OK] double click BTN_THUMBR ... workspace A → B`.
- [ ] 2.2 Double click L3: previous workspace.
- [ ] 2.3 Share (Xbox): back to the last workspace.
- [ ] 2.4 Same double clicks with the Mamba.
- [ ] 2.5 A single click on R3 changes nothing.
- [ ] 2.6 Hold View + Menu for 3 s: `[EMERGENCY] shortcuts OFF`; a double click R3 then gives `[IGNORED]`. Hold again: back on.
- [ ] 2.7 Unplug the Xbox: `[-] controller lost`. Plug it back: `[+] controller connected`, shortcuts work again.

## 3. With a game (most important)

Game full screen on one workspace, Discord or a browser on another, same screen.

- [ ] 3.1 The game responds normally to the controller for at least 10 minutes.
- [ ] 3.2 Double click R3 in game: you reach Discord. Note what the two R3 clicks did inside the game.
- [ ] 3.3 Double click L3 (or Share): back to the game, which still works.
- [ ] 3.4 No visible stutter when switching or while playing.
- [ ] 3.5 `pkill -9 cds-daemon` during play: the game keeps running (systemd restarts the service after 2 s).

## 4. Session

- [ ] 4.1 After a reboot and login, `systemctl --user status cds-daemon` shows `active (running)`.
- [ ] 4.2 `./uninstall.sh` stops and removes everything except the configuration.
