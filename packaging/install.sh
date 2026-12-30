#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
APP_DIR="${HOME}/.local/share/applications"
ICON_DIR="${HOME}/.local/share/icons/hicolor/scalable/apps"
UNIT_DIR="${HOME}/.config/systemd/user"

echo "Сборка release..."
cargo build --release --manifest-path "${ROOT}/Cargo.toml" -p rustyclam-app -p rustyclam-daemon

mkdir -p "${BIN_DIR}" "${APP_DIR}" "${ICON_DIR}" "${UNIT_DIR}"
install -m 0755 "${ROOT}/target/release/rustyclam" "${BIN_DIR}/rustyclam"
if [ -f "${ROOT}/target/release/rustyclamd" ]; then
    install -m 0755 "${ROOT}/target/release/rustyclamd" "${BIN_DIR}/rustyclamd"
fi
install -m 0644 "${ROOT}/assets/icons/rustyclam.svg" "${ICON_DIR}/rustyclam.svg"
install -m 0644 "${ROOT}/packaging/rustyclam.desktop" "${APP_DIR}/rustyclam.desktop"
install -m 0644 "${ROOT}/packaging/rustyclamd.service" "${UNIT_DIR}/rustyclamd.service"
sed -i "s|%h/.local/bin/rustyclamd|${BIN_DIR}/rustyclamd|g" "${UNIT_DIR}/rustyclamd.service"

if command -v systemctl >/dev/null 2>&1 && systemctl --user status >/dev/null 2>&1; then
    systemctl --user daemon-reload
    systemctl --user enable --now rustyclamd.service
    echo "Демон запущен через systemd (rustyclamd.service)."
else
    "${BIN_DIR}/rustyclamd" >/dev/null 2>&1 &
    echo "systemd недоступен — демон запущен напрямую. Автозапуск включится при первом запуске окна."
fi

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${APP_DIR}" >/dev/null 2>&1 || true
fi
echo "Готово: запускайте 'rustyclam' или найдите RustyClam в меню приложений."
