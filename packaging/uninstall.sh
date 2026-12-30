#!/usr/bin/env bash
set -euo pipefail

BIN_DIR="${HOME}/.local/bin"
APP_DIR="${HOME}/.local/share/applications"
ICON_DIR="${HOME}/.local/share/icons/hicolor/scalable/apps"
UNIT_DIR="${HOME}/.config/systemd/user"
AUTOSTART_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/autostart"

if command -v systemctl >/dev/null 2>&1 && systemctl --user status >/dev/null 2>&1; then
    systemctl --user disable --now rustyclamd.service || true
fi
rm -f "${UNIT_DIR}/rustyclamd.service" "${AUTOSTART_DIR}/rustyclamd.desktop"
rm -f "${BIN_DIR}/rustyclam" "${BIN_DIR}/rustyclamd" "${BIN_DIR}/rustyclam-helper"
rm -f "${APP_DIR}/rustyclam.desktop" "${ICON_DIR}/rustyclam.svg"

if [ "$(id -u)" -eq 0 ]; then
    systemctl disable --now rustyclam-helper.service || true
    rm -f /etc/systemd/system/rustyclam-helper.service /usr/local/bin/rustyclam-helper
    systemctl daemon-reload || true
fi
echo "RustyClam удалён (данные пользователя в ~/.local/share/rustyclam и ~/.config/rustyclam сохранены)."
