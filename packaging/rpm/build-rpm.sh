#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: build-rpm.sh <staging_dir> <output_dir> <version> <arch> <variant> [distro_tag]

Build an RPM package from a prepared Linux staging bundle.

Arguments:
  staging_dir  Directory containing bin/, lib/rustyclam/, share/, lib/systemd/
  output_dir   Directory for the resulting .rpm (created if missing)
  version      Upstream package version, e.g. 0.1.0
  arch         amd64/x86_64 or arm64/aarch64
  variant      Suffix for the output file: v1, v2, v3, v4 or arm64
  distro_tag   Optional distribution tag used as Release suffix and for
               dependency selection, e.g. fc43 or opensuse. Detected from
               /etc/os-release when omitted.

Output:
  <output_dir>/rustyclam-<version>-1.<distro_tag>.<rpm_arch>_<variant>.rpm

Environment:
  DISTRO_TAG   Default for the optional distro_tag argument
  TMPDIR       Temporary directory root
EOF
}

die() {
  printf 'build-rpm.sh: %s\n' "$*" >&2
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

detect_distro_tag() {
  local id="" version_id="" like=""
  if [[ -r /etc/os-release ]]; then
    while IFS='=' read -r key value; do
      value="${value%\"}"
      value="${value#\"}"
      case "$key" in
        ID) id="$value" ;;
        VERSION_ID) version_id="$value" ;;
        ID_LIKE) like="$value" ;;
      esac
    done < /etc/os-release
  fi
  case "${id,,} ${like,,}" in
    *suse*|*opensuse*|*sles*) printf '%s\n' opensuse ;;
    *fedora*)
      if [[ -n "$version_id" ]]; then
        printf 'fc%s\n' "$version_id"
      else
        printf '%s\n' fedora
      fi
      ;;
    *) printf '%s\n' linux ;;
  esac
}

detect_family() {
  local tag_lc="${1,,}"
  local id="" like=""
  case "$tag_lc" in
    *suse*|*tumbleweed*|*leap*|*sles*|sle|sl) printf '%s\n' suse; return ;;
    *fc[0-9]*|*fedora*) printf '%s\n' fedora; return ;;
  esac
  if [[ -r /etc/os-release ]]; then
    while IFS='=' read -r key value; do
      value="${value%\"}"
      value="${value#\"}"
      case "$key" in
        ID) id="$value" ;;
        ID_LIKE) like="$value" ;;
      esac
    done < /etc/os-release
  fi
  case "${id,,} ${like,,}" in
    *suse*|*opensuse*|*sles*) printf '%s\n' suse ;;
    *) printf '%s\n' fedora ;;
  esac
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
  local distro_tag="${6:-${DISTRO_TAG:-}}"

  [[ -n "$version" ]] || die "version must not be empty"
  [[ "$version" != */* && "$version" != *" "* ]] || die "invalid version: $version"
  validate_variant "$variant"

  command -v rpmbuild >/dev/null 2>&1 || die "rpmbuild is required"
  command -v tar >/dev/null 2>&1 || die "tar is required"

  require_staging "$staging_arg"

  local script_dir staging output rpm_arch family
  script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  [[ -f "$script_dir/rustyclam.spec" ]] || die "spec not found: $script_dir/rustyclam.spec"

  staging="$(cd "$staging_arg" && pwd)"
  mkdir -p "$output_arg"
  output="$(cd "$output_arg" && pwd)"
  rpm_arch="$(normalize_arch "$arch_arg")"

  if [[ -z "$distro_tag" ]]; then
    distro_tag="$(detect_distro_tag)"
  fi
  distro_tag="${distro_tag#.}"
  [[ "$distro_tag" =~ ^[0-9A-Za-z._+-]+$ ]] || die "invalid distro_tag: $distro_tag"
  family="$(detect_family "$distro_tag")"

  local topdir spec_file source_tar expected_name built_rpm
  WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/rustyclam-rpm.XXXXXX")"
  trap 'rm -rf "${WORK_DIR:-}"' EXIT

  topdir="$WORK_DIR/rpmbuild"
  mkdir -p "$topdir/BUILD" "$topdir/BUILDROOT" "$topdir/RPMS" "$topdir/SOURCES" "$topdir/SPECS" "$topdir/SRPMS"
  spec_file="$topdir/SPECS/rustyclam.spec"
  cp "$script_dir/rustyclam.spec" "$spec_file"

  source_tar="$topdir/SOURCES/rustyclam-staging.tar.gz"
  tar -C "$staging" -czf "$source_tar" .

  expected_name="rustyclam-${version}-1.${distro_tag}.${rpm_arch}_${variant}.rpm"

  if ! rpmbuild -bb "$spec_file" \
    --target "$rpm_arch" \
    --define "_topdir $topdir" \
    --define "pkgversion $version" \
    --define "pkgrelease 1" \
    --define "pkgdistro $distro_tag" \
    --define "pkgfamily $family" \
    --define "pkgvariant $variant" \
    --define "_rpmfilename $expected_name" \
    --define "__os_install_post %{nil}" \
    >"$WORK_DIR/rpmbuild.log" 2>&1; then
    cat "$WORK_DIR/rpmbuild.log" >&2
    die "rpmbuild failed"
  fi

  built_rpm="$(find "$topdir/RPMS" -type f -name '*.rpm' -print -quit)"
  [[ -n "$built_rpm" && -f "$built_rpm" ]] || die "rpmbuild did not produce an RPM file"

  install -m 0644 "$built_rpm" "$output/$expected_name"
  printf '%s\n' "$output/$expected_name"
}

main "$@"
