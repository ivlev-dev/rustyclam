#!/usr/bin/env bash
set -euo pipefail

usage() {
    echo "Usage: $0 <staging_dir> <output_dir> <version> <arch> <variant>" >&2
    exit 1
}

die() {
    echo "pack-snap: $*" >&2
    exit 1
}

[ "$#" -eq 5 ] || usage

STAGING_DIR="$1"
OUTPUT_DIR="$2"
VERSION="$3"
ARCH="$4"
VARIANT="$5"

SNAP_NAME="rustyclam"

[ -d "$STAGING_DIR" ] || die "staging directory not found: $STAGING_DIR"
[[ "$VERSION" =~ ^[0-9A-Za-z._+~-]+$ ]] || die "invalid version: $VERSION"
[[ "$VARIANT" =~ ^[0-9A-Za-z._+~-]+$ ]] || die "invalid variant: $VARIANT"

case "$ARCH" in
    amd64)
        HOST_ARCH="x86_64"
        SNAP_ARCH="amd64"
        ;;
    arm64)
        HOST_ARCH="aarch64"
        SNAP_ARCH="arm64"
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

command -v mksquashfs >/dev/null 2>&1 || die "mksquashfs is required (install squashfs-tools)"

STAGING_DIR="$(cd "$STAGING_DIR" && pwd)"
mkdir -p "$OUTPUT_DIR"
OUTPUT_DIR="$(cd "$OUTPUT_DIR" && pwd)"

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/rustyclam-snap.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT

PRIME_DIR="$WORK_DIR/prime"
mkdir -p "$PRIME_DIR/bin" "$PRIME_DIR/lib/rustyclam" "$PRIME_DIR/share"
cp -a "$STAGING_DIR/bin/." "$PRIME_DIR/bin/"
cp -a "$STAGING_DIR/lib/rustyclam/." "$PRIME_DIR/lib/rustyclam/"
cp -a "$STAGING_DIR/share/." "$PRIME_DIR/share/"

mkdir -p "$PRIME_DIR/meta/gui"
cp "$STAGING_DIR/share/icons/hicolor/scalable/apps/rustyclam.svg" "$PRIME_DIR/meta/gui/rustyclam.svg"
chmod 0644 "$PRIME_DIR/meta/gui/rustyclam.svg"

cp "$STAGING_DIR/share/applications/rustyclam.desktop" "$PRIME_DIR/meta/gui/rustyclam.desktop"
sed -i 's/^Exec=.*/Exec=rustyclam/' "$PRIME_DIR/meta/gui/rustyclam.desktop"
sed -i 's|^Icon=.*|Icon=${SNAP}/meta/gui/rustyclam.svg|' "$PRIME_DIR/meta/gui/rustyclam.desktop"
chmod 0644 "$PRIME_DIR/meta/gui/rustyclam.desktop"

cat > "$PRIME_DIR/meta/snap.yaml" <<EOF
name: ${SNAP_NAME}
version: '${VERSION}'
summary: Antivirus for Linux desktop powered by ClamAV
description: |
  RustyClam is a desktop antivirus powered by ClamAV with real-time
  protection, quarantine, scheduled scanning and on-access protection.
architectures:
  - ${SNAP_ARCH}
base: core24
confinement: classic
grade: stable
license: GPL-2.0-only
apps:
  rustyclam:
    command: bin/rustyclam
    environment:
      LD_LIBRARY_PATH: \$SNAP/lib/rustyclam
EOF
chmod 0644 "$PRIME_DIR/meta/snap.yaml"

OUTPUT_FILE="$OUTPUT_DIR/${SNAP_NAME}_${VERSION}_${ARCH}_${VARIANT}.snap"
rm -f "$OUTPUT_FILE"
mksquashfs "$PRIME_DIR" "$OUTPUT_FILE" \
    -noappend \
    -comp xz \
    -no-fragments \
    -no-xattrs \
    -all-root \
    -no-progress \
    -quiet

[ -s "$OUTPUT_FILE" ] || die "failed to create $OUTPUT_FILE"

if command -v unsquashfs >/dev/null 2>&1; then
    unsquashfs -cat "$OUTPUT_FILE" meta/snap.yaml >/dev/null
    unsquashfs -cat "$OUTPUT_FILE" meta/gui/rustyclam.desktop >/dev/null
    unsquashfs -cat "$OUTPUT_FILE" meta/gui/rustyclam.svg >/dev/null
    unsquashfs -cat "$OUTPUT_FILE" bin/rustyclam-helper >/dev/null
    unsquashfs -cat "$OUTPUT_FILE" lib/rustyclam/freshclam >/dev/null
    unsquashfs -cat "$OUTPUT_FILE" share/rustyclam/helper.json.example >/dev/null
fi

echo "$OUTPUT_FILE"
