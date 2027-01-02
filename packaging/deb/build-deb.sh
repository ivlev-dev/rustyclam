#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: build-deb.sh <staging_dir> <output_dir> <version> <arch> <variant> [revision]

Build a Debian package from a prepared Linux staging bundle.

Arguments:
  staging_dir  Directory containing bin/, lib/rustyclam/, share/, lib/systemd/
  output_dir   Directory for the resulting .deb (created if missing)
  version      Upstream package version, e.g. 0.1.0
  arch         amd64/x86_64 or arm64/aarch64
  variant      Suffix for the output file: v1, v2, v3, v4 or arm64
  revision     Optional Debian revision (default: 1)

Output:
  <output_dir>/rustyclam_<version>[_ubuntu|_debian]_<deb_arch>_<variant>.deb

Environment:
  TMPDIR       Temporary directory root
EOF
}

die() {
  printf 'build-deb.sh: %s\n' "$*" >&2
  exit 1
}

normalize_arch() {
  case "$1" in
    amd64|x86_64) printf '%s\n' amd64 ;;
    arm64|aarch64) printf '%s\n' arm64 ;;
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
  local revision="${6:-1}"

  [[ -n "$version" ]] || die "version must not be empty"
  [[ "$version" != */* && "$version" != *" "* ]] || die "invalid version: $version"
  [[ "$revision" =~ ^[0-9A-Za-z.+~-]+$ ]] || die "invalid revision: $revision"
  validate_variant "$variant"

  command -v dpkg-deb >/dev/null 2>&1 || die "dpkg-deb is required"
  command -v md5sum >/dev/null 2>&1 || die "md5sum is required"

  require_staging "$staging_arg"

  local staging deb_arch output
  staging="$(cd "$staging_arg" && pwd)"
  mkdir -p "$output_arg"
  output="$(cd "$output_arg" && pwd)"
  deb_arch="$(normalize_arch "$arch_arg")"

  local root pkg_name output_file installed_size
  WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/rustyclam-deb.XXXXXX")"
  trap 'rm -rf "${WORK_DIR:-}"' EXIT
  root="$WORK_DIR/root"

  install -d -m 0755 \
    "$root/DEBIAN" \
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
    "$root/usr/share/doc/rustyclam"
  install -d -m 0700 "$root/var/lib/rustyclam/quarantine"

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

  cp -a "$staging/share/licenses/rustyclam/." "$root/usr/share/doc/rustyclam/"
  install -m 0644 "$staging/share/doc/rustyclam/README.md" \
    "$root/usr/share/doc/rustyclam/README.md"
  find "$root/usr/share/doc/rustyclam" -type d -exec chmod 0755 {} +
  find "$root/usr/share/doc/rustyclam" -type f -exec chmod 0644 {} +

  installed_size="$(du -sk "$root/usr" | cut -f1)"

  local distro_tag=""
  case "${revision,,}" in
    *ubuntu*) distro_tag="ubuntu" ;;
    *debian*) distro_tag="debian" ;;
  esac
  if [[ -n "$distro_tag" ]]; then
    pkg_name="rustyclam_${version}_${distro_tag}_${deb_arch}_${variant}.deb"
  else
    pkg_name="rustyclam_${version}_${deb_arch}_${variant}.deb"
  fi

  cat > "$root/DEBIAN/control" <<EOF
Package: rustyclam
Version: ${version}-${revision}
Architecture: ${deb_arch}
Maintainer: ivlev.dev <ai@itegroup.ru>
Installed-Size: ${installed_size}
Depends: libc6 (>= 2.35), libfreetype6, libxkbcommon0, libfontconfig1, libwayland-client0, libvulkan1, libgcc-s1
Section: utils
Priority: optional
Homepage: https://github.com/ivlev-dev/rustyclam
Description: Antivirus for Linux desktop powered by ClamAV
 RustyClam is a desktop antivirus powered by ClamAV with real-time
 and on-access protection. ClamAV libraries are bundled in
 /usr/lib/rustyclam.
EOF
  chmod 0644 "$root/DEBIAN/control"

  printf '%s\n' /etc/rustyclam/helper.json > "$root/DEBIAN/conffiles"
  chmod 0644 "$root/DEBIAN/conffiles"

  cat > "$root/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e

setup_rustyclam() {
    install -d -m 0755 /etc/rustyclam
    if [ ! -f /etc/rustyclam/helper.json ] && [ -f /usr/share/rustyclam/helper.json.example ]; then
        install -m 0600 /usr/share/rustyclam/helper.json.example /etc/rustyclam/helper.json
    fi

    install -d -m 0755 /var/lib/rustyclam /var/lib/rustyclam/reports
    install -d -m 0700 /var/lib/rustyclam/quarantine

    for dir in /usr/lib /usr/lib64 /usr/lib/*-linux-gnu; do
        [ -d "$dir" ] || continue
        target="$dir/libmspack.so.0"
        link="$dir/libclammspack.so.0"
        if [ -e "$target" ]; then
            if [ -L "$link" ] && [ ! -e "$link" ]; then
                rm -f "$link"
            fi
            if [ ! -e "$link" ] && [ ! -L "$link" ]; then
                ln -s libmspack.so.0 "$link" || :
            fi
        fi
    done
}

if [ "${1:-configure}" = "configure" ]; then
    setup_rustyclam
    if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
        systemctl daemon-reload >/dev/null 2>&1 || :
    fi
fi
exit 0
EOF
  chmod 0755 "$root/DEBIAN/postinst"

  cat > "$root/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e

cleanup_mspack_symlink() {
    for dir in /usr/lib /usr/lib64 /usr/lib/*-linux-gnu; do
        [ -d "$dir" ] || continue
        link="$dir/libclammspack.so.0"
        if [ -L "$link" ]; then
            target="$(readlink "$link" 2>/dev/null || true)"
            if [ "$target" = "libmspack.so.0" ] || [ "$target" = "$dir/libmspack.so.0" ]; then
                rm -f "$link" || :
            fi
        fi
    done
}

case "${1:-}" in
    remove|purge)
        cleanup_mspack_symlink
        if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
            systemctl daemon-reload >/dev/null 2>&1 || :
        fi
        ;;
esac
exit 0
EOF
  chmod 0755 "$root/DEBIAN/postrm"

  (
    cd "$root"
    find usr -type f -print0 | LC_ALL=C sort -z | xargs -0 -r md5sum
  ) > "$root/DEBIAN/md5sums"
  chmod 0644 "$root/DEBIAN/md5sums"

  output_file="$output/$pkg_name"
  if dpkg-deb --help 2>&1 | grep -- '--root-owner-group' >/dev/null; then
    dpkg-deb --root-owner-group --build "$root" "$output_file" >/dev/null
  else
    dpkg-deb --build "$root" "$output_file" >/dev/null
  fi

  printf '%s\n' "$output_file"
}

main "$@"
