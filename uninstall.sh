#!/usr/bin/env bash
# Controller Desktop Switcher — désinstallation. La configuration est conservée.
set -euo pipefail

say() { printf '\033[1m==> %s\033[0m\n' "$*"; }

BIN_DIR="${HOME}/.local/bin"
UNIT="${XDG_CONFIG_HOME:-${HOME}/.config}/systemd/user/cds-daemon.service"
CONFIG_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/controller-desktop-switcher"

say "Stopping the service"
systemctl --user disable --now cds-daemon.service >/dev/null 2>&1 || true

say "Removing files"
rm -f "${UNIT}" "${BIN_DIR}/cds" "${BIN_DIR}/cds-daemon" "${BIN_DIR}/cds-probe"
systemctl --user daemon-reload || true

say "Done."
if [[ -d "${CONFIG_DIR}" ]]; then
    echo "Your configuration was kept in ${CONFIG_DIR} (delete it by hand if you want)."
fi
