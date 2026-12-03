#!/usr/bin/env bash
# Installe ou met à jour Controller Desktop Switcher sous forme de paquet pacman.
# Toujours la même commande : ./install.sh
# Désinstaller : sudo pacman -R controller-desktop-switcher
set -euo pipefail
cd "$(dirname "$0")"

say() { printf '\033[1m==> %s\033[0m\n' "$*"; }

if [[ ${EUID} -eq 0 ]]; then
    echo "Run this as your normal user (sudo is asked when needed)." >&2
    exit 1
fi

say "Getting the latest version"
# makepkg réécrit la ligne pkgver= du PKGBUILD à chaque construction : ce n'est
# pas une vraie modification, on la remet en place pour que git pull ne bloque pas.
git checkout -- packaging/arch/PKGBUILD
git pull --ff-only

say "Checking build tools"
sudo pacman -S --needed --noconfirm base-devel git
# Rust peut venir du paquet rust ou de rustup : on n'installe le paquet que si cargo manque.
command -v cargo >/dev/null || sudo pacman -S --needed --noconfirm rust

# Ancienne installation par script (avant le paquet) : elle masquerait le paquet, on la retire.
if [[ -e "${HOME}/.config/systemd/user/cds-daemon.service" || -e "${HOME}/.local/bin/cds-daemon" ]]; then
    say "Removing the old script-based installation"
    systemctl --user disable --now cds-daemon 2>/dev/null || true
    rm -f "${HOME}/.local/bin/cds" "${HOME}/.local/bin/cds-daemon" "${HOME}/.local/bin/cds-probe" \
        "${HOME}/.config/systemd/user/cds-daemon.service"
fi

say "Building and installing the package"
(cd packaging/arch && makepkg -si --noconfirm)
git checkout -- packaging/arch/PKGBUILD

say "Starting the service"
systemctl --user daemon-reload
systemctl --user restart cds-daemon

say "Done. Opening the interface (q to quit)."
exec cds
