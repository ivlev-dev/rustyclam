#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 2 ]; then
  echo "usage: $0 <x86_64|aarch64> <dest_dir>" >&2
  exit 1
fi

ARCH="$1"
DEST="$2"
VERSION="${CLAMAV_VERSION:-1.5.5}"

if [ -f "$DEST/usr/local/lib/libclamav.so" ] && [ -f "$DEST/usr/local/include/clamav.h" ]; then
  echo "ClamAV SDK already prepared in $DEST"
  exit 0
fi

case "$ARCH" in
  x86_64|aarch64) ;;
  *)
    echo "unsupported architecture: $ARCH" >&2
    exit 1
    ;;
esac

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$DEST"

URL="https://github.com/Cisco-Talos/clamav/releases/download/clamav-${VERSION}/clamav-${VERSION}.linux.${ARCH}.deb"
curl -L --fail --retry 3 --retry-delay 2 -o "$TMP/clamav.deb" "$URL"
(
  cd "$TMP"
  ar x clamav.deb
  tar -xzf data.tar.gz -C "$DEST"
)

if [ ! -f "$DEST/usr/local/include/clamav.h" ] || [ ! -f "$DEST/usr/local/lib/libclamav.so" ]; then
  echo "ClamAV SDK extraction failed" >&2
  exit 1
fi
