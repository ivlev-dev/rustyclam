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
rm -f "${UNIT_DIR}/rustyclamd.service" "${UNIT_DIR}/default.target.wants/rustyclamd.service"
rm -f "${AUTOSTART_DIR}/rustyclamd.desktop"
rm -f "${BIN_DIR}/rustyclam" "${BIN_DIR}/rustyclamd" "${BIN_DIR}/rustyclam-helper"
rm -f "${APP_DIR}/rustyclam.desktop" "${ICON_DIR}/rustyclam.svg"

SUDO=""
if [ "$(id -u)" -ne 0 ]; then
    if command -v sudo >/dev/null 2>&1 && sudo -n true >/dev/null 2>&1; then
        SUDO="sudo"
    fi
fi

if [ "$(id -u)" -eq 0 ] || [ -n "${SUDO}" ]; then
    if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
        ${SUDO} systemctl disable --now rustyclam-helper.service >/dev/null 2>&1 || true
    fi
    ${SUDO} rm -f /etc/systemd/system/rustyclam-helper.service /usr/local/bin/rustyclam-helper
    if [ -L /usr/lib/libclammspack.so.0 ]; then
        link_target="$(readlink /usr/lib/libclammspack.so.0 || true)"
        if [ "$link_target" = "/usr/lib/libmspack.so.0" ] || [ "$link_target" = "libmspack.so.0" ]; then
            ${SUDO} rm -f /usr/lib/libclammspack.so.0
        fi
    fi
    if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
        ${SUDO} systemctl daemon-reload || true
    fi
    echo "Системные компоненты помощника и symlink libclammspack удалены."
else
    echo "Нет root/sudo: удалите вручную (если устанавливали) /etc/systemd/system/rustyclam-helper.service, /usr/local/bin/rustyclam-helper и symlink /usr/lib/libclammspack.so.0."
fi

echo "RustyClam удалён. Данные пользователя (~/.local/share/rustyclam, ~/.config/rustyclam), /var/lib/rustyclam (quarantine, reports) и конфиг /etc/rustyclam/helper.json сохранены; удалите их вручную при необходимости."
