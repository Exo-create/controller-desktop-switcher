#!/usr/bin/env bash
# Installe ou met à jour Controller Desktop Switcher sous forme de paquet pacman.
# Toujours la même commande : ./install.sh   (cds update l'appelle avec --update)
#   par défaut : la dernière release (tag vX.Y.Z) ; --dev : le dernier commit de main ;
#   --here : le code de ce dossier tel quel (CI, essai d'une modification locale).
# Désinstaller : sudo pacman -R controller-desktop-switcher
#
# Tout le script est entre accolades : bash le lit en entier avant de commencer, car le
# passage à une autre version (git checkout) peut remplacer ce fichier pendant qu'il tourne.
# Si la version choisie a un autre install.sh, c'est lui qui fait la suite (voir plus bas).
{
set -euo pipefail
cd "$(dirname "$0")"
SELF=$(sha256sum install.sh)

say() { printf '\033[1m==> %s\033[0m\n' "$*"; }

OPEN_CDS=1
TARGET=release
PASS=() # options transmises au nouveau script s'il faut le relancer
for arg in "$@"; do
    case "${arg}" in
        --update | --no-open)
            OPEN_CDS=0
            PASS+=("${arg}")
            ;;
        --dev) TARGET=dev ;;
        --here) TARGET=here ;;
        -h | --help)
            echo "Usage: ./install.sh [--dev | --here] [--no-open]"
            echo "  Build, install (or update) the package and start the service."
            echo "  (default)  the latest release (tag vX.Y.Z)"
            echo "  --dev      the latest commit of main (development version)"
            echo "  --here     the code of this folder as it is (no git command)"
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

# ---- Version à installer : choisie avant tout le reste --------------------------------
# makepkg réécrit la ligne pkgver= du PKGBUILD à chaque construction : ce n'est
# pas une vraie modification, on la remet en place pour que git ne bloque pas.
git checkout -- packaging/arch/PKGBUILD
# Dernière release : le plus grand tag vX.Y.Z (préversions ignorées).
latest_release() {
    git tag -l 'v[0-9]*' | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -n 1 || true
}
follow_main() {
    git checkout --quiet main
    git pull --ff-only
}
case "${TARGET}" in
    here)
        if [[ -n ${CDS_INSTALL_CONTINUE:-} ]]; then
            say "Continuing with the installation script of this version"
        else
            say "Building the code of this folder as it is (--here)"
        fi
        ;;
    dev)
        say "Getting the development version (latest commit of main)"
        follow_main
        ;;
    release)
        say "Getting the latest release"
        git fetch --quiet --tags origin
        tag=$(latest_release)
        if [[ -z ${tag} ]]; then
            say "No release is published yet: installing the development version (main)"
            follow_main
        else
            git -c advice.detachedHead=false checkout --quiet "${tag}"
            say "Release ${tag}"
        fi
        ;;
esac

# La version choisie a un autre install.sh : ce script-ci (déjà en mémoire) est celui de
# l'ancienne version et ferait les anciennes étapes. On passe la main au nouveau, sur la
# version déjà choisie (--here : pas de nouveau git checkout, donc pas de boucle).
if [[ ${TARGET} != here && $(sha256sum install.sh) != "${SELF}" ]]; then
    say "The installation script changed in this version: running the new one"
    exec env CDS_INSTALL_CONTINUE=1 bash ./install.sh --here "${PASS[@]}"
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
exit 0
}
