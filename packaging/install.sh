#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
APP_DIR="${HOME}/.local/share/applications"
ICON_DIR="${HOME}/.local/share/icons/hicolor/scalable/apps"
UNIT_DIR="${HOME}/.config/systemd/user"
AUTOSTART_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/autostart"

echo "Сборка release..."
cargo build --release --manifest-path "${ROOT}/Cargo.toml" \
    -p rustyclam-app -p rustyclam-daemon -p rustyclam-helper

mkdir -p "${BIN_DIR}" "${APP_DIR}" "${ICON_DIR}" "${UNIT_DIR}"
install -m 0755 "${ROOT}/target/release/rustyclam" "${BIN_DIR}/rustyclam"
install -m 0755 "${ROOT}/target/release/rustyclamd" "${BIN_DIR}/rustyclamd"
install -m 0755 "${ROOT}/target/release/rustyclam-helper" "${BIN_DIR}/rustyclam-helper"
install -m 0644 "${ROOT}/assets/icons/rustyclam.svg" "${ICON_DIR}/rustyclam.svg"
install -m 0644 "${ROOT}/packaging/rustyclam.desktop" "${APP_DIR}/rustyclam.desktop"
install -m 0644 "${ROOT}/packaging/rustyclamd.service" "${UNIT_DIR}/rustyclamd.service"
sed -i "s|%h/.local/bin/rustyclamd|${BIN_DIR}/rustyclamd|g" "${UNIT_DIR}/rustyclamd.service"

mkdir -p "${AUTOSTART_DIR}"
cat > "${AUTOSTART_DIR}/rustyclamd.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=RustyClam Daemon
Comment=RustyClam background protection
Exec="${BIN_DIR}/rustyclamd"
Icon=rustyclam
Terminal=false
NoDisplay=true
X-GNOME-Autostart-enabled=true
DESKTOP
chmod 600 "${AUTOSTART_DIR}/rustyclamd.desktop"

if command -v systemctl >/dev/null 2>&1 && systemctl --user status >/dev/null 2>&1; then
    systemctl --user daemon-reload
    systemctl --user enable --now rustyclamd.service
    echo "Демон запущен через systemd (rustyclamd.service), автозапуск включён."
else
    nohup "${BIN_DIR}/rustyclamd" >/dev/null 2>&1 &
    echo "Демон запущен напрямую, автозапуск добавлен в ${AUTOSTART_DIR}."
fi

echo "Установка привилегированного помощника (fanotify, системный скан)..."
SUDO=""
if [ "$(id -u)" -ne 0 ]; then
    if command -v sudo >/dev/null 2>&1 && sudo -n true >/dev/null 2>&1; then
        SUDO="sudo"
    fi
fi
if [ "$(id -u)" -eq 0 ] || [ -n "${SUDO}" ]; then
    ${SUDO} install -m 0755 "${ROOT}/target/release/rustyclam-helper" /usr/local/bin/rustyclam-helper
    ${SUDO} install -d -m 0755 /etc/rustyclam
    if [ ! -f /etc/rustyclam/helper.json ]; then
        ${SUDO} install -m 0600 "${ROOT}/packaging/rustyclam-helper.json.example" /etc/rustyclam/helper.json
    fi
    ${SUDO} install -d -m 0755 /var/lib/rustyclam /var/lib/rustyclam/reports
    ${SUDO} install -d -m 0700 /var/lib/rustyclam/quarantine
    if [ -e /usr/lib/libmspack.so.0 ] && [ ! -e /usr/lib/libclammspack.so.0 ] && [ ! -L /usr/lib/libclammspack.so.0 ]; then
        ${SUDO} ln -s /usr/lib/libmspack.so.0 /usr/lib/libclammspack.so.0
    fi
    ${SUDO} install -m 0644 "${ROOT}/packaging/rustyclam-helper.service" /etc/systemd/system/rustyclam-helper.service
    if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
        ${SUDO} systemctl daemon-reload
        ${SUDO} systemctl enable --now rustyclam-helper.service
        echo "Помощник установлен и запущен (rustyclam-helper.service)."
    else
        echo "Помощник установлен; unit /etc/systemd/system/rustyclam-helper.service будет доступен после запуска systemd."
    fi
else
    cat <<EOF
Для защиты on-access и системного скана установите помощник от root:
  sudo install -m 0755 "${ROOT}/target/release/rustyclam-helper" /usr/local/bin/rustyclam-helper
  sudo install -d -m 0755 /etc/rustyclam
  sudo test -f /etc/rustyclam/helper.json || sudo install -m 0600 "${ROOT}/packaging/rustyclam-helper.json.example" /etc/rustyclam/helper.json
  sudo install -d -m 0755 /var/lib/rustyclam /var/lib/rustyclam/reports
  sudo install -d -m 0700 /var/lib/rustyclam/quarantine
  if [ -e /usr/lib/libmspack.so.0 ] && [ ! -e /usr/lib/libclammspack.so.0 ] && [ ! -L /usr/lib/libclammspack.so.0 ]; then
    sudo ln -s /usr/lib/libmspack.so.0 /usr/lib/libclammspack.so.0
  fi
  sudo install -D -m 0644 "${ROOT}/packaging/rustyclam-helper.service" /etc/systemd/system/rustyclam-helper.service
  sudo systemctl daemon-reload && sudo systemctl enable --now rustyclam-helper.service
EOF
fi

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${APP_DIR}" >/dev/null 2>&1 || true
fi
echo "Готово: запускайте 'rustyclam' или найдите RustyClam в меню приложений."
