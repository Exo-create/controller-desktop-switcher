# User guide

Controller Desktop Switcher turns controller gestures (a double click on R3, a combo such as View + R3…) into desktop actions: bring an app to the front, go back to the game, and on Hyprland switch workspaces. Two programs are involved:

- **the service** (`cds-daemon`), which listens to your controllers in the background and does the actions;
- **`cds`**: without a command it opens the settings window (in a terminal); with a command (`cds status`, `cds update`…) it is the command line. `cds help` lists everything.

Installation: see [INSTALL.md](../INSTALL.md).

## First launch

Open `cds` (Start menu on Windows; type `cds` in a terminal on Omarchy).

`cds` speaks **English or French**: by default it follows your system language (English when it is not French). Settings → Interface → Language changes it at once. It adapts to your terminal: light or dark background, number of colours, and ASCII-only drawing when the terminal cannot show box characters. It uses its own classic colours, or those of your terminal theme if you prefer (Settings → Interface → Terminal theme). The mouse works too (see [Mouse](#mouse)).

- The **top bar** shows the version, the service state (`SERVICE ON` / `OFF`) and `UNSAVED CHANGES` when you have changes that are not saved.
- The **bottom bar** has two parts. On the left, the keys of the current screen (most important first; in a narrow window, descriptions get shorter and the least important keys are hidden behind `…`, but `?` still lists them all). On the right, always in the same place: `Tab tabs   ? help   q quit`. A global key that does nothing right now is dimmed (for example `Tab` while a question is open, or every key while you type a name).
- `←` / `→` (or `Tab`, `1`–`5`) switch tabs: Dashboard, Shortcuts, Apps, Console, Settings. `↑` / `↓` move in a list, `Home` / `End` jump to its first / last line. `s` saves and applies.
- `Esc` closes what is open (help, a question, a list, a field, a value being changed — the change is cancelled). With nothing open, on any tab, it asks to quit.
- `q` quits **at once**, from any screen (whatever was open is cancelled). `Ctrl+C` does the same. The only question it asks is about unsaved changes when autosave is off: `s` save and quit, `q` quit without saving, `Esc` stay. While you type a name or a command, `q` is typed into the field.
- `Esc` never quits by itself: with nothing open it asks **Close the cds window?** — `q` quits, `Esc` goes back to the application.
- Quitting `cds` only closes this window: the **background service keeps running** and your shortcuts keep working. The quit question (from `Esc`) says so, or warns you if the service is stopped. To stop the service, use `t` on the Dashboard.
- Closing the terminal window itself cannot be intercepted: unsaved changes are then lost. Autosave (Settings) avoids that.
- If the settings file changes elsewhere (another `cds` window, `cds config …`), `cds` reloads it, or warns you if you have unsaved changes here (saving would replace those other changes).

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

- `a` adds a shortcut. Press the button on your controller, then choose the gesture (single click, double click, combo), then the action. While `cds` waits for that button, your existing shortcuts are paused, so pressing a button to choose it does not switch workspace. If no controller is connected (or it is unplugged meanwhile), the window says so; plug one in or press `Esc`.
- `e` (or space) disables or enables a shortcut without deleting it. Re-enabling one is refused if another active shortcut already uses the same gesture.
- `d` deletes it; you are asked to confirm.
- `t` tests it now: its action runs as if you had used the controller (the result shows as a notification; the command used, such as `action next_workspace`, is in the Console).

Actions available: next / previous / last / numbered workspace (Hyprland only), **show an app**, **back to the game**, **open Controller Desktop Switcher**. On Windows only the last three are offered.

**Open Controller Desktop Switcher** (no shortcut does it by default): if `cds` is already open, its window comes to the front; otherwise a terminal opens and starts `cds` (Linux: your default terminal through `xdg-terminal-exec`, which Omarchy has, else `$TERMINAL`, else the first known terminal found; Windows: `cds.exe` in the terminal Windows uses for console programs). The window shown before is remembered, so **back to the game** returns to it. `cds` is recognised by its window title, "Controller Desktop Switcher", which it sets while it runs.

### Console

The fourth tab (Console) runs **cds commands**, the same ones as the command line, typed without `cds`. It is not a system shell: nothing else can run from it. You do not need to know any command:

- **The list shows every command**, grouped (Service, Diagnostics, Configuration, Updates, Actions), with the ones you used recently at the top. Each line shows the command's form: `logs [-f] [-n N]` (optional parameters in brackets), `action <action> [app|number]` (`<…>` is required), `config ›` (it has subcommands). Colours tell them apart: the command in blue, `<required>` in amber, `[optional]` and options in green (with Terminal theme on, your theme's blue, yellow and green); the legend is at the bottom of the list. Group titles are in bold text colour followed by a line, with an empty line before each group, so they never look like commands. The highlighted command is shown as a bar across the list, with or without the focus.
- **The Details panel** explains the highlighted command: what it does, its parameters (required or optional) and the values they accept, its options with their defaults, whether it only reads, changes a setting, acts on the service or desktop, or is hard to undo, and an example.
- **Focus.** Arriving with `4`, `Tab` or the arrows, the tab behaves like the others (digits, `Tab`, `←`/`→` change tab; `↑`/`↓` choose a command in the list; `PgUp`/`PgDn` scroll the results). `Enter` (or `i`, or a click on the command line) gives the command line the focus, keeping the command you chose; `:` from any tab opens the Console ready to type. `Esc` empties the line, then gives the focus back.
- **While typing**, the list narrows: names starting with what you typed first, then names containing it, then commands whose explanation contains a word starting with it (`gestures` finds `logs`). The grey text after the cursor is exactly what `Tab` (or `→` at the end of the line) will add. `↑`/`↓` choose in the list; a click takes a suggestion, a double click runs it.
- **Enter** runs a complete command. On an unfinished one it takes the highlighted suggestion and runs it if that completes the command; otherwise it shows what comes next (`config` → its subcommands, `action focus_app` → your apps). So arrows and `Enter` are enough.
- **Scrolling.** The mouse wheel scrolls what is under the pointer: the results, the list of commands, or the Details panel. `PgUp` / `PgDn` scroll the results from the keyboard. A bar on the right of a frame shows when there is more than fits.
- Results appear above, coloured like in the terminal; the window keeps working meanwhile. A command that only reads (`logs -f`, `check`, `report`…) stops with `Esc` or `Ctrl+C`; a command that changes something is never stopped half-way.
- `help`, `help <command>` and `?` (help for what you are typing) also work. `config reset` asks before running. Installing an update (`update`) needs your password: cds steps aside, the update runs in the terminal, then the new cds opens. `ui` and `completions` only make sense in a terminal and are not offered.

Menus and console teach each other: the tools in Settings → About run their command in the Console, and actions done in a menu say which command does the same (for example "Service restarted. (Console: restart)").

Every feature of the command line is also reachable without typing: Dashboard (service), Settings (everything in the configuration, and in **About** the tools below), Shortcuts (`t` tests a shortcut).

| Command line | Console | Menus |
| --- | --- | --- |
| `cds status` | `status` | Dashboard |
| `cds start` · `stop` · `restart` | `start` · `stop` · `restart` | Dashboard `t` · `r` |
| `cds check` | `check` | Settings → About → `c` |
| `cds action …` | `action …` | Shortcuts → `t` (the selected shortcut) |
| `cds logs [-f]` | `logs [-f]` | Dashboard (recent activity); Settings → About → `l` |
| `cds update --check` | `update --check` | Settings → About → `u` |
| `cds update` | `update` (in the terminal) | Settings → About → `i`; offered when cds opens |
| `cds config path` · `show` | `config path` · `show` | Settings → About (path); About → `v` |
| `cds config reset` | `config reset` (asks first) | Settings → `R` |
| `cds config updates` · `channel` | the same | Settings → General |
| `cds report [-o FILE]` | `report [-o FILE]` | Settings → About → `d` (written to `cds-report.txt` in your home folder) |
| `cds completions …` | not offered (terminal only) | not needed |

The tools in About run their command in the Console, so you see the result and learn the command at the same time.

### Apps

Apps are windows you want to call with the controller: Discord, a browser, Spotify…

1. Open the app, then in `cds` → **Apps** press `a` and pick its window.
2. Press `Enter` on the app, press the controller button you want, and choose the gesture. That is its shortcut.
3. `s` to save.

Other keys: `x` removes shortcuts of the app: with one shortcut it asks yes / no; with several, a list opens where `Space` selects, `a` selects all (or none) and `Enter` removes the selected ones, or the highlighted one if none is selected (the app stays). `n` renames. `f` **changes what pressing the shortcut again does** while the app is in front (go back to the game, or stay on the app). `l` **changes what happens if the app is closed**: the command that starts it (filled in for you when possible; empty means nothing happens). `e` disables or enables the app (its shortcuts do nothing while it is off), `d` deletes the app and its shortcuts.

The app's details group its information, its **Shortcuts** and its **Behavior** (Shortcut, Pressed again, If closed).

### How shortcuts are written

Everywhere in `cds` (Dashboard, Shortcuts, Apps, questions), a shortcut is written the same way, with the buttons first and the gesture next to it:

| Written | Gesture |
|---|---|
| `B` | single click |
| `B ×2` | double click |
| `View + B` | combo: hold View, then press B |

So the same button with different gestures never looks alike. A grey button means the shortcut does nothing right now (disabled, its app disabled, or Linux only). In a shortcut's details, **Conflicts** lists only the problems of that shortcut (for example `B` waits for the double-click delay because `B ×2` also exists).

Every confirmation is a yes / no question: `y` yes, `n` no (`Enter` and `Esc` work too). When quitting with unsaved changes, `s` saves and quits, `q` quits without saving, `Esc` stays in `cds` (`Enter` saves and quits: nothing is lost). With autosave on, the top bar shows `EDITING` while you are still changing something, then `SAVING…`.

### Settings

Settings are grouped in sections. Only the settings that work on your system are shown: Linux shows a **Linux (Hyprland)** section, Windows a **Windows** section. A configuration file copied from the other system keeps its values; they are simply not shown and not used.

`↑` / `↓` choose a setting (or click it; the wheel over the list moves between settings). The panel on the right explains it in one sentence, with more details in grey just below, and lists each possible choice on its own line; `●` marks the current one. `Enter` then `←` / `→` changes it (`+` / `-` also work directly), `Enter` when done. With the mouse: click a choice, click `◀` / `▶` next to a value, or use the wheel over the right-hand panel. `R` resets after asking: **Settings only** (the first button, `Enter`; your apps and shortcuts stay) or **Everything** (settings, apps and shortcuts).

| Section | Setting | Choices |
| --- | --- | --- |
| Interface | Language | Auto (system language, English if it is not available) · English · Français |
| | Colors | Auto (follows a light or dark terminal background) · Dark · Light · None |
| | Terminal theme | Off (the classic cds colours, readable with any theme) · On (the 16 colours of your terminal theme, so cds matches it) |
| | Look | Auto (rounded if your font allows it, ASCII if the terminal is not UTF-8) · Rounded · Square · ASCII |
| | Mouse | On (click and scroll) · Off (keyboard only; the terminal keeps its own text selection) |
| | Controller navigation | Off (the controller only does your shortcuts) · Its buttons · Everything, see [Controller navigation](#controller-navigation) |
| General | Autosave | Off (press `s` to save) · On (saved and applied 1 s after your last change; quitting saves first) |
| | Automatic updates | Off · Ask · Auto, see [Updates](#updates) |
| Controller | Double-click speed | 150 to 600 ms |
| Emergency switch | Enabled | On (hold the combo to turn every shortcut off, then back on) · Off |
| | Buttons | View + Menu · L3 + R3 · LB + RB · Other buttons… (press any two buttons on your controller) |
| | Hold time | 1 to 10 s |
| | Notification | On (a desktop notification confirms each change) · Off. Linux: shown by your notification daemon through `notify-send` (Omarchy has it); Windows: a notification from the taskbar |
| Behavior | Pause between actions | 0 to 3000 ms, so one burst of presses acts only once |
| | Safety limit | 5 to 60 actions per minute; beyond, shortcuts pause |
| Linux (Hyprland) | Workspace switching | Current screen · All screens |
| | Steam virtual controllers | Ignore (recommended) · Use |
| Windows | Controller reading | XInput (Xbox and compatible, recommended) · Raw Input (PlayStation and other controllers, or if XInput fails in the background) |
| | Focus assist | Off (recommended) · On (when the app's taskbar button only blinks) |
| About | Version and help | version, system, installed build, update mode, settings file, user guide, diagnostics |

### Mouse

Where the terminal reports the mouse, you can:

- click a **tab** to open it, and a **row** to select it; a **double click** does what `Enter` does on that row;
- click a **choice** in the Settings panel to take it, a **checkbox** to tick it, a **button** of a question (`Yes`, `No`, `Quit`…) to press it;
- click a **command** of the bottom bar (`a add`, `Esc cancel`, `? help`…) instead of pressing its key;
- scroll lists with the **wheel**.

A click next to an open window does nothing (it never confirms or cancels by surprise); the bottom bar stays clickable. While the mouse is on, most terminals still let you select text with **Shift** held down; Settings → Mouse → Off gives the terminal its own selection back. Hover effects are not used: terminals do not report them reliably. Terminals without mouse reporting (the Linux console, some multiplexers without `set -g mouse on`) simply ignore clicks; the keyboard does everything.

### Controller navigation

Settings → Interface → Controller navigation lets you use `cds` with the controller **while its window is in front**. It is off by default.

| Button | In `cds` |
| --- | --- |
| D-pad | `↑` `↓` `←` `→` (hold to repeat) |
| A | `Enter` |
| B | `Esc` |
| X | `Space` (in Settings: next choice); in the console, take the suggestion (`Tab`) |
| Y | help (`?`) |
| LB / RB | previous / next tab (also leaves the console's command line) |

The two "on" choices decide what your shortcuts do meanwhile:

- **Its buttons**: only the buttons above stop triggering shortcuts while `cds` is in front. Your other shortcuts (for example R3 twice) keep working.
- **Everything**: every shortcut is paused while `cds` is in front.

In both cases the emergency switch still works, and as soon as another window is in front (your game), the controller is entirely its own again: `cds` does nothing with it and nothing is paused. `cds` only reads the controller, like the service: it never takes it over and never sends keys anywhere.

How `cds` knows its window is in front: the terminal tells it (Alacritty, Ghostty, kitty, foot, WezTerm, Windows Terminal… report focus changes), and once a second it also checks the active window's title with Hyprland or Windows, for terminals that do not report focus. After switching away, a press within that second may still reach `cds` in such a terminal. While you are choosing a button (adding a shortcut, the emergency buttons), the button you press is taken as the choice, not as navigation.

### Language

Settings → Interface → **Language**: Auto, English or Français. Auto uses, in order: on Linux `LANGUAGE` (unless the locale is `C`), `LC_ALL`, `LC_MESSAGES`, `LANG`, then `/etc/locale.conf`; on Windows your preferred display languages. The first one that is English or French wins; anything else gives English. The choice is saved in the settings file (`[interface] language`) and applies at the next screen refresh, without restarting. The command line (`cds status`, `cds --help`, completion) uses the same choice.

Not translated, on purpose: the names of controller buttons (R3, View, D-pad…, printed on the controller), the service log lines (`[OK]`, `[IGNORED]`… shown in Activity and shared in bug reports), the technical detail of a settings-file error (it quotes the file's keys; the sentence around it is translated), a few generic texts of the command-line library (`Usage:`, `Options:`, its own error messages) and the install scripts' output.

## How "show an app" and "back to the game" behave

- The shortcut brings the app to the front. On Hyprland it switches to the app's workspace, or shows it from a special workspace. If the app is closed and a start command is set, it is started.
- Pressing the same shortcut again goes back to the window you were on (normally the game). You can change this with `f`.
- A **back to the game** shortcut works from anywhere. It returns to the remembered window. Without one: on Linux it picks a Steam game window (`steam_app_*`), then a fullscreen window, then the previous workspace; on Windows it picks a window covering the whole screen, and otherwise tells you that no game window is known yet (show an app from the game once first).

**The game also receives every press.** The controller is only listened to. Choose buttons your game does not use, or use combos with View. If a shortcut gets in the way during a game, hold View + Menu for 3 seconds to turn them all off.

## Supported controllers

- **Linux:** any device the kernel exposes as a gamepad. The D-pad works even when the kernel reports it as a "hat" axis (Xbox, Mamba): it appears as D-pad up / down / left / right, the same buttons as on Windows, so a configuration works on both. Verified on real hardware: Xbox Series X|S (USB), Mamba with its 2.4 GHz dongle (Xbox 360 mode, no Share button).
- **Windows, XInput (default):** Xbox and XInput-compatible controllers, up to four. Windows does not report Share, the Xbox button or back paddles through XInput.
- **Windows, Raw Input:** HID controllers, up to eight. PlayStation controllers (Sony) use their own button order: Cross = A, Circle = B, Square = X, Triangle = Y, Share / Create = View, Options = Menu, L2 / R2 = triggers (on or off). Other controllers use the Xbox order. The PS button and the touchpad are not used. Xbox controllers read through Raw Input share one axis for both triggers, so pressing both at once reads as neither: keep XInput for Xbox controllers.
- **Nothing on Windows has been verified with a real controller yet** (see [RESULTS.md](RESULTS.md)).

## Editing the configuration file (optional)

Everything can be done in `cds`. The file is:

- Linux: `~/.config/controller-desktop-switcher/config.toml` (`cds-daemon init-config` writes a commented default);
- Windows: `%APPDATA%\controller-desktop-switcher\config.toml`.

Gestures: `single_click`, `double_click`, `combo`. Actions: `next_workspace`, `previous_workspace`, `last_workspace`, `workspace` (with `number`), `focus_app` (with `app = "Name"`), `back_to_game`, `open_cds`. `[emergency]` has `enabled`, `buttons` (two evdev names), `hold_ms` and `notify`; `[interface]` has `terminal_theme`. Apps are `[[apps]]` entries with `name`, `class` (window class on Linux, executable name on Windows; case-insensitive; a trailing `*` matches a prefix), optional `launch`, and `if_focused = "back"` or `"stay"`. A shortcut or app can carry `enabled = false`. An invalid file is never applied: the service refuses it and the error names the faulty part (`cds check` shows it too). Restart the service after editing by hand: `cds restart` (or `r` in `cds`). `cds config path` prints where the file is.

## Command line

`cds help` shows every command with examples; `cds help <command>` explains one. The same commands can be typed in `cds` itself, in the [Console](#console) tab. Commands, options, actions and **the names of your apps** complete with `Tab` (see [Tab completion](#tab-completion)).

| Command | What it does |
| --- | --- |
| `cds` | open the settings window |
| `cds status` | service state, desktop, controllers, shortcuts, apps, update mode, configuration file |
| `cds start` · `cds stop` · `cds restart` | control the background service (Windows: also turns starting with Windows on / off) |
| `cds check` | what is detected and whether each shortcut can work here (executes nothing) |
| `cds action <action> [app or number]` | run one action now, e.g. `cds action focus_app Discord`, `cds action back_to_game`, `cds action workspace 3` (Linux) |
| `cds logs [-f] [-n N]` | what the service did; `-f` keeps following |
| `cds update [--check] [--yes]` | look for a new version and install it (see [Updates](#updates)) |
| `cds config path` · `show` · `reset` · `updates [off\|ask\|auto]` | the configuration file, how updates happen |
| `cds report [-o FILE]` | diagnostic report to share when something does not work |
| `cds completions <bash\|zsh\|fish\|powershell>` | print the tab-completion script |

The lower-level programs are still there: `cds-daemon` (the service; `cds-daemon --dry-run` on Linux runs it without executing anything) and `cds-probe`, which never performs any action:

| Linux | Windows | Purpose |
| --- | --- | --- |
| `cds-probe list` (`--all`) | `cds-probe list` | detected controllers (Windows: XInput and Raw Input) |
| `cds-probe info N` | — | details of `/dev/input/eventN` |
| `cds-probe monitor N` | `cds-probe monitor [--seconds N]` | live button presses |
| `cds-probe passive-check N` | — | proves two readers receive the same events |
| — | `cds-probe background-check [--seconds N]` | checks that the controller is still read while another window is in front |
| `cds-probe identify N --output pad.toml` | — | press each button to identify it |
| `cds-probe gestures N` | `cds-probe gestures [--seconds N]` | shows recognised gestures, executes nothing (Windows: your own shortcuts) |
| `cds-probe report --output report.txt` | `cds-probe report --output report.txt` | report for troubleshooting (no serial numbers, no window titles) |

On Windows, add `--xinput` or `--rawinput` to `list`, `monitor`, `background-check` and `gestures` to choose how controllers are read (default: your setting).

### Tab completion

- **Linux:** installed by the package for bash, zsh and fish; open a new terminal. (bash needs the `bash-completion` package, present on Omarchy.)
- **Windows (PowerShell):** `install.ps1` adds one line to your PowerShell profiles. By hand: `Add-Content $PROFILE 'cds completions powershell | Out-String | Invoke-Expression'`. PowerShell only runs profiles if its execution policy allows it; if completion does not appear, run `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` (no administrator rights needed).

Completion is dynamic: it asks `cds` at every `Tab`, so it always offers the actions available on this system and the apps currently in your configuration.

## Updates

`cds update` looks for a new version and installs it, the same way on Linux and Windows, with **git only** (your usual access to the repository: SSH key or HTTPS credentials; any host, GitHub or GitLab):

1. by default it follows **releases**: it asks git for the published versions (tags `vX.Y.Z`, `git ls-remote --tags` in the clone you installed from) and offers the latest one only if it is newer than yours (it never goes back, even from a development build);
2. if there is one, it runs the installation script of that clone again: it checks out that release, builds and installs (Linux: `install.sh`, your password is asked once for `pacman`; Windows: `install.ps1`, no administrator rights). The service is restarted if it was running.

**Development version**: Settings → General → Update channel → Development (or `cds config channel dev`) follows every new commit of `main` instead. `cds update --dev` does it once, without changing the setting. Back to releases: `cds config channel stable` (the next release newer than your build is then installed).

`cds update --check` only tells you. `cds update` works for copies installed with `install.sh` / `install.ps1`; a copy installed with the Windows installer is updated by running a newer installer.

**Choose how updates happen** with `cds config updates <mode>` or `cds` → Settings → General → Automatic updates:

| Mode | Linux | Windows |
| --- | --- | --- |
| `off` (default) | only when you run `cds update` | same |
| `ask` | every time `cds` opens, it looks and asks before installing | same |
| `auto` | every time `cds` opens, it installs without asking; `pacman` still asks your password, so it cannot be silent | **silent, at every sign-in**: after the service has started, the new version is built and installed in the background, without a window and at the lowest priority, then the service restarts |

With `auto` on Windows, git must reach the repository without asking anything (an SSH agent with your key loaded, or saved HTTPS credentials, as Git for Windows does by default). If it cannot, or if there is no network (it tries twice, 15 s apart), nothing is installed and the reason is written in the log (`cds logs`, lines starting with `[updates]`); the build output goes to `%LOCALAPPDATA%\controller-desktop-switcher\update.log`. The build uses CPU for a few minutes; at the lowest priority it gives way to a game, but you can keep `ask` if you prefer to choose the moment.

## Troubleshooting

| Problem | What to do |
| --- | --- |
| Nothing happens when I press | Is the top bar `SERVICE ON`? Is the controller listed on the Dashboard? Are shortcuts turned off (View + Menu)? Look at the activity log. |
| Double clicks are missed | Raise the double-click delay in Settings. |
| Actions happen twice (Steam) | Keep "Ignore virtual controllers" on. |
| Linux: "Hyprland not found" | Workspaces and app focus need Hyprland. Other desktops are not supported. |
| Windows: the app's taskbar button blinks but the app does not come forward | Windows refused to give the focus to a background program. Try again from the game, or turn on Settings → Windows → **Focus assist** (see [SECURITY.md](../SECURITY.md#windows-foreground-lock)). |
| Windows: the game minimises when the app appears | The game uses exclusive fullscreen. Switch it to borderless windowed. |
| Windows: nothing happens while a game is in front | Run `cds-probe background-check`. If it says `FAILED`, try `cds-probe background-check --rawinput`; if that passes, choose Raw Input in Settings. |
| Windows: a PlayStation controller is not seen | Settings → Windows → Controller reading → Raw Input, then `s`. Check with `cds-probe list`. |
| `cds update` says git cannot reach the repository | your git access is the one used: try `git fetch` in your clone (SSH key loaded? token still valid?). |
| `cds update` does not know where your clone is | run `install.sh` / `install.ps1` from your clone once (it records the location). |
| Something else | `cds report -o report.txt` and send the file. |
| Boxes or question marks in `cds` | Settings → Look → Square, or ASCII (or `NERD_FONTS=0`). |
| Colours look wrong, or unreadable on a light background | Settings → Colors → Light (or Dark). Auto asks the terminal for its background; some terminals (and tmux without passthrough) do not answer, and dark is then assumed. Settings → Terminal theme → On uses your theme's 16 colours instead; `NO_COLOR=1` turns colours off. |
| No notification when the emergency switch is used | Linux: `notify-send` must be installed (package `libnotify`) and a notification daemon running (mako on Omarchy); `cds logs` shows `[EMERGENCY] no notification: …` otherwise. Settings → Emergency switch → Notification must be On. |
| "Open Controller Desktop Switcher" does nothing | `cds logs` says why. Linux: install `xdg-terminal-exec` or set `$TERMINAL` for the service (`systemctl --user set-environment TERMINAL=alacritty`). |
| I cannot select text with the mouse in `cds` | Hold Shift while selecting, or Settings → Mouse → Off. |
| The controller does nothing in `cds` | Settings → Interface → Controller navigation must be on, and the `cds` window must be the active one. |
| A shortcut stopped working while `cds` is open | Controller navigation pauses shortcuts while `cds` is in front: only its buttons ("Its buttons") or all of them ("Everything"). Switch to another window, or turn it off. |
| Clicks do nothing | Your terminal does not report the mouse (or Mouse is Off in Settings). Use the keyboard; everything works without the mouse. |
| `cds` is in the wrong language | Settings → Interface → Language. With Auto, check `echo $LANG` (Linux) or Windows display language. |
