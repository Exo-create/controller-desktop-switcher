#!/usr/bin/env bash
# Installe ou met à jour Controller Desktop Switcher sous forme de paquet pacman.
# Toujours la même commande : ./install.sh   (cds update l'appelle avec --update)
# Désinstaller : sudo pacman -R controller-desktop-switcher
set -euo pipefail
cd "$(dirname "$0")"

say() { printf '\033[1m==> %s\033[0m\n' "$*"; }

OPEN_CDS=1
for arg in "$@"; do
    case "${arg}" in
        --update | --no-open) OPEN_CDS=0 ;;
        -h | --help)
            echo "Usage: ./install.sh [--no-open]   Build, install (or update) the package and start the service."
            exit 0
            ;;
        *)
            echo "Unknown option: ${arg} (see --help)" >&2
            exit 2
            ;;
    esac
done

if [[ ${EUID} -eq 0 ]]; then
    echo "Run this as your normal user (sudo is asked when needed)." >&2
    exit 1
fi

# Mot de passe demandé une seule fois : la construction dure plusieurs minutes, plus que
# la mémoire de sudo (5 min par défaut). On la rafraîchit en arrière-plan jusqu'à la fin.
say "Administrator rights are needed to install the package (your password is asked once)"
sudo -v
(
    while kill -0 "$$" 2>/dev/null; do
        sudo -n -v 2>/dev/null || exit 0
        # Pauses d'une seconde : rien ne traîne plus d'une seconde après la fin du script.
        for _ in $(seq 50); do
            kill -0 "$$" 2>/dev/null || exit 0
            sleep 1
        done
    done
) &
KEEPALIVE=$!
trap 'kill "${KEEPALIVE}" 2>/dev/null || true' EXIT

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

# Pour « cds update » : où se trouve cette copie du dépôt.
state="${XDG_STATE_HOME:-${HOME}/.local/state}/controller-desktop-switcher"
mkdir -p "${state}"
pwd >"${state}/source-dir"

say "Starting the service"
systemctl --user daemon-reload
systemctl --user restart cds-daemon

if [[ ${OPEN_CDS} -eq 1 ]]; then
    say "Done. Opening the interface (q to quit)."
    exec cds
fi
say "Done."
