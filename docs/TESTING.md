# Manual test checklist

Tick a box only after running the test. An empty box means "not run", never "passed".

## 1. Install

```bash
./install.sh
```

- [ ] 1.1 `./install.sh` builds, runs the tests, installs the package, starts the service and opens `cds`.
- [ ] 1.2 `cds-daemon check` lists Hyprland, its version, your workspaces and both controllers as `[used]`.
- [ ] 1.3 After logging out and back in, `systemctl --user status cds-daemon` shows `active (running)` without starting it by hand.
- [ ] 1.4 `sudo pacman -R controller-desktop-switcher` removes everything; `pacman -Qs controller-desktop` finds nothing.

## 2. Interface

```bash
cds
```

- [ ] 2.0 Colours are readable with your theme: no near-black text; the top bar shows `SERVICE ON` and `SAVED`.
- [ ] 2.1 The dashboard shows the service `running`, Hyprland, your shortcuts, both controllers and the activity log.
- [ ] 2.2 Pressing a controller button shows it in "Last buttons".
- [ ] 2.3 Shortcuts tab: `a`, press a button, choose a gesture and an action: the shortcut appears, the top bar shows `UNSAVED CHANGES`. `s`: a spinner "Restarting the service…", then "✓ Saved and applied" about 2 s later; the message fades after 4 s.
- [ ] 2.3b `systemctl --user stop cds-daemon`, then `s` in cds: no "applied", a warning says the service is stopped.
- [ ] 2.3c `←` / `→` move between all four tabs, including out of Settings. `?` shows the help of the current tab.
- [ ] 2.4 Apps tab (Discord open): `a` lists the open windows, Enter on Discord adds it with a launch command; `l` shows that command.
- [ ] 2.5 Apps tab: `Enter` on Discord, press a button, pick a gesture: the app shows its shortcut; Shortcuts lists "show Discord".
- [ ] 2.6 Settings tab: `Enter` on the double-click delay, `←`/`→` change it, `Enter`; `q` asks "save and quit / quit / stay".

## 3. Shortcuts (watch the dashboard log or `journalctl --user -u cds-daemon -f`)

Open two workspaces on the same screen, each with a window.

- [ ] 3.1 Double click R3 (Xbox): next workspace on the same screen. Log: `[OK] double click BTN_THUMBR ... workspace A → B`.
- [ ] 3.2 Double click L3: previous workspace.
- [ ] 3.3 Share (Xbox): back to the last workspace.
- [ ] 3.4 Same double clicks with the Mamba.
- [ ] 3.5 A single click on R3 changes nothing.
- [ ] 3.6 Hold View + Menu for 3 s: `[EMERGENCY] shortcuts OFF`; a double click R3 then gives `[IGNORED]`. Hold again: back on.
- [ ] 3.7 Unplug the Xbox: `[-] controller lost`. Plug it back: `[+] controller connected`, shortcuts work again.

## 3b. Apps (no game needed)

Discord on workspace 2, a terminal on workspace 1 (focused). Add Discord in the Apps tab and a shortcut "show Discord", save.

- [ ] 3b.1 `cds-daemon check` lists `Discord (class "discord"): 1 window open`.
- [ ] 3b.2 The shortcut: Discord comes to the front on workspace 2. Log: `[OK] ... → show Discord: discord "..." shown`.
- [ ] 3b.3 Same shortcut again: back to the terminal (`Discord already shown, back to ...`).
- [ ] 3b.4 Close Discord, press the shortcut: Discord starts (`was not open: started ...`).
- [ ] 3b.5 Move Discord to a special workspace (scratchpad), press the shortcut: it appears.
- [ ] 3b.6 `cds-daemon action focus_app Discord` and `cds-daemon action back_to_game` do the same from the terminal.

## 4. With a game (most important)

Game full screen on one workspace, Discord or a browser on another, same screen.

- [ ] 4.1 The game responds normally to the controller for at least 10 minutes.
- [ ] 4.2 Double click R3 in game: you reach Discord. Note what the two R3 clicks did inside the game.
- [ ] 4.3 Double click L3 (or Share): back to the game, which still works.
- [ ] 4.4 No visible stutter when switching or while playing.
- [ ] 4.5 "show Discord" in game, then the same shortcut again: back to the game, the controller still drives the game.
- [ ] 4.6 `pkill -9 cds-daemon` during play: the game keeps running (systemd restarts the service after 2 s).

