# Installing Controller Desktop Switcher

- [Windows](#windows)
- [Omarchy / Hyprland](#omarchy--hyprland)

---

## Windows

**Requirements:** Windows 10 or 11 (64-bit), an Xbox or XInput-compatible controller. No administrator rights, no development tools.

### Install in one command

In **PowerShell** (Windows Terminal):

```powershell
winget install --id GitHub.cli --exact     # once; Windows may ask for approval (for gh only)
```

Open a **new** terminal (so it finds `gh`), then:

```powershell
gh auth login                              # once: the repository is private
gh api -H "Accept: application/vnd.github.raw" repos/Exo-create/controller-desktop-switcher/contents/install.ps1 | Out-String | Invoke-Expression
```

`install.ps1` downloads the installer of the latest release and runs it without questions: it installs for your user only, starts the service (and from now on at every sign-in), adds `cds` to your PATH and turns on tab completion in PowerShell. Then open a new terminal and type `cds`.

**A release must have been published** on GitHub (CI does it for every `v…` tag); before that, use the installer from a CI run, below.

### Install by hand (installer)

1. Get `controller-desktop-switcher-<version>-windows-setup.exe`:
   - from the repository's **Releases** page, or
   - from **Actions** → the latest green **ci** run → artifact **controller-desktop-switcher-windows** (a zip that contains the installer and a portable zip).
2. Run it. Windows SmartScreen may warn that the publisher is unknown, because the installer is not code-signed. Click **More info → Run anyway** only if you downloaded it from this repository.
3. Keep both boxes checked: **"Start the service now and every time Windows starts"** and **"Add cds to PATH"**. Click **Install**, then **Finish** (this opens the settings window).

The installer writes only to your user profile:

| What | Where |
| --- | --- |
| Programs | `%LOCALAPPDATA%\Programs\Controller Desktop Switcher` |
| Start menu entry | "Controller Desktop Switcher" (opens `cds.exe`) |
| Settings | `%APPDATA%\controller-desktop-switcher\config.toml` (created on first save) |
| Log | `%LOCALAPPDATA%\controller-desktop-switcher\cds-daemon.log` (at most two files of 1 MB) |
| Start with Windows | value `ControllerDesktopSwitcher` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` |
| `cds` in any terminal | the folder is added to your user `Path` (`HKCU\Environment`), if that box was checked |

### First launch

Open **Controller Desktop Switcher** from the Start menu. The top bar shows `SERVICE ON` when the background service runs. If it shows `SERVICE OFF`, press `t`.

Before relying on it, check once that Windows lets the service read your controller while another window is in front. In the installation folder, open a terminal and run:

```powershell
cds-probe background-check
```

Click another window, press buttons, wait for the result. `PASSED` means it works. With `FAILED`, try `cds-probe background-check --rawinput`; if that passes, choose **Raw Input** in `cds` → Settings → Windows controller input. PlayStation controllers always need Raw Input.

### Portable version (no installer)

Unzip `controller-desktop-switcher-<version>-windows-portable.zip` anywhere in your profile, open `cds.exe`, press `t`. To remove it: `t` again in `cds` (this also removes the startup entry), then delete the folder. `cds update` replaces the portable copy by the installed version.

### Update

```powershell
cds update
```

It downloads the installer of the latest release and runs it: the service is stopped, the programs replaced, and the service started again. Your settings are kept. Running a newer installer by hand does the same. To update automatically at every sign-in: `cds config auto-update on`.

### Uninstall

**Settings → Apps → Installed apps → Controller Desktop Switcher → Uninstall.** The service is stopped and its startup entry removed. You are asked whether to also delete your settings and log.

---

## Omarchy / Hyprland

**Supported:** Omarchy and other Arch-based systems running **Hyprland** (tested with Hyprland 0.56.2, both the classic and the 0.55+ Lua `dispatch` syntax). Other Linux desktops: the service runs and tells you that workspaces and app focus are not supported there.

**Requirements:** `git`, `base-devel` and `rust` (the script installs what is missing), and a user session started by systemd (the default on Omarchy). Root is only needed by `pacman` to install the package; the program itself never runs as root.

**Permissions:** controllers are read through `/dev/input/event*`. On Omarchy, the logged-in user already has access to game controllers (`uaccess`); no group change is needed. `cds-probe list` tells you if a controller is not readable.

### Install

```bash
git clone git@github.com:Exo-create/controller-desktop-switcher.git   # or the HTTPS URL; your usual git access
cd controller-desktop-switcher
./install.sh
```

`install.sh` asks for your password **once** (it keeps `sudo` active during the build, which takes several minutes), updates the clone (`git pull`), builds a real pacman package with `makepkg -si` (the build runs the test suite), starts the user service, then opens `cds`. It also remembers where the clone is, for `cds update`.

What the package installs:

| What | Where |
| --- | --- |
| Programs | `/usr/bin/cds`, `/usr/bin/cds-daemon`, `/usr/bin/cds-probe` |
| Tab completion | bash, zsh and fish, in `/usr/share/…` (dynamic: it asks `cds`) |
| Service | `/usr/lib/systemd/user/cds-daemon.service`, enabled for graphical sessions |
| Documentation | `/usr/share/doc/controller-desktop-switcher/` |
| Your settings | `~/.config/controller-desktop-switcher/config.toml` (created on first save) |

**Hyprland IPC:** nothing to configure. The service talks to Hyprland through its own command socket in `$XDG_RUNTIME_DIR/hypr/<instance>/.socket.sock`, which only your user can open.

### Update

```bash
cds update
```

It asks git for the latest commit of `main` (`git ls-remote` in your clone, with your usual git access: SSH key or HTTPS credentials) and compares it with the installed package. If there is something new, it runs `install.sh` from your clone again (your password is asked once). Running `./install.sh` in the clone does the same. To be offered updates every time `cds` opens: `cds config auto-update on`.

`cds update` uses the clone `install.sh` was last run from (it records the location). If you move or delete the clone, clone it again and run `./install.sh` from it once.

### Uninstall

```bash
sudo pacman -R controller-desktop-switcher
rm -r ~/.config/controller-desktop-switcher      # optional: your settings
```

### Build by hand (without the package)

```bash
cargo build --release --locked
./target/release/cds-daemon --dry-run      # foreground, executes nothing, logs gestures
```

### Installation troubleshooting

| Symptom | Check |
| --- | --- |
| `cds` shows `SERVICE NOT INSTALLED` | the package is not installed: `pacman -Q controller-desktop-switcher` |
| `SERVICE OFF` after login | `systemctl --user status cds-daemon`; start it with `t` in `cds` |
| `git pull` refuses (local changes) | `git status`; `git stash`, then `./install.sh` again |
| The password is still asked twice | your `sudo` is set to forget immediately (`timestamp_timeout=0`); `install.sh` cannot change that |
| Controller "missing permissions" | `cds-probe info <N>`; log out and back in after plugging it the first time |
