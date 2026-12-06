#!/usr/bin/env bash
# Vérifie que install.sh passe la main au install.sh de la version qu'il installe quand
# celui-ci a changé (sinon l'ancien script ferait les anciennes étapes).
# Dépôt jetable : release v1.0.0 = l'install.sh actuel, release v1.1.0 = un install.sh
# remplacé par un témoin. On lance celui de v1.0.0 : c'est le témoin qui doit finir le travail.
# Aucun paquet n'est construit ni installé (le témoin s'arrête avant). Utilisateur normal.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "${tmp}"' EXIT
g() { git -c user.name=test -c user.email=test@example.invalid -c init.defaultBranch=main "$@"; }

g init -q --bare "${tmp}/origin.git"
g init -q "${tmp}/clone"
cd "${tmp}/clone"
g remote add origin "${tmp}/origin.git"
mkdir -p packaging/arch
echo 'pkgver=0' >packaging/arch/PKGBUILD
cp "${root}/install.sh" install.sh
g add -A && g commit -q -m one && g tag v1.0.0
cat >install.sh <<'EOF'
#!/usr/bin/env bash
printf 'new script:%s continue=%s\n' " $*" "${CDS_INSTALL_CONTINUE:-}" >"$(dirname "$0")/ran"
EOF
g add -A && g commit -q -m two && g tag v1.1.0
g push -q origin main --tags
g -c advice.detachedHead=false checkout -q v1.0.0
g tag -d v1.1.0 >/dev/null # comme un clone qui ne connaît pas encore la nouvelle release

./install.sh --update
expected='new script: --here --update continue=1'
got=$(cat ran)
if [[ ${got} != "${expected}" ]]; then
    echo "FAIL: expected '${expected}', got '${got}'" >&2
    exit 1
fi
[[ $(git describe --tags) == v1.1.0 ]] || { echo "FAIL: not on v1.1.0" >&2; exit 1; }
echo "PASS: the installation script of the new release took over (${got})"
