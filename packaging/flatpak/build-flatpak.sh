#!/usr/bin/env bash
set -euo pipefail

usage() {
    echo "Usage: $0 <staging_dir> <output_dir> <version> <arch> <variant>" >&2
    exit 1
}

die() {
    echo "build-flatpak: $*" >&2
    exit 1
}

[ "$#" -eq 5 ] || usage

STAGING_DIR="$1"
OUTPUT_DIR="$2"
VERSION="$3"
ARCH="$4"
VARIANT="$5"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_ID="org.rustyclam.RustyClam"
RUNTIME_VERSION="24.08"
RUNTIME_REF="org.freedesktop.Platform//${RUNTIME_VERSION}"
SDK_REF="org.freedesktop.Sdk//${RUNTIME_VERSION}"
FLATHUB_URL="https://flathub.org/repo/flathub.flatpakrepo"

[ -d "$STAGING_DIR" ] || die "staging directory not found: $STAGING_DIR"
[[ "$VERSION" =~ ^[0-9A-Za-z._+~-]+$ ]] || die "invalid version: $VERSION"
[[ "$VARIANT" =~ ^[0-9A-Za-z._+~-]+$ ]] || die "invalid variant: $VARIANT"

case "$ARCH" in
    amd64)
        HOST_ARCH="x86_64"
        FLATPAK_ARCH="x86_64"
        ;;
    arm64)
        HOST_ARCH="aarch64"
        FLATPAK_ARCH="aarch64"
        ;;
    *)
        die "unsupported architecture: $ARCH (expected amd64 or arm64)"
        ;;
esac

[ "$(uname -m)" = "$HOST_ARCH" ] || die "host architecture $(uname -m) does not match requested $ARCH"

for required in \
    bin/rustyclam \
    bin/rustyclamd \
    bin/rustyclam-helper \
    lib/rustyclam \
    lib/rustyclam/freshclam \
    lib/rustyclam/certs/clamav.crt \
    share/applications/rustyclam.desktop \
    share/icons/hicolor/scalable/apps/rustyclam.svg \
    share/rustyclam/helper.json.example \
    share/licenses/rustyclam/LICENSE \
    share/licenses/rustyclam/LICENSE-PROTOCOL \
    share/licenses/rustyclam/LICENSE-APP \
    share/licenses/rustyclam/OFL.txt \
    share/doc/rustyclam/README.md; do
    [ -e "$STAGING_DIR/$required" ] || die "missing staging entry: $required"
done

command -v flatpak >/dev/null 2>&1 || die "flatpak is required"
command -v flatpak-builder >/dev/null 2>&1 || die "flatpak-builder is required"
[ -f "$SCRIPT_DIR/rustyclam.png" ] || die "missing packaged icon: $SCRIPT_DIR/rustyclam.png"

STAGING_DIR="$(cd "$STAGING_DIR" && pwd)"
mkdir -p "$OUTPUT_DIR"
OUTPUT_DIR="$(cd "$OUTPUT_DIR" && pwd)"

ensure_system_ref() {
    local ref="$1"
    if [ "$(id -u)" -eq 0 ]; then
        flatpak remote-add --system --if-not-exists flathub "$FLATHUB_URL"
        flatpak install --system --noninteractive --assumeyes flathub "$ref"
    elif command -v sudo >/dev/null 2>&1 && sudo -n true >/dev/null 2>&1; then
        sudo -n flatpak remote-add --system --if-not-exists flathub "$FLATHUB_URL"
        sudo -n flatpak install --system --noninteractive --assumeyes flathub "$ref"
    else
        return 1
    fi
}

ensure_user_ref() {
    local ref="$1"
    flatpak remote-add --user --if-not-exists flathub "$FLATHUB_URL"
    flatpak install --user --noninteractive --assumeyes flathub "$ref"
}

ensure_ref() {
    local ref="$1"
    if flatpak info --system "$ref" >/dev/null 2>&1 || flatpak info --user "$ref" >/dev/null 2>&1; then
        return 0
    fi
    ensure_system_ref "$ref" || ensure_user_ref "$ref"
}

ensure_ref "$RUNTIME_REF"
ensure_ref "$SDK_REF"

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/rustyclam-flatpak.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT

mkdir -p "$WORK_DIR/source" "$WORK_DIR/repo" "$WORK_DIR/state" "$WORK_DIR/build"
cp -a "$STAGING_DIR/." "$WORK_DIR/source/"
cp "$SCRIPT_DIR/rustyclam.png" "$WORK_DIR/source/rustyclam-icon.png"

cat > "$WORK_DIR/manifest.yaml" <<EOF
app-id: ${APP_ID}
runtime: org.freedesktop.Platform
runtime-version: '${RUNTIME_VERSION}'
sdk: org.freedesktop.Sdk
command: rustyclam
default-branch: stable
finish-args:
  - --socket=wayland
  - --device=dri
  - --filesystem=host
  - --share=ipc
  - --share=network
  - --talk-name=org.freedesktop.Notifications
  - --socket=session-bus
modules:
  - name: rustyclam
    buildsystem: simple
    build-commands:
      - install -d /app/bin /app/lib/rustyclam /app/share
      - cp -a bin/. /app/bin/
      - cp -a lib/rustyclam/. /app/lib/rustyclam/
      - cp -a share/. /app/share/
      - install -Dm644 share/applications/rustyclam.desktop /app/share/applications/${APP_ID}.desktop
      - rm -f /app/share/applications/rustyclam.desktop
      - sed -i 's/^Exec=.*/Exec=rustyclam/' /app/share/applications/${APP_ID}.desktop
      - sed -i 's/^Icon=.*/Icon=${APP_ID}/' /app/share/applications/${APP_ID}.desktop
      - install -Dm644 rustyclam-icon.png /app/share/icons/hicolor/256x256/apps/${APP_ID}.png
    sources:
      - type: dir
        path: source
EOF

BUILDER_ARGS=(
    --force-clean
    --disable-rofiles-fuse
    --default-branch=stable
    --arch="$FLATPAK_ARCH"
    --repo="$WORK_DIR/repo"
    --state-dir="$WORK_DIR/state"
)

if flatpak info --user "$RUNTIME_REF" >/dev/null 2>&1 && ! flatpak info --system "$RUNTIME_REF" >/dev/null 2>&1; then
    BUILDER_ARGS+=(--user)
fi

flatpak-builder "${BUILDER_ARGS[@]}" "$WORK_DIR/build" "$WORK_DIR/manifest.yaml"

OUTPUT_FILE="$OUTPUT_DIR/rustyclam-${VERSION}-${ARCH}_${VARIANT}.flatpak"
rm -f "$OUTPUT_FILE"
flatpak build-bundle --arch="$FLATPAK_ARCH" "$WORK_DIR/repo" "$OUTPUT_FILE" "$APP_ID" stable

[ -s "$OUTPUT_FILE" ] || die "failed to create $OUTPUT_FILE"
echo "$OUTPUT_FILE"
