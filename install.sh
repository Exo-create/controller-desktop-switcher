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

# ---- Droits administrateur : demandés une seule fois, tout de suite -------------------
# Une seule commande sudo, lancée maintenant (le mot de passe est demandé ici) : elle
# installe ce qui manque pour construire, puis attend le chemin du paquet construit et
# l'installe. Aucun autre sudo ensuite : on ne dépend pas de la mémoire de sudo, dont la
# durée et la portée varient selon la configuration (makepkg -si redemandait le mot de passe).
missing=$(pacman -T base-devel git || true)
command -v cargo >/dev/null || missing="${missing} rust"
work=$(mktemp -d)
mkfifo "${work}/ready"
exec 4<>"${work}/ready" # lecture-écriture : l'ouverture ne bloque pas
trap 'exec 3>&- 2>/dev/null; rm -rf "${work}"' EXIT

say "Administrator rights are needed to install the package: your password is asked now, once"
# shellcheck disable=SC2016 # variables du petit script exécuté par sudo, développées par lui
exec 3> >(sudo -- sh -c '
    if [ -n "$1" ]; then pacman -S --needed --noconfirm $1 || exit 1; fi
    echo ready >"$2"
    IFS= read -r pkg || exit 0
    [ -n "${pkg}" ] || exit 0
    exec pacman -U --noconfirm -- "${pkg}"
' sh "${missing}" "${work}/ready")
ROOT=$!
# Attendre le mot de passe (et les outils de construction). Si sudo échoue, il se termine.
until IFS= read -r -t 1 -u 4 _; do
    if ! kill -0 "${ROOT}" 2>/dev/null; then
        echo "Administrator rights were not granted: nothing was changed." >&2
        exit 1
    fi
done

say "Getting the latest version"
# makepkg réécrit la ligne pkgver= du PKGBUILD à chaque construction : ce n'est
# pas une vraie modification, on la remet en place pour que git pull ne bloque pas.
git checkout -- packaging/arch/PKGBUILD
git pull --ff-only

# Ancienne installation par script (avant le paquet) : elle masquerait le paquet, on la retire.
if [[ -e "${HOME}/.config/systemd/user/cds-daemon.service" || -e "${HOME}/.local/bin/cds-daemon" ]]; then
    say "Removing the old script-based installation"
    systemctl --user disable --now cds-daemon 2>/dev/null || true
    rm -f "${HOME}/.local/bin/cds" "${HOME}/.local/bin/cds-daemon" "${HOME}/.local/bin/cds-probe" \
        "${HOME}/.config/systemd/user/cds-daemon.service"
fi

say "Building the package (no administrator rights needed for this part)"
(cd packaging/arch && makepkg -f --noconfirm)
pkg=$(cd packaging/arch && makepkg --packagelist | grep -v -- '-debug-' | head -n 1)
git checkout -- packaging/arch/PKGBUILD
if [[ ! -f ${pkg} ]]; then
    echo "The built package was not found (${pkg})." >&2
    exit 1
fi

say "Installing the package"
printf '%s\n' "${pkg}" >&3
exec 3>&-
if ! wait "${ROOT}"; then
    echo "The package could not be installed: the previous version is unchanged." >&2
    exit 1
fi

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
