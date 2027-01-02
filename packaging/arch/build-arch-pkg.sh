#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: build-arch-pkg.sh <staging_dir> <output_dir> <version> <arch> <variant> [pkgrel]

Build an Arch Linux package (.pkg.tar.zst) from a prepared Linux staging bundle
without rebuilding sources or invoking makepkg.

Arguments:
  staging_dir  Directory containing bin/, lib/rustyclam/, share/, lib/systemd/
  output_dir   Directory for the resulting package (created if missing)
  version      Upstream package version, e.g. 0.1.0
  arch         amd64/x86_64 or arm64/aarch64
  variant      Suffix for the output file: v1, v2, v3, v4 or arm64
  pkgrel       Optional Arch package release (default: 1)

Output:
  <output_dir>/rustyclam-<version>-<arch>_<variant>.pkg.tar.zst

Environment:
  SOURCE_DATE_EPOCH  Reproducible build timestamp
  TMPDIR             Temporary directory root
EOF
}

die() {
  printf 'build-arch-pkg.sh: %s\n' "$*" >&2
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
  local pkgrel="${6:-1}"

  [[ -n "$version" ]] || die "version must not be empty"
  [[ "$version" != */* && "$version" != *" "* ]] || die "invalid version: $version"
  [[ "$pkgrel" =~ ^[0-9]+(\.[0-9]+)?$ ]] || die "invalid pkgrel: $pkgrel"
  validate_variant "$variant"

  command -v bsdtar >/dev/null 2>&1 || die "bsdtar is required"
  command -v gzip >/dev/null 2>&1 || die "gzip is required"
  command -v zstd >/dev/null 2>&1 || die "zstd is required"
  command -v tar >/dev/null 2>&1 || die "tar is required"

  require_staging "$staging_arg"

  local staging output arch script_dir install_file
  staging="$(cd "$staging_arg" && pwd)"
  mkdir -p "$output_arg"
  output="$(cd "$output_arg" && pwd)"
  arch="$(normalize_arch "$arch_arg")"
  script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  install_file="$script_dir/../aur/rustyclam.install"
  [[ -f "$install_file" ]] || die "install scriptlet not found: $install_file"

  local root builddate pkg_size pkg_name pkg_file
  WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/rustyclam-arch.XXXXXX")"
  trap 'rm -rf "${WORK_DIR:-}"' EXIT
  root="$WORK_DIR/pkg"

  install -d -m 0755 \
    "$root/usr/bin" \
    "$root/usr/lib/rustyclam" \
    "$root/usr/share/applications" \
    "$root/usr/share/icons/hicolor/scalable/apps" \
    "$root/usr/lib/systemd/user" \
    "$root/usr/lib/systemd/system" \
    "$root/usr/lib/systemd/user/default.target.wants" \
    "$root/usr/lib/systemd/system/multi-user.target.wants" \
    "$root/etc/rustyclam" \
    "$root/var/lib/rustyclam" \
    "$root/var/lib/rustyclam/reports" \
    "$root/usr/share/rustyclam" \
    "$root/usr/share/licenses/rustyclam" \
    "$root/usr/share/doc/rustyclam"

  install -m 0755 "$staging/bin/rustyclam" "$root/usr/bin/rustyclam"
  install -m 0755 "$staging/bin/rustyclamd" "$root/usr/bin/rustyclamd"
  install -m 0755 "$staging/bin/rustyclam-helper" "$root/usr/bin/rustyclam-helper"

  cp -a "$staging/lib/rustyclam/." "$root/usr/lib/rustyclam/"
  find "$root/usr/lib/rustyclam" -type d -exec chmod 0755 {} +
  chmod 0755 "$root/usr/lib/rustyclam/freshclam"
  chmod 0644 "$root/usr/lib/rustyclam/certs/clamav.crt"

  install -m 0644 "$staging/share/applications/rustyclam.desktop" \
    "$root/usr/share/applications/rustyclam.desktop"
  install -m 0644 "$staging/share/icons/hicolor/scalable/apps/rustyclam.svg" \
    "$root/usr/share/icons/hicolor/scalable/apps/rustyclam.svg"

  install -m 0644 "$staging/lib/systemd/user/rustyclamd.service" \
    "$root/usr/lib/systemd/user/rustyclamd.service"
  sed -i 's|%h/\.local/bin/rustyclamd|/usr/bin/rustyclamd|g' \
    "$root/usr/lib/systemd/user/rustyclamd.service"

  install -m 0644 "$staging/lib/systemd/system/rustyclam-helper.service" \
    "$root/usr/lib/systemd/system/rustyclam-helper.service"
  sed -i 's|/usr/local/bin/rustyclam-helper|/usr/bin/rustyclam-helper|g' \
    "$root/usr/lib/systemd/system/rustyclam-helper.service"

  ln -s ../rustyclamd.service \
    "$root/usr/lib/systemd/user/default.target.wants/rustyclamd.service"
  ln -s ../rustyclam-helper.service \
    "$root/usr/lib/systemd/system/multi-user.target.wants/rustyclam-helper.service"

  install -m 0644 "$staging/share/rustyclam/helper.json.example" \
    "$root/usr/share/rustyclam/helper.json.example"
  install -m 0600 "$staging/share/rustyclam/helper.json.example" \
    "$root/etc/rustyclam/helper.json"

  install -d -m 0700 "$root/var/lib/rustyclam/quarantine"

  ln -s libmspack.so.0 "$root/usr/lib/libclammspack.so.0"

  cp -a "$staging/share/licenses/rustyclam/." "$root/usr/share/licenses/rustyclam/"
  find "$root/usr/share/licenses/rustyclam" -type d -exec chmod 0755 {} +
  find "$root/usr/share/licenses/rustyclam" -type f -exec chmod 0644 {} +
  install -m 0644 "$staging/share/doc/rustyclam/README.md" \
    "$root/usr/share/doc/rustyclam/README.md"

  install -m 0644 "$install_file" "$root/.INSTALL"

  builddate="${SOURCE_DATE_EPOCH:-$(date +%s)}"
  pkg_size="$(find "$root" -type f -printf '%i %s\n' | sort -u -k1,1 | awk '{sum += $2} END {print sum + 0}')"

  cat > "$root/.PKGINFO" <<EOF
# Generated by build-arch-pkg.sh
pkgname = rustyclam
pkgbase = rustyclam
pkgver = ${version}-${pkgrel}
pkgdesc = Antivirus for Linux desktop powered by ClamAV with real-time and on-access protection
url = https://github.com/ivlev-dev/rustyclam
builddate = ${builddate}
packager = ivlev.dev <ai@itegroup.ru>
size = ${pkg_size}
arch = ${arch}
license = GPL-2.0-only
license = Apache-2.0
license = MIT
license = OFL-1.1
backup = etc/rustyclam/helper.json
depend = wayland
depend = libxkbcommon
depend = fontconfig
depend = vulkan-icd-loader
depend = glibc
depend = gcc-libs
depend = libmspack
xdata = pkgtype=pkg
EOF
  chmod 0644 "$root/.PKGINFO"

  cat > "$root/.BUILDINFO" <<EOF
format = 2
pkgname = rustyclam
pkgbase = rustyclam
pkgver = ${version}-${pkgrel}
pkgarch = ${arch}
packager = ivlev.dev <ai@itegroup.ru>
builddate = ${builddate}
buildtool = build-arch-pkg.sh
buildtoolver = 1
EOF
  chmod 0644 "$root/.BUILDINFO"

  find "$root" -exec touch -h -d "@${builddate}" {} +

  (
    cd "$root"
    export LC_COLLATE=C
    shopt -s dotglob globstar nullglob
    printf '%s\0' **/* | LANG=C bsdtar -cnf - --format=mtree \
      --options='!all,use-set,type,uid,gid,mode,time,size,sha256,link' \
      --uid 0 --gid 0 --uname root --gname root \
      --null --files-from - --exclude .MTREE | gzip -c -f -n > .MTREE
    touch -d "@${builddate}" .MTREE
  )

  pkg_name="rustyclam-${version}-${arch}_${variant}.pkg.tar.zst"
  pkg_file="$output/$pkg_name"

  (
    cd "$root"
    export LC_COLLATE=C
    shopt -s dotglob globstar nullglob
    printf '%s\0' **/* | LANG=C bsdtar --no-fflags --no-read-sparse -cnf - \
      --uid 0 --gid 0 --uname root --gname root \
      --null --files-from - | zstd -q -T0 -c > "$pkg_file"
  )
  chmod 0644 "$pkg_file"

  printf '%s\n' "$pkg_file"
}

main "$@"
