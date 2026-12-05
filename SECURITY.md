# Security

Controller Desktop Switcher runs in the background next to games. It has to be harmless to the game, to the system and to the user's privacy. This page says what it does, what it never does, and the risks that remain.

## Security model

- Runs as **your own user**, with no privileges beyond yours. Normal use needs no root and no administrator rights. On Linux, `pacman` needs root only to install the package. On Windows, the installer is per-user (`PrivilegesRequired=lowest`).
- Trusts **your own configuration file** and the windows of **your own session**. It does not defend against another program that already runs as you: such a program could do far more than this one.
- Has no telemetry and no listening socket. The only network access is **updates**, through git with your own access to the repository: when you run `cds update`, when `cds` opens (update mode `ask`, or `auto` on Linux), or at sign-in (mode `auto` on Windows). Updates are off by default. See "Updates" below.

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
- **Pause while choosing a button:** while `cds` waits for you to press the button of a new shortcut, it rewrites an empty file every second (`$XDG_RUNTIME_DIR/controller-desktop-switcher/capture`, or `%LOCALAPPDATA%\controller-desktop-switcher\capture`). The service ignores shortcuts while that file is less than 3 s old, so a file left behind by a crash never blocks it. Controller input itself is not affected: the game still receives every button.
- **Logs:** they record gestures, actions and window **classes** (e.g. `discord`), never window titles (which can contain private messages or file names). Linux logs go to the systemd journal. On Windows, `%LOCALAPPDATA%\controller-desktop-switcher\cds-daemon.log` rotates at 1 MiB, keeping two files at most.

## Updates

- Updates use **git only**, in your own clone of the repository, with your own access (SSH key or HTTPS credentials): `git ls-remote` to compare (release tags by default, or `main` on the development channel), then the installation script checks out that version and builds. The program contains no HTTP client, stores no token, and depends on no hosting service. git is never allowed to ask for a user name in the background (`GIT_TERMINAL_PROMPT=0`): it fails instead.
- **Linux:** the package is rebuilt by `install.sh` from the clone it was last run from. Root is only used by `pacman`, which asks for your password; the program never runs `sudo` silently. `install.sh` runs exactly one `sudo` command, at the start, so that the password is asked once: it installs missing build tools, then waits (reading a single line from the script) for the path of the package built as your user, and runs `pacman -U` on it. If the build fails or is interrupted, it exits without installing anything.
- **Windows:** `install.ps1` builds and installs for your user only (no administrator rights). If Rust is missing, it installs it with winget for your user (GNU toolchain, so no Visual Studio). It adds `cds` to your user `Path`, a Start menu entry and one line to your PowerShell profiles (tab completion). `cds update` starts it with `powershell -ExecutionPolicy Bypass -File <your clone>\install.ps1`: Windows refuses local scripts by default, and the bypass applies to that one run of your own script only; the policy itself is never changed.
- Update modes: `off` (default), `ask`, `auto`. Only `auto` on Windows installs without a question: at sign-in, after the service has started, `install.ps1 -Update` runs without a window at the lowest priority (`IDLE_PRIORITY_CLASS`). The service it restarts is explicitly started at normal priority. In the background, git is never allowed to ask for anything (`GIT_TERMINAL_PROMPT=0`, SSH `BatchMode=yes`): it fails instead and the reason is logged. On Linux, `auto` still goes through `pacman`, which asks for your password.
- The Windows installer (for people without git) is **not code-signed**: you trust whoever can publish it.

## Windows foreground lock

Windows does not let a background program steal the focus at will: instead, the target's taskbar button may blink. By default, the program respects this. It then reports that Windows refused, and suggests a fix.

The setting **Focus assist** (Settings → Windows) (`[windows] focus_assist = true`, off by default) enables one documented workaround: it briefly attaches to the foreground window's input queue (`AttachThreadInput`) before asking again. It is skipped when the foreground window is not responding. It works around a Windows protection, which is why it is opt-in. The undocumented `SwitchToThisWindow` API is not used.

## Accepted risks

| Risk | Why it is accepted |
| --- | --- |
| Another program running as you could hold the `Local\cds-daemon-instance` mutex or signal `Local\cds-daemon-stop` (Windows) | It can only stop or block this program. A program running as you can already do that and more. |
| Hyprland's `exec` runs your `launch` command through a shell | It is your own configuration, applied with your own rights, exactly as Hyprland does for its config. |
| `systemctl`, `journalctl`, `fc-list`, `omarchy-font-current` are looked up in `PATH` (Linux, `cds` interface and service control) | Your `PATH` is under your control; only read-only queries and your own user service are involved. |
| Installer and executables are not code-signed | SmartScreen warns on first run. Download only from this repository. |
| Updates run code published in the repository | Anyone who can push to `main` can ship code to people who update; with `auto` on Windows, without a confirmation. Updates are off by default and `ask` keeps a confirmation. |

## Dependencies

`cargo audit` runs in CI on every push and fails on any known vulnerability **or** warning (unmaintained or unsound crates). `Cargo.lock` is committed and every build uses `--locked`. Third-party GitHub Actions are pinned to commit hashes.

## Reporting a problem

Please open a **private** security advisory on the GitHub repository (Security → Report a vulnerability), or contact the maintainers directly. Do not open a public issue for a vulnerability. Include the version (shown in the `cds` title bar), the platform, and the steps to reproduce.
