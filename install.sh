#!/usr/bin/env bash
# Controller Desktop Switcher — installateur (Omarchy / Arch Linux).
# Compile, installe dans ~/.local/bin, installe et démarre le service utilisateur.
# Pour mettre à jour : git pull && ./install.sh
set -euo pipefail
cd "$(dirname "$0")"

say() { printf '\033[1m==> %s\033[0m\n' "$*"; }
fail() { printf '\033[31mError: %s\033[0m\n' "$*" >&2; exit 1; }

[[ ${EUID} -eq 0 ]] && fail "run this as your normal user, not with sudo."
command -v cargo >/dev/null || fail "Rust is missing. Install it with: sudo pacman -S --needed rust"
command -v systemctl >/dev/null || fail "systemd is required."

BIN_DIR="${HOME}/.local/bin"
UNIT_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/systemd/user"
UNIT="${UNIT_DIR}/cds-daemon.service"

say "Building (this takes a minute the first time)..."
cargo build --release --locked --quiet

say "Installing cds, cds-daemon and cds-probe to ${BIN_DIR}"
install -Dm755 target/release/cds "${BIN_DIR}/cds"
install -Dm755 target/release/cds-daemon "${BIN_DIR}/cds-daemon"
install -Dm755 target/release/cds-probe "${BIN_DIR}/cds-probe"

# Le service suit la session graphique quand elle existe (Omarchy / uwsm) ; sinon il démarre avec la session utilisateur.
mkdir -p "${UNIT_DIR}"
if systemctl --user is-active --quiet graphical-session.target; then
    install -m644 packaging/cds-daemon.service "${UNIT}"
else
    sed -e '/^PartOf=/d' -e '/^After=/d' -e 's/^WantedBy=.*/WantedBy=default.target/' \
        packaging/cds-daemon.service > "${UNIT}"
fi

say "Starting the service"
systemctl --user daemon-reload
systemctl --user enable cds-daemon.service >/dev/null 2>&1
systemctl --user restart cds-daemon.service
sleep 1

if ! systemctl --user is-active --quiet cds-daemon.service; then
    journalctl --user -u cds-daemon -n 20 --no-pager || true
    fail "the service did not start (see the log above)."
fi

say "Done: the service is running and starts automatically with your session."
echo
"${BIN_DIR}/cds-daemon" check || true
echo
case ":${PATH}:" in
    *":${BIN_DIR}:"*) ;;
    *) echo "Note: ${BIN_DIR} is not in your PATH; use the full path to run cds-daemon / cds-probe." ;;
esac
cat <<'EOF'
Default shortcuts:
  double click R3      next workspace (same screen)
  double click L3      previous workspace
  Share (Xbox Series)  last workspace
  hold View + Menu 3s  turn all shortcuts off / on

Open the interface:  cds
Live log:   journalctl --user -u cds-daemon -f
Stop now:   systemctl --user stop cds-daemon
Uninstall:  ./uninstall.sh
EOF
