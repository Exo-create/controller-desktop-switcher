# Installing Controller Desktop Switcher

- [Windows](#windows)
- [Omarchy / Hyprland](#omarchy--hyprland)

---

## Windows

**Requirements:** Windows 10 or 11 (64-bit), an Xbox or XInput-compatible controller. No administrator rights, no development tools.

### Install

1. Get `controller-desktop-switcher-<version>-windows-setup.exe`:
   - from the repository's **Releases** page (each `v…` tag publishes one), or
   - from **Actions** → the latest green **ci** run → artifact **controller-desktop-switcher-windows** (a zip that contains the installer and a portable zip).

   The repository is private: you must be signed in to GitHub with access to it.
2. Run the installer. Windows SmartScreen may warn that the publisher is unknown, because the installer is not code-signed. Click **More info → Run anyway** only if you downloaded it from this repository.
3. Keep **"Start the service now and every time Windows starts"** checked. Click **Install**, then **Finish** (this opens the settings window).

The installer writes only to your user profile:

| What | Where |
| --- | --- |
| Programs | `%LOCALAPPDATA%\Programs\Controller Desktop Switcher` |
| Start menu entry | "Controller Desktop Switcher" (opens `cds.exe`) |
| Settings | `%APPDATA%\controller-desktop-switcher\config.toml` (created on first save) |
| Log | `%LOCALAPPDATA%\controller-desktop-switcher\cds-daemon.log` (at most two files of 1 MB) |
| Start with Windows | value `ControllerDesktopSwitcher` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` |

### First launch

Open **Controller Desktop Switcher** from the Start menu. The top bar shows `SERVICE ON` when the background service runs. If it shows `SERVICE OFF`, press `t`.

Before relying on it, check once that Windows lets the service read your controller while another window is in front. In the installation folder, open a terminal and run:

```powershell
.\cds-probe.exe background-check
```

Click another window, press buttons, wait for the result. `PASSED` means it works. With `FAILED`, please report the output (see the user guide).

### Portable version (no installer)

Unzip `controller-desktop-switcher-<version>-windows-portable.zip` anywhere in your profile, open `cds.exe`, press `t`. To remove it: `t` again in `cds` (this also removes the startup entry), then delete the folder.

### Update

Run the new installer: it stops the service, replaces the programs, and starts the service again. Your settings are kept.

### Uninstall

**Settings → Apps → Installed apps → Controller Desktop Switcher → Uninstall.** The service is stopped and its startup entry removed. You are asked whether to also delete your settings and log.

---

## Omarchy / Hyprland

**Supported:** Omarchy and other Arch-based systems running **Hyprland** (tested with Hyprland 0.56.2, both the classic and the 0.55+ Lua `dispatch` syntax). Other Linux desktops: the service runs and tells you that workspaces and app focus are not supported there.

**Requirements:** `git`, `base-devel` and `rust` (the script installs what is missing), and a user session started by systemd (the default on Omarchy). Root is only needed by `pacman` to install the package; the program itself never runs as root.

**Permissions:** controllers are read through `/dev/input/event*`. On Omarchy, the logged-in user already has access to game controllers (`uaccess`); no group change is needed. `cds-probe list` tells you if a controller is not readable.

### Install

```bash
sudo pacman -S --needed github-cli && gh auth login     # once: the repository is private
gh repo clone Exo-create/controller-desktop-switcher
cd controller-desktop-switcher
./install.sh
```

`install.sh` updates the clone (`git pull`), builds a real pacman package with `makepkg -si` (the build runs the test suite), enables and starts the user service, then opens `cds`.

What the package installs:

| What | Where |
| --- | --- |
| Programs | `/usr/bin/cds`, `/usr/bin/cds-daemon`, `/usr/bin/cds-probe` |
| Service | `/usr/lib/systemd/user/cds-daemon.service`, enabled for graphical sessions |
| Documentation | `/usr/share/doc/controller-desktop-switcher/` |
| Your settings | `~/.config/controller-desktop-switcher/config.toml` (created on first save) |

**Hyprland IPC:** nothing to configure. The service talks to Hyprland through its own command socket in `$XDG_RUNTIME_DIR/hypr/<instance>/.socket.sock`, which only your user can open.

### Update

```bash
cd controller-desktop-switcher
./install.sh
```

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
| Controller "missing permissions" | `cds-probe info <N>`; log out and back in after plugging it the first time |
