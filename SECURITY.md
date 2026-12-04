# Security

Controller Desktop Switcher runs in the background next to games. It has to be harmless to the game, to the system and to the user's privacy. This page says what it does, what it never does, and the risks that remain.

## Security model

- Runs as **your own user**, with no privileges beyond yours. Normal use needs no root and no administrator rights. On Linux, `pacman` needs root only to install the package. On Windows, the installer is per-user (`PrivilegesRequired=lowest`).
- Trusts **your own configuration file** and the windows of **your own session**. It does not defend against another program that already runs as you: such a program could do far more than this one.
- Has no telemetry and no listening socket. The only network access is **updates**, with your own access to the repository (git on Linux, the GitHub CLI `gh` on Windows): when you run `cds update`, or before each start if you turned automatic updates on (off by default). See "Updates" below.

## What it never does (enforced by code and tests)

| Never | How it is enforced |
| --- | --- |
| Exclusive controller access (`EVIOCGRAB`), writes to the controller, rumble, virtual controllers | Linux: devices are opened read-only and the kernel's access mode is checked on every open. Windows: only `XInputGetState` (read) is called; with Raw Input, a hidden window that is never shown receives HID reports passively (`RIDEV_INPUTSINK`), and the flag that would hide input from other programs is never used. `crates/input/tests/no_grab.rs` scans the source and fails the build if a forbidden call appears (`EVIOCGRAB`, `uinput`, `XInputSetState`, `XInputEnable`, `SendInput`, `keybd_event`, `mouse_event`, `SetWindowsHookEx`, `BlockInput`, `RIDEV_NOLEGACY`, `LockSetForegroundWindow`, `SPI_SETFOREGROUNDLOCKTIMEOUT`, write-mode opens). The one exemption, explicitly marked in the source, is the Windows log file, which is opened for appending |
| Injecting key presses or mouse events | no API that synthesises input is used (same test) |
| Injecting code into games or other processes, global hooks, overlays | nothing of the kind is linked or called |
| Running as root or administrator | the service is a systemd **user** unit (`NoNewPrivileges=yes`, `CPUQuota=5%`, `MemoryMax=64M`, `Nice=5`) / a per-user Windows startup entry |
| Silently bypassing an OS protection | see "Windows foreground lock" below: the only workaround is off by default and documented |

## What it does

- **Linux:** reads `/dev/input/event*` for gamepads; sends commands to **Hyprland** through its command socket. It only connects to a socket that is in `$XDG_RUNTIME_DIR/hypr/<instance>/`, is a real socket (not a symlink) and is **owned by your user**. Instance names containing `/`, `\` or `..` are refused. Each command uses a short connection with a 500 ms timeout.
- **Windows:** reads controller state with XInput, or with Raw Input if you chose it. It lists top-level windows (`EnumWindows`), asks Windows to bring the chosen window to the front (`SetForegroundWindow`), and checks that it worked.
- **Starting an app:** runs the `launch` command you set for that app. On Windows the command is split into program and arguments and started directly, with **no shell** involved. On Hyprland it is passed to Hyprland's `exec`, which uses a shell as it does for your own Hyprland config.
- **Single instance:** Linux takes an `flock` on a private folder (`0700`, owned by you, symlinks refused) in `$XDG_RUNTIME_DIR`; no file is created. Windows uses a named mutex and event in your session's `Local\` namespace.
- **Configuration:** the file is limited to 256 KiB, 32 apps and 64 shortcuts. Text fields have length limits and may not contain control characters such as newlines, which prevents command injection into Hyprland's line-based protocol. An invalid file is never applied.
- **Logs:** they record gestures, actions and window **classes** (e.g. `discord`), never window titles (which can contain private messages or file names). Linux logs go to the systemd journal. On Windows, `%LOCALAPPDATA%\controller-desktop-switcher\cds-daemon.log` rotates at 1 MiB, keeping two files at most.

## Updates

- The program contains no HTTP client and stores no token. On Linux, updates use **git** in your own clone (`git ls-remote`, then `install.sh` runs `git pull`), with your SSH key or HTTPS credentials; git is never allowed to ask for a user name in the background. On Windows, they use the **GitHub CLI** (`gh`), signed in with your account, because downloading a release file from a private repository needs a GitHub sign-in that git does not provide.
- **Windows:** the installer of the latest release is downloaded over HTTPS to `%TEMP%\controller-desktop-switcher-update` and run for your user only (no administrator rights). Inno Setup checks the integrity of its own data before installing. The installer is **not code-signed**: you trust whoever can publish releases in the repository.
- **Linux:** the package is rebuilt from the latest `main` by `install.sh`, from the clone it was last run from. Root is only used by `pacman`, which asks for your password. The program never runs `sudo` silently, which is why automatic updates on Linux always ask first.
- `install.sh` keeps `sudo` active during the build so that the password is asked once. The background refresh stops when the script ends.
- `install.ps1` installs the GitHub CLI with winget if it is missing. It adds `cds` to your user `Path` and one line to your PowerShell profiles (tab completion). It never changes the execution policy: it only tells you how, if completion cannot load.

## Windows foreground lock

Windows does not let a background program steal the focus at will: instead, the target's taskbar button may blink. By default, the program respects this. It then reports that Windows refused, and suggests a fix.

The setting **Windows focus assist** (`[windows] focus_assist = true`, off by default) enables one documented workaround: it briefly attaches to the foreground window's input queue (`AttachThreadInput`) before asking again. It is skipped when the foreground window is not responding. It works around a Windows protection, which is why it is opt-in. The undocumented `SwitchToThisWindow` API is not used.

## Accepted risks

| Risk | Why it is accepted |
| --- | --- |
| Another program running as you could hold the `Local\cds-daemon-instance` mutex or signal `Local\cds-daemon-stop` (Windows) | It can only stop or block this program. A program running as you can already do that and more. |
| Hyprland's `exec` runs your `launch` command through a shell | It is your own configuration, applied with your own rights, exactly as Hyprland does for its config. |
| `systemctl`, `journalctl`, `fc-list`, `omarchy-font-current` are looked up in `PATH` (Linux, `cds` interface and service control) | Your `PATH` is under your control; only read-only queries and your own user service are involved. |
| Installer and executables are not code-signed | SmartScreen warns on first run. Download only from this repository. |
| Updates run code published in the repository | Anyone who can push to `main` (Linux) or publish a release (Windows) can ship code to users with automatic updates on. Automatic updates are off by default. |

## Dependencies

`cargo audit` runs in CI on every push and fails on any known vulnerability **or** warning (unmaintained or unsound crates). `Cargo.lock` is committed and every build uses `--locked`. Third-party GitHub Actions are pinned to commit hashes.

## Reporting a problem

Please open a **private** security advisory on the GitHub repository (Security → Report a vulnerability), or contact the maintainers directly. Do not open a public issue for a vulnerability. Include the version (shown in the `cds` title bar), the platform, and the steps to reproduce.
