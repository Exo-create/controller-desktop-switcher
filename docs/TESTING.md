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
- [ ] 2.4 Apps tab (Discord open): `a` lists the open windows, Enter on Discord adds it; its details show "If closed: starts …"; `l` opens that command.
- [ ] 2.5 Apps tab: `Enter` on Discord, press a button, pick a gesture: the app shows its shortcut; Shortcuts lists "show Discord".
- [ ] 2.5b Shortcuts tab: `a`, press the D-pad (up, then try left): it is captured as "D-pad up (BTN_DPAD_UP)"; a double click D-pad up shortcut works. "Last buttons" shows D-pad presses.
- [ ] 2.6 Settings tab: `Enter` on the double-click delay, `←`/`→` change it, `Enter`; `q` asks only about the unsaved change: `s` save and quit, `q` quit without saving, `Esc` cancel.
- [ ] 2.7 `Esc` step by step: open `?` in Settings → `Esc` closes it; `Esc` asks "Close the cds window?" (still on Settings); `Esc` cancels; `Esc` then `q` quits. The bottom bar never shows "Esc back".
- [ ] 2.7d Give Discord three shortcuts on the same button (B, B double click, combo View + B). Its details show one **Shortcuts** section: `View + B` combo (hold View), `B ×2` double click, `B` single click, aligned. The Apps list shows "View + B   and 2 more". Dashboard and Shortcuts tab use the same notation.
- [ ] 2.7e Discord selected, `x`: a list of the three. `Enter` at once removes only the highlighted one. Again `x`, `Space` on two, `Enter`: both go. With one left, `x` asks yes / no. `x`, `a`, `Esc`: nothing removed.
- [ ] 2.7f Shortcuts tab: select `R3 ×2`: Conflicts none. Select `B`: the conflict names "B ×2 → show Discord", not a number.
- [ ] 2.7b With nothing unsaved, `q` quits at once from the Dashboard, from Settings, from the help, from a delete question and while choosing a button.
- [ ] 2.7c Bottom bar: the right part `Tab tabs ? help q quit` stays in the same place on every tab; in a question, `Tab` and `?` are dimmed; while typing a name, all three are dimmed. Make the terminal narrow (about 60 columns): no overlap, no line wrap, `Esc` and the global keys stay visible.
- [ ] 2.8 Quit dialog with the service running says it keeps running; after quitting, a shortcut still switches workspace. With the service stopped (`t`), the dialog warns.
- [ ] 2.9 Apps tab, `n` (rename): type a name containing `q`, then `Esc`: the field closes, cds stays open and the name is unchanged.
- [ ] 2.10 Settings: `Enter` on the double-click delay, `→` twice, `Esc`: the value is back to what it was.
- [ ] 2.11 Shortcuts: `a`, then press R3 (a workspace shortcut): no workspace switch, R3 is captured. `Esc`: shortcuts work again within 3 s. Same with the controller unplugged: the window says no controller is connected.
- [ ] 2.12 `Ctrl+C` while choosing a button or typing a name: cds quits at once (asks only about unsaved changes).
- [ ] 2.13 Two `cds` windows: change a setting and save in one; the other reloads within 2 s ("reloaded"). With an unsaved change in the second one, it warns instead.

## 2b. Language, colours, terminal, mouse

- [ ] L.1 System in French (`LANG=fr_CH.UTF-8 cds`, or French Windows display language): the window is in French (tabs, bottom bar, Settings, questions with `o  Oui`). `LANG=de_DE.UTF-8 cds`: English.
- [ ] L.2 Settings → Interface → Language → English, then Français: the window changes at once, and after `s` and reopening `cds`, the choice is kept. `cds status` and `cds --help` follow it.
- [ ] L.3 In French, the bottom bar of the Apps tab at 80 columns: no overlap, `…` when commands are hidden, `Échap` / `Entrée` key names.
- [ ] T.1 Light terminal theme (for example Omarchy light theme, or a light profile): Colors Auto shows "Auto (Light)"; selection and texts are readable. Dark theme: "Auto (Dark)".
- [ ] T.2 Terminal theme → On: colours follow your theme (titles in its blue); selected row is bold with the `▶` cursor. Off: the classic cds look (blue titles, discreet frames), as in 0.11. Colors → None: no colours, still usable.
- [ ] T.4 Settings: each setting shows its details in grey under the sentence, no key needed. `R` → `Enter` (Settings only): settings back to the defaults, apps and shortcuts unchanged; `R` → `a`: everything back to the defaults.
- [ ] T.3 Look → ASCII: only `+ - |` and letters, accents shown without accents. `LANG=C` in the Linux console (TTY): ASCII by itself.
- [ ] M.1 Mouse: click each tab; click a row in Shortcuts and Apps; double-click a row in Apps (adds a shortcut); click a choice in Settings; click `a add` in the bottom bar.
- [ ] M.2 Open a question (`d`): clicking next to it does nothing; clicking `No` closes it; `Esc cancel` in the bottom bar closes it.
- [ ] M.3 Wheel scrolls Settings and the shortcut list. Settings → Mouse → Off: text can be selected normally; On again: clicks work.
- [ ] M.4 Quit (`q`) after using the mouse: the shell prompt behaves normally (no stray characters when moving the mouse).
- [ ] M.5 Paste a command into Apps → `l` (Ctrl+Shift+V): pasted as one line, cursor movable with ←/→.

- [ ] N.1 Controller navigation Off (default): with `cds` in front, the D-pad and A do nothing in `cds`; shortcuts work as usual.
- [ ] N.2 Controller navigation → Its buttons: with `cds` in front, D-pad moves (holding it repeats), A confirms, B goes back, X changes the choice, Y opens help, LB / RB change tab. A D-pad shortcut does not fire (log: "this button is navigating cds"); a shortcut on another button (R3 twice) still works.
- [ ] N.3 → Everything: with `cds` in front, no shortcut fires (log: "paused by cds"). Hold the emergency combo: it still toggles shortcuts.
- [ ] N.4 Switch to another window (game, browser): the controller no longer moves `cds`, and within 3 s every shortcut works again. Back to `cds`: navigation resumes.
- [ ] N.5 With navigation on, add a shortcut (`a`): the pressed button is taken as the choice, not as navigation.
- [ ] N.6 The game still receives every press while `cds` is in front (passive reading, no grab).

## 3. Shortcuts (watch the dashboard log or `journalctl --user -u cds-daemon -f`)

Open two workspaces on the same screen, each with a window.

- [ ] 3.1 Double click R3 (Xbox): next workspace on the same screen. Log: `[OK] double click BTN_THUMBR ... workspace A → B`.
- [ ] 3.2 Double click L3: previous workspace.
- [ ] 3.3 Share (Xbox): back to the last workspace.
- [ ] 3.4 Same double clicks with the Mamba.
- [ ] 3.5 A single click on R3 changes nothing.
- [ ] 3.6 Hold View + Menu for 3 s: `[EMERGENCY] shortcuts OFF` and a notification "Controller shortcuts off"; a double click R3 then gives `[IGNORED]`. Hold again: back on, notification "Controller shortcuts on".
- [ ] 3.6a Settings → Emergency switch → Buttons → "Other buttons…" (keyboard ← / → or a click): a window asks for the first then the second button on the controller; the same button twice is refused; the list then shows the pair (e.g. "A + B"); holding it toggles the shortcuts.
- [ ] 3.6b Settings → Emergency switch: Buttons → L3 + R3, save: holding L3 + R3 now toggles, View + Menu no longer does. Notification → Off: no notification, the log still says it. Enabled → Off: no combo at all (`cds check` says "Emergency : off").
- [ ] 3.6c Add a shortcut with "open Controller Desktop Switcher". With cds open on another workspace: the shortcut brings its window to the front. Quit cds, use it again: a terminal opens with cds. Then "back to the game" returns to the window shown before.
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

## W. Windows

Install from your clone (INSTALL.md): `git clone …`, `cd controller-desktop-switcher`, `powershell -ExecutionPolicy Bypass -File .\install.ps1`. Then use a **new** terminal, where `cds` and `cds-probe` are on the PATH.

- [ ] W.0 `install.ps1` runs **without** an administrator prompt (Rust is installed if missing, see C.8), adds the Start menu entry, and `cds` opens at the end with `SERVICE ON`.

- [ ] W.1 `cds-probe list` shows your controller (`XInput #1 gamepad`). The Mamba in XInput mode should appear too.
- [ ] W.2 `cds-probe monitor`: pressing A, R3, View, Menu prints `BTN_SOUTH`, `BTN_THUMBR`, `BTN_SELECT`, `BTN_START`.
- [ ] W.3 **Most important:** `cds-probe background-check`, click another window, press buttons. Expected `PASSED`. Copy the full output if it says `FAILED` or `INCONCLUSIVE`.
- [ ] W.4 `cds-daemon stop`, then open `cds`: a notice says the service is not running; `t` → spinner, then `SERVICE ON`. `cds-daemon status` says `running` and `Starts with Windows: yes`.
- [ ] W.5 Apps tab: open Discord first, `a`, pick it; `Enter`, press R3 twice (double click) — the app gets its shortcut; `s`.
- [ ] W.6 With another window in front, double click R3: Discord comes to the front. Dashboard activity: `[OK] … → show Discord: … shown`. If it says `Windows refused to bring … to the front`, copy the line.
- [ ] W.6b Only if W.6 was refused: Settings → Windows → Focus assist → On, `s`, try again; note whether it now works.
- [ ] W.7 Same shortcut again: back to the window you were on.
- [ ] W.8 With a game (borderless windowed): the game keeps reacting to the controller normally; show Discord, then back to the game.
- [ ] W.9 Emergency combo: a Windows notification "Controller shortcuts off" appears (and "on" the second time). A shortcut "open Controller Desktop Switcher" brings the cds window to the front, or opens cds in a terminal when it is closed.
- [ ] W.9 With Steam running (Steam Input on), the same press does not fire twice (the log may show `same press already seen on another slot`).
- [ ] W.10 Sign out and back in: the service starts by itself (`cds` shows `SERVICE ON`). `t` stops it and it no longer starts with Windows.
- [ ] W.11 CPU: Task Manager shows `cds-daemon.exe` near 0 %.
- [ ] W.12 Optional, only for the installer used by people without git: the installer (CI artifact) runs without an administrator prompt; running it again keeps the settings; Settings → Apps → Uninstall stops the service and removes the `ControllerDesktopSwitcher` startup entry.

## K. Console

- [ ] K.1 `4`, `Tab` or the arrows reach the Console without focus: digits, `Tab`, `←`/`→` still change tab. `↑`/`↓` move the highlight bar in the list (visible without focus too), the wheel over the list as well; `Enter` (or a click on the command line) gives it the focus and keeps that command; `:` from any tab arrives with the focus. Group titles (bold, text colour, followed by a line) never have the commands' colour, with Terminal theme on or off. `Esc` empties the line, then gives the focus back.
- [ ] K.2 With nothing typed: every command, grouped, recent ones first, each with its form (`logs [-f] [-n N]`, `config ›`); the Details panel shows parameters, values, what it changes and an example.
- [ ] K.3 Type `lo`: the list narrows to `logs`, "gs" in grey; `Tab` gives `logs `, then its options are offered. `Enter` on `con` shows `config`'s subcommands; `↓` `Enter` on `show` runs it.
- [ ] K.3b Run `config show`: a bar appears on the right of the results; the wheel over them, or `PgUp`/`PgDn`, scrolls them; the wheel over the list moves in it; over Details, scrolls it.
- [ ] K.4 `status`, `check`, `config show` print the same lines as `cds status`, `cds check`, `cds config show` in a terminal.
- [ ] K.5 `logs -f`: new service lines appear while you use a shortcut; `Esc` stops it ("Stopped."), no `journalctl` process is left (`pgrep journalctl`).
- [ ] K.6 `config reset` asks first; `n` runs nothing. `update` with a new version: cds steps aside, the password is asked in the terminal, then the new cds opens.
- [ ] K.7 Quit and reopen cds: the last commands are at the top of the list (Recent).
- [ ] K.8 Settings → About: each tool key (`c u i d l v`) and a click on its line run the shown command in the Console. Shortcuts → `t` runs the selected shortcut's action. Dashboard `r`: the notice says "(Console: restart)".
- [ ] K.9 French: Console texts, groups, details and help are in French (clap's own words such as "Usage:" stay in English).

## C. Command line, completion, updates

Linux:

- [ ] C.1 `./install.sh` asks for the password **once**, even though the build takes several minutes.
- [ ] C.2 `cds help` and `cds help action` are readable, in colour; `cds stauts` suggests `status`.
- [ ] C.3 New terminal: `cds <Tab>` lists the commands; `cds action focus_app <Tab>` lists your apps (bash, zsh, fish).
- [ ] C.4 `cds status`, `cds logs -n 5`, `cds check`, `cds action back_to_game` work.
- [ ] C.5 `cds update --check` says "Up to date" right after `./install.sh`; after a new release (tag `vX.Y.Z`), it says "New version available" and `cds update` installs it (password once). A new commit on `main` alone changes nothing, unless `cds config channel dev`. No `gh` needed.
- [ ] C.5b Update to a release whose `install.sh` changed: the output shows "The installation script changed in this version: running the new one", then "Continuing with the installation script of this version"; the password is still asked once. (CI checks the handover on a throwaway repository: `packaging/test-install-handover.sh`.)
- [ ] C.6 `cds config updates ask`, then open `cds`: when a new release exists, it asks before installing; answering no opens `cds` normally. With `cds config updates auto`, it installs without the question (password once).
- [ ] C.6b Settings → Autosave → on: change the double-click delay with `+` several times; about 1 s after the last press, a single "Saved and applied" (one restart). `q` quits at once and saves first (no question). Autosave → off is saved too.
- [ ] C.7 Settings → `R` → `y`: everything is back to the defaults; `q` without saving keeps the old file.

Windows:

- [ ] C.8 On a machine without Rust: `powershell -ExecutionPolicy Bypass -File .\install.ps1` installs Rust with winget (no administrator prompt, no Visual Studio), builds, installs; a new terminal knows `cds`.
- [ ] C.9 `cds <Tab>` and `cds action focus_app <Tab>` complete in PowerShell 7 and in Windows PowerShell 5.1 (CI checks the completer itself; this checks your profiles).
- [ ] C.10 After a new release: `cds update` (from a terminal, while the service runs) rebuilds and installs; the service runs again afterwards; settings are kept.
- [ ] C.11 `cds config updates ask`, new release, open `cds`: it asks before installing. `cds config updates auto`, new release, sign out and in: the service starts right away, then the new version is installed without a window; `cds logs` shows `[updates] installing …`; a game started meanwhile does not stutter. (CI checks the mechanism with a simulated old version.)
- [ ] C.12 `.\install.ps1 -Uninstall` removes the programs, the Start menu entry, the PATH entry and the profile line; answering "y" also removes the settings.

## R. Raw Input (Windows)

- [ ] R.1 `cds-probe list` shows the controller under Raw Input (and under XInput for an Xbox controller).
- [ ] R.2 `cds-probe monitor --rawinput`: with a PlayStation controller, Cross prints `BTN_SOUTH`, Circle `BTN_EAST`, Options `BTN_START`, the D-pad `BTN_DPAD_*`.
- [ ] R.3 `cds-probe background-check --rawinput`: `PASSED`.
- [ ] R.4 Settings → Windows → Controller reading → Raw Input, `s`: the dashboard lists the controller; a shortcut shows Discord while a game is in front.
- [ ] R.5 The game still receives the controller normally while the service reads it with Raw Input.
- [ ] R.6 `cds-probe gestures` shows your shortcuts being recognised and says "not executed".
- [ ] R.7 `cds report -o report.txt` contains no user name, no window title and no launch command.

