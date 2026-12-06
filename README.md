# Controller Desktop Switcher

Use your game controller to bring Discord, your browser or Spotify to the front, jump back to the game, and (on Linux / Hyprland) switch workspaces, without putting the controller down and without ever getting in the way of the game.

The controller is only **listened to**: the game keeps receiving every press exactly as before. Nothing is intercepted, injected or emulated.

## What it does

| | Omarchy / Hyprland (Linux) | Windows 10 / 11 |
| --- | --- | --- |
| Show an app with a controller gesture, start it if closed | yes | yes |
| Back to the game (same gesture again, or its own gesture) | yes | yes |
| Next / previous / numbered workspace | yes | no: Windows has no public API for virtual desktops |
| Gestures: single click, double click, combo (hold + press), triggers | yes | yes |
| Controllers | anything the kernel exposes as a gamepad (evdev) | XInput (Xbox and XInput-mode pads), or Raw Input (PlayStation and other HID controllers) |
| Settings window and command line (`cds`, with tab completion); the same commands in a Console tab inside the window | yes | yes |
| Languages: English, French (follows the system by default) | yes | yes |
| Keyboard and mouse in the settings window; light / dark terminals, ASCII fallback | yes | yes |
| `cds update` with git; releases by default, development channel on demand; updates off, offered, or automatic | yes (automatic still asks for your password) | yes (automatic = silent at sign-in, per user, no admin) |
| Runs in the background, starts with the session | systemd user service | per-user startup entry |
| Administrator / root needed | no (only to install the package) | no |

A safety switch is on by default: hold **View + Menu for 3 seconds** to turn every shortcut off (and again to turn them back on); a notification confirms it. Its buttons, hold time and notification are set in Settings → Emergency switch, where it can also be turned off.

A controller shortcut can also open `cds` itself: it brings its window to the front, or starts it in a terminal.

## Limitations

- **The game also receives your presses.** Pick buttons or gestures your game does not use (a double click on R3, or a combo with View, are good candidates). `cds` warns you when a button is commonly used by games.
- **Windows:** apps only, no workspaces. Windows does not report Share, the Xbox button or back paddles through XInput. Windows may refuse to bring a window to the front from a background program (its taskbar button blinks instead); an opt-in setting allows a workaround. Fullscreen-exclusive games are minimised when another window comes to the front: use borderless windowed mode.
- **Linux:** workspaces and app focus need **Hyprland**. Other desktops are detected and reported as unsupported; nothing is pretended.
- **Updates** only need git (your usual access to the repository, wherever it is hosted): the program is rebuilt from your clone, on Linux and on Windows.
- Hardware verification so far: see [docs/RESULTS.md](docs/RESULTS.md). Translating `cds`: [docs/LOCALIZATION.md](docs/LOCALIZATION.md). The Windows version (XInput and Raw Input) is built and unit-tested on Windows by CI, but **has not yet been run with a real controller**.

## Install

- **Windows:** `git clone`, then `install.ps1` (builds and installs for your user, no administrator rights); an installer also exists for people without git. See [INSTALL.md](INSTALL.md#windows).
- **Omarchy / Arch Linux:** `./install.sh` builds and installs a pacman package (password asked once). See [INSTALL.md](INSTALL.md#omarchy--hyprland).

Then type `cds` in a terminal (or use the Start menu entry on Windows) and follow [the user guide](docs/USER_GUIDE.md). `cds help` lists the commands; `cds update` updates.

## Documentation

| Document | For |
| --- | --- |
| [INSTALL.md](INSTALL.md) | installing, updating, uninstalling on Windows and Omarchy |
| [docs/USER_GUIDE.md](docs/USER_GUIDE.md) | first launch, shortcuts, apps, settings, troubleshooting |
| [SECURITY.md](SECURITY.md) | what the program may and may not do, reporting issues |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | how it works inside |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | building, testing, releasing |
| [docs/TESTING.md](docs/TESTING.md) | manual test checklist (real hardware) |
| [docs/RESULTS.md](docs/RESULTS.md) | what has actually been verified on real hardware |

## License

MIT, see [LICENSE](LICENSE).
