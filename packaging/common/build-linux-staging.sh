#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 5 ]; then
  echo "usage: $0 <variant: v1|v2|v3|v4|arm64> <arch: x86_64|aarch64> <staging_dir> <version> <clamav_sdk_dir>" >&2
  exit 1
fi

VARIANT="$1"
ARCH="$2"
STAGING="$3"
VERSION="$4"
SDK="$5"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

CPU=""
case "$VARIANT" in
  v1) CPU="x86-64" ;;
  v2) CPU="x86-64-v2" ;;
  v3) CPU="x86-64-v3" ;;
  v4) CPU="x86-64-v4" ;;
  arm64)
    if [ "$ARCH" != "aarch64" ]; then
      echo "variant arm64 requires arch aarch64" >&2
      exit 1
    fi
    ;;
  *)
    echo "unknown variant: $VARIANT" >&2
    exit 1
    ;;
esac

if [ "$ARCH" = "x86_64" ] && [ -z "$CPU" ]; then
  echo "x86_64 requires variant v1..v4" >&2
  exit 1
fi

export CLAMAV_LIB_DIR="$SDK/usr/local/lib"
export CLAMAV_INCLUDE_DIR="$SDK/usr/local/include"
export CARGO_PROFILE_RELEASE_LTO="${CARGO_PROFILE_RELEASE_LTO:-thin}"
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS="${CARGO_PROFILE_RELEASE_CODEGEN_UNITS:-1}"

RPATH_FLAG='-C link-arg=-Wl,--disable-new-dtags,-rpath,$ORIGIN/../lib/rustyclam'
if [ "$ARCH" = "x86_64" ]; then
  TARGET="x86_64-unknown-linux-gnu"
  TARGET_FLAGS_VAR="CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS"
else
  TARGET="aarch64-unknown-linux-gnu"
  TARGET_FLAGS_VAR="CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS"
fi
if [ -n "$CPU" ]; then
  TARGET_FLAGS="-C target-cpu=${CPU} ${RPATH_FLAG}"
else
  TARGET_FLAGS="${RPATH_FLAG}"
fi
unset RUSTFLAGS
export "$TARGET_FLAGS_VAR=$TARGET_FLAGS"

cargo build --release --locked --target "$TARGET" -p rustyclam-app -p rustyclam-daemon -p rustyclam-helper
BIN_DIR="target/${TARGET}/release"

rm -rf "$STAGING"
mkdir -p \
  "$STAGING/bin" \
  "$STAGING/lib/rustyclam" \
  "$STAGING/share/applications" \
  "$STAGING/share/icons/hicolor/scalable/apps" \
  "$STAGING/lib/systemd/user" \
  "$STAGING/lib/systemd/system" \
  "$STAGING/share/rustyclam" \
  "$STAGING/share/licenses/rustyclam" \
  "$STAGING/share/doc/rustyclam"

install -m 0755 "$BIN_DIR/rustyclam" "$STAGING/bin/rustyclam"
install -m 0755 "$BIN_DIR/rustyclamd" "$STAGING/bin/rustyclamd"
install -m 0755 "$BIN_DIR/rustyclam-helper" "$STAGING/bin/rustyclam-helper"

cp -a "$SDK/usr/local/lib/"*.so* "$STAGING/lib/rustyclam/"
install -m 0755 "$SDK/usr/local/bin/freshclam" "$STAGING/lib/rustyclam/freshclam"
cp -a "$SDK/usr/local/etc/certs" "$STAGING/lib/rustyclam/certs"

install -m 0644 packaging/rustyclam.desktop "$STAGING/share/applications/rustyclam.desktop"
install -m 0644 assets/icons/rustyclam.svg "$STAGING/share/icons/hicolor/scalable/apps/rustyclam.svg"

install -m 0644 packaging/rustyclamd.service "$STAGING/lib/systemd/user/rustyclamd.service"
sed -i 's|%h/.local/bin/rustyclamd|/usr/bin/rustyclamd|g' "$STAGING/lib/systemd/user/rustyclamd.service"
install -m 0644 packaging/rustyclam-helper.service "$STAGING/lib/systemd/system/rustyclam-helper.service"
sed -i 's|/usr/local/bin/rustyclam-helper|/usr/bin/rustyclam-helper|g' "$STAGING/lib/systemd/system/rustyclam-helper.service"

install -m 0644 packaging/rustyclam-helper.json.example "$STAGING/share/rustyclam/helper.json.example"

install -m 0644 LICENSE "$STAGING/share/licenses/rustyclam/LICENSE"
install -m 0644 crates/protocol/LICENSE "$STAGING/share/licenses/rustyclam/LICENSE-PROTOCOL"
install -m 0644 crates/app/LICENSE-APACHE "$STAGING/share/licenses/rustyclam/LICENSE-APP"
install -m 0644 crates/app/assets/fonts/OFL.txt "$STAGING/share/licenses/rustyclam/OFL.txt"
install -m 0644 README.md "$STAGING/share/doc/rustyclam/README.md"

cat > "$STAGING/metadata.env" <<EOF
VERSION=${VERSION}
ARCH=${ARCH}
VARIANT=${VARIANT}
EOF
