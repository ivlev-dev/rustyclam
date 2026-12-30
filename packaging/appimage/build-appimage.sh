#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: build-appimage.sh <staging_dir> <output_dir> <version> <arch> <variant> [appimagetool]

Build an AppImage from a prepared Linux staging bundle.

Arguments:
  staging_dir  Directory containing bin/, lib/rustyclam/, share/, lib/systemd/
  output_dir   Directory for the resulting AppImage (created if missing)
  version      Upstream version, e.g. 0.1.0
  arch         amd64/x86_64 or arm64/aarch64
  variant      Suffix for the output file: v1, v2, v3, v4 or arm64
  appimagetool Optional path to a local appimagetool executable. When omitted,
               the tool is downloaded for the target architecture; cross-arch
               builds fall back to the type2-runtime and mksquashfs.

Output:
  <output_dir>/RustyClam-<version>-<arch>_<variant>.AppImage

Environment:
  APPIMAGETOOL  Default for the optional appimagetool argument
  TMPDIR        Temporary directory root
EOF
}

die() {
  printf 'build-appimage.sh: %s\n' "$*" >&2
  exit 1
}

normalize_arch() {
  case "$1" in
    amd64|x86_64) printf '%s\n' x86_64 ;;
    arm64|aarch64) printf '%s\n' aarch64 ;;
    *) die "unsupported arch: $1 (expected amd64/x86_64 or arm64/aarch64)" ;;
  esac
}

validate_variant() {
  case "$1" in
    v1|v2|v3|v4|arm64) ;;
    *) die "unsupported variant: $1 (expected v1, v2, v3, v4 or arm64)" ;;
  esac
}

require_staging() {
  local dir="$1"
  local rel
  [[ -d "$dir" ]] || die "staging directory does not exist: $dir"
  for rel in \
    bin/rustyclam \
    bin/rustyclamd \
    bin/rustyclam-helper \
    lib/rustyclam \
    lib/rustyclam/freshclam \
    lib/rustyclam/certs/clamav.crt \
    share/applications/rustyclam.desktop \
    share/icons/hicolor/scalable/apps/rustyclam.svg \
    lib/systemd/user/rustyclamd.service \
    lib/systemd/system/rustyclam-helper.service \
    share/rustyclam/helper.json.example \
    share/licenses/rustyclam/LICENSE \
    share/licenses/rustyclam/LICENSE-PROTOCOL \
    share/licenses/rustyclam/LICENSE-APP \
    share/licenses/rustyclam/OFL.txt \
    share/doc/rustyclam/README.md; do
    [[ -e "$dir/$rel" ]] || die "staging is missing required path: $rel"
  done
  compgen -G "$dir/lib/rustyclam/libclamav.so*" >/dev/null || die "staging is missing libclamav.so*"
  compgen -G "$dir/lib/rustyclam/libfreshclam.so*" >/dev/null || die "staging is missing libfreshclam.so*"
}

download() {
  local url="$1"
  local dest="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --retry 3 --connect-timeout 20 -o "$dest" "$url"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -O "$dest" "$url"
  else
    die "curl or wget is required to download AppImage tooling"
  fi
}

prepare_icon() {
  local svg="$1"
  local appdir="$2"
  if command -v rsvg-convert >/dev/null 2>&1; then
    if rsvg-convert -w 256 -h 256 "$svg" -o "$appdir/rustyclam.png" 2>/dev/null && [[ -s "$appdir/rustyclam.png" ]]; then
      printf '%s\n' rustyclam.png
      return 0
    fi
    rm -f "$appdir/rustyclam.png"
  fi
  if command -v convert >/dev/null 2>&1; then
    if convert -background none -resize 256x256 "$svg" "$appdir/rustyclam.png" 2>/dev/null && [[ -s "$appdir/rustyclam.png" ]]; then
      printf '%s\n' rustyclam.png
      return 0
    fi
    rm -f "$appdir/rustyclam.png"
  fi
  cp "$svg" "$appdir/rustyclam.svg"
  printf '%s\n' rustyclam.svg
}

build_with_appimagetool() {
  local tool="$1"
  local appdir="$2"
  local outfile="$3"
  local arch="$4"
  local work="$5"
  local local_tool="$tool"

  if [[ -z "$local_tool" ]]; then
    local_tool="$work/appimagetool-${arch}.AppImage"
    download "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${arch}.AppImage" "$local_tool"
  else
    [[ -x "$local_tool" ]] || die "appimagetool is not executable: $local_tool"
  fi
  chmod 0755 "$local_tool" 2>/dev/null || true

  APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$arch" "$local_tool" --no-appstream "$appdir" "$outfile" \
    >"$work/appimagetool.log" 2>&1
}

build_with_runtime() {
  local appdir="$1"
  local outfile="$2"
  local arch="$3"
  local work="$4"
  local runtime="$work/runtime-${arch}"
  local payload="$work/payload.squashfs"

  command -v mksquashfs >/dev/null 2>&1 || die "mksquashfs is required for the AppImage runtime fallback"
  download "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-${arch}" "$runtime"
  mksquashfs "$appdir" "$payload" -noappend -comp zstd -all-root -quiet >/dev/null
  cat "$runtime" "$payload" > "$outfile"
}

main() {
  if [[ $# -lt 5 || $# -gt 6 ]]; then
    usage >&2
    exit 1
  fi

  local staging_arg="$1"
  local output_arg="$2"
  local version="$3"
  local arch_arg="$4"
  local variant="$5"
  local tool_override="${6:-${APPIMAGETOOL:-}}"

  [[ -n "$version" ]] || die "version must not be empty"
  [[ "$version" != */* && "$version" != *" "* ]] || die "invalid version: $version"
  validate_variant "$variant"

  require_staging "$staging_arg"

  local staging output arch host_arch
  staging="$(cd "$staging_arg" && pwd)"
  mkdir -p "$output_arg"
  output="$(cd "$output_arg" && pwd)"
  arch="$(normalize_arch "$arch_arg")"
  host_arch="$(uname -m)"

  local appdir icon_name outfile
  WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/rustyclam-appimage.XXXXXX")"
  trap 'rm -rf "${WORK_DIR:-}"' EXIT
  appdir="$WORK_DIR/AppDir"

  install -d -m 0755 \
    "$appdir/usr/bin" \
    "$appdir/usr/lib/rustyclam" \
    "$appdir/usr/share/applications" \
    "$appdir/usr/share/icons/hicolor/scalable/apps" \
    "$appdir/usr/share/rustyclam" \
    "$appdir/usr/share/licenses/rustyclam" \
    "$appdir/usr/share/doc/rustyclam"

  install -m 0755 "$staging/bin/rustyclam" "$appdir/usr/bin/rustyclam"
  install -m 0755 "$staging/bin/rustyclamd" "$appdir/usr/bin/rustyclamd"
  install -m 0755 "$staging/bin/rustyclam-helper" "$appdir/usr/bin/rustyclam-helper"

  cp -a "$staging/lib/rustyclam/." "$appdir/usr/lib/rustyclam/"
  find "$appdir/usr/lib/rustyclam" -type d -exec chmod 0755 {} +
  chmod 0755 "$appdir/usr/lib/rustyclam/freshclam"
  chmod 0644 "$appdir/usr/lib/rustyclam/certs/clamav.crt"

  install -m 0644 "$staging/share/applications/rustyclam.desktop" \
    "$appdir/usr/share/applications/rustyclam.desktop"
  install -m 0644 "$staging/share/applications/rustyclam.desktop" \
    "$appdir/rustyclam.desktop"
  install -m 0644 "$staging/share/icons/hicolor/scalable/apps/rustyclam.svg" \
    "$appdir/usr/share/icons/hicolor/scalable/apps/rustyclam.svg"
  icon_name="$(prepare_icon "$staging/share/icons/hicolor/scalable/apps/rustyclam.svg" "$appdir")"
  ln -sf "$icon_name" "$appdir/.DirIcon"

  install -m 0644 "$staging/share/rustyclam/helper.json.example" \
    "$appdir/usr/share/rustyclam/helper.json.example"
  cp -a "$staging/share/licenses/rustyclam/." "$appdir/usr/share/licenses/rustyclam/"
  find "$appdir/usr/share/licenses/rustyclam" -type d -exec chmod 0755 {} +
  find "$appdir/usr/share/licenses/rustyclam" -type f -exec chmod 0644 {} +
  install -m 0644 "$staging/share/doc/rustyclam/README.md" \
    "$appdir/usr/share/doc/rustyclam/README.md"

  cat > "$appdir/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export APPDIR="${APPDIR:-$HERE}"
export PATH="$APPDIR/usr/bin:${PATH:-/usr/bin:/bin}"
export LD_LIBRARY_PATH="$APPDIR/usr/lib/rustyclam${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$APPDIR/usr/bin/rustyclam" "$@"
EOF
  chmod 0755 "$appdir/AppRun"

  outfile="$output/RustyClam-${version}-${arch}_${variant}.AppImage"
  rm -f "$outfile"

  if [[ "$host_arch" != "$arch" ]]; then
    build_with_runtime "$appdir" "$outfile" "$arch" "$WORK_DIR"
  else
    if ! build_with_appimagetool "$tool_override" "$appdir" "$outfile" "$arch" "$WORK_DIR"; then
      printf 'build-appimage.sh: appimagetool failed, falling back to type2 runtime\n' >&2
      rm -f "$outfile"
      build_with_runtime "$appdir" "$outfile" "$arch" "$WORK_DIR"
    fi
  fi

  [[ -s "$outfile" ]] || die "AppImage was not produced: $outfile"
  chmod 0755 "$outfile"
  printf '%s\n' "$outfile"
}

main "$@"
