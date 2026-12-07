# Installing Controller Desktop Switcher

- [Windows](#windows)
- [Omarchy / Hyprland](#omarchy--hyprland)

---

## Windows

**Requirements:** Windows 10 or 11 (64-bit), **git**, and a controller (Xbox / XInput, or PlayStation / HID with Raw Input). No administrator rights.

Like on Linux, the program is built from your clone of the repository, so installing and updating only need git, with your usual access to the repository (SSH key or HTTPS credentials). It works the same wherever the repository is hosted (GitHub, GitLab…).

### Install

In **PowerShell** (Windows Terminal):

```powershell
git clone git@github.com:Exo-create/controller-desktop-switcher.git   # or the HTTPS URL; your usual git access
cd controller-desktop-switcher
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

(`-ExecutionPolicy Bypass` only applies to that one run: by default Windows refuses to run any script. If your policy already allows local scripts, `.\install.ps1` is enough.)

`install.ps1`:

1. checks out the latest release (tag `vX.Y.Z`; `-Dev`: the latest commit of `main`; `-Here`: the folder as it is); if that version comes with a different `install.ps1`, the new one does the rest;
2. installs Rust for your user if it is missing (with winget, the GNU toolchain: no Visual Studio, no MinGW, no administrator rights; about 300 MB), plus rustup's LLVM tools (`llvm-tools`), whose `llvm-ar` serves as the `dlltool` that some Windows libraries need to build;
3. builds the programs (a few minutes the first time);
4. installs them for your user, adds `cds` to your PATH, a Start menu entry and tab completion in PowerShell;
5. starts the service (and from now on at every sign-in), then opens `cds`.

What it writes (your user profile only):

| What | Where |
| --- | --- |
| Programs | `%LOCALAPPDATA%\Programs\Controller Desktop Switcher` (with `installed-commit`, the commit they were built from) |
| Start menu entry | "Controller Desktop Switcher" (opens `cds.exe`) |
| `cds` in any terminal | the folder is added to your user `Path` (`HKCU\Environment`) |
| Tab completion | one line in your PowerShell profiles, marked `# Controller Desktop Switcher` |
| Settings | `%APPDATA%\controller-desktop-switcher\config.toml` (created on first save) |
| Log, location of your clone | `%LOCALAPPDATA%\controller-desktop-switcher\` (log: at most two files of 1 MB) |
| Start with Windows | value `ControllerDesktopSwitcher` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` |

### First launch

Type `cds` in a new terminal (or use the Start menu entry). The top bar shows `SERVICE ON` when the background service runs. If it shows `SERVICE OFF`, press `t`.

Before relying on it, check once that Windows lets the service read your controller while another window is in front:

```powershell
cds-probe background-check
```

Click another window, press buttons, wait for the result. `PASSED` means it works. With `FAILED`, try `cds-probe background-check --rawinput`; if that passes, choose **Raw Input** in `cds` → Settings → Windows → Controller reading. PlayStation controllers always need Raw Input.

### Update

```powershell
cds update
```

It asks git for the latest release (`git ls-remote --tags` in your clone) and, if it is newer than yours, runs `install.ps1` from your clone again: check out that release, build, replace the programs, restart the service if it was running. Your settings are kept. Running `.\install.ps1` in the clone does the same. To follow every commit of `main` instead: `cds config channel dev` (once: `cds update --dev`, or `.\install.ps1 -Dev`).

To choose how updates happen: `cds config updates off | ask | auto` (or `cds` → Settings → General → Automatic updates). With `auto`, Windows updates **silently at every sign-in**: once the service has started, git is asked for a new commit and, if there is one, `install.ps1` runs in the background, without a window and at low priority, then restarts the service. Details go to `%LOCALAPPDATA%\controller-desktop-switcher\update.log`.

### Uninstall

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall
```

Stops the service, removes the startup entry, the programs, the PATH entry, the Start menu entry and the completion line, then asks whether to also delete your settings and log.

### Without git: installer or portable zip

For someone who does not use git, the CI also builds an installer and a portable zip (**Actions** → a green **ci** run → artifact **controller-desktop-switcher-windows**, or a release when a `v…` tag is pushed on GitHub). The installer works without administrator rights, is not code-signed (SmartScreen: **More info → Run anyway**), and is removed from **Settings → Apps**. Such a copy is **not** updated by `cds update` (there is no clone to build from): run a newer installer instead.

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

`install.sh` first checks out the latest release in the clone (tag `vX.Y.Z`; `./install.sh --dev`: the latest commit of `main`; `--here`: the folder as it is). If that version comes with a different `install.sh`, it hands over to the new one, so the steps that run are always those of the version being installed. Then it asks for your password **once**: a single `sudo` command starts right away, installs any missing build tool, then waits for the end of the build to install the package (no other password prompt, however long the build takes). Meanwhile it builds a real pacman package with `makepkg` as your user (the build runs the test suite). Then it restarts the user service and opens `cds`. It also remembers where the clone is, for `cds update`.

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

It asks git for the latest release (`git ls-remote --tags` in your clone, with your usual git access: SSH key or HTTPS credentials) and, if it is newer than the installed version, runs `install.sh` from your clone again (your password is asked once). Running `./install.sh` in the clone does the same. To follow every commit of `main` instead: `cds config channel dev` (once: `cds update --dev`, or `./install.sh --dev`).

To choose how updates happen: `cds config updates off | ask | auto` (or `cds` → Settings → General → Automatic updates). On Linux, `auto` installs without asking when `cds` opens; it cannot be fully silent, because installing a package needs your password (`pacman`).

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
| git refuses to change version (local changes) | `git status`; `git stash`, then `./install.sh` again |
| After an install, `git pull` says "not on a branch" | normal: the clone is on the release tag. `git switch main` to work on main (`./install.sh --dev` does it too) |
| Controller "missing permissions" | `cds-probe info <N>`; log out and back in after plugging it the first time |
