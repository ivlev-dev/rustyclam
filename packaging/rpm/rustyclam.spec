%{!?pkgversion:%global pkgversion 0.1.2}
%{!?pkgrelease:%global pkgrelease 1}
%{!?pkgdistro:%global pkgdistro fedora}
%{!?pkgfamily:%global pkgfamily fedora}
%{!?pkgvariant:%global pkgvariant x86_64}
%global debug_package %{nil}

Name:           rustyclam
Version:        %{pkgversion}
Release:        %{pkgrelease}.%{pkgdistro}
Summary:        Antivirus for Linux desktop powered by ClamAV

License:        GPL-2.0-only AND Apache-2.0 AND MIT AND OFL-1.1
URL:            https://github.com/ivlev-dev/rustyclam
Source0:        rustyclam-staging.tar.gz
AutoReqProv:    no

%if "%{pkgfamily}" == "suse"
Requires: glibc >= 2.35
Requires: libfreetype6
Requires: libxkbcommon0
Requires: libfontconfig1
Requires: libwayland-client0
Requires: libvulkan1
Requires: libmspack0
%else
Requires: glibc >= 2.35
Requires: freetype
Requires: libxkbcommon
Requires: fontconfig
Requires: libwayland-client
Requires: vulkan-loader
Requires: libmspack
%endif

%description
RustyClam is a desktop antivirus powered by ClamAV with real-time
and on-access protection. ClamAV libraries are bundled in
/usr/lib/rustyclam.

%prep
rm -rf %{_builddir}/staging
mkdir -p %{_builddir}/staging
tar -xzf %{SOURCE0} -C %{_builddir}/staging

%install
rm -rf %{buildroot}
install -d -m 0755 \
  %{buildroot}/usr/bin \
  %{buildroot}/usr/lib/rustyclam \
  %{buildroot}/usr/share/applications \
  %{buildroot}/usr/share/icons/hicolor/scalable/apps \
  %{buildroot}/usr/lib/systemd/user \
  %{buildroot}/usr/lib/systemd/system \
  %{buildroot}/usr/lib/systemd/user/default.target.wants \
  %{buildroot}/usr/lib/systemd/system/multi-user.target.wants \
  %{buildroot}/etc/rustyclam \
  %{buildroot}/var/lib/rustyclam \
  %{buildroot}/var/lib/rustyclam/reports \
  %{buildroot}/usr/share/rustyclam \
  %{buildroot}/usr/share/doc/rustyclam
install -d -m 0700 %{buildroot}/var/lib/rustyclam/quarantine

install -m 0755 %{_builddir}/staging/bin/rustyclam %{buildroot}/usr/bin/rustyclam
install -m 0755 %{_builddir}/staging/bin/rustyclamd %{buildroot}/usr/bin/rustyclamd
install -m 0755 %{_builddir}/staging/bin/rustyclam-helper %{buildroot}/usr/bin/rustyclam-helper

cp -a %{_builddir}/staging/lib/rustyclam/. %{buildroot}/usr/lib/rustyclam/
find %{buildroot}/usr/lib/rustyclam -type d -exec chmod 0755 {} +
chmod 0755 %{buildroot}/usr/lib/rustyclam/freshclam
chmod 0644 %{buildroot}/usr/lib/rustyclam/certs/clamav.crt

install -m 0644 %{_builddir}/staging/share/applications/rustyclam.desktop \
  %{buildroot}/usr/share/applications/rustyclam.desktop
install -m 0644 %{_builddir}/staging/share/icons/hicolor/scalable/apps/rustyclam.svg \
  %{buildroot}/usr/share/icons/hicolor/scalable/apps/rustyclam.svg

install -m 0644 %{_builddir}/staging/lib/systemd/user/rustyclamd.service \
  %{buildroot}/usr/lib/systemd/user/rustyclamd.service
sed -i 's|%%h/\.local/bin/rustyclamd|/usr/bin/rustyclamd|g' \
  %{buildroot}/usr/lib/systemd/user/rustyclamd.service

install -m 0644 %{_builddir}/staging/lib/systemd/system/rustyclam-helper.service \
  %{buildroot}/usr/lib/systemd/system/rustyclam-helper.service
sed -i 's|/usr/local/bin/rustyclam-helper|/usr/bin/rustyclam-helper|g' \
  %{buildroot}/usr/lib/systemd/system/rustyclam-helper.service

ln -s ../rustyclamd.service \
  %{buildroot}/usr/lib/systemd/user/default.target.wants/rustyclamd.service
ln -s ../rustyclam-helper.service \
  %{buildroot}/usr/lib/systemd/system/multi-user.target.wants/rustyclam-helper.service

install -m 0644 %{_builddir}/staging/share/rustyclam/helper.json.example \
  %{buildroot}/usr/share/rustyclam/helper.json.example
install -m 0600 %{_builddir}/staging/share/rustyclam/helper.json.example \
  %{buildroot}/etc/rustyclam/helper.json

cp -a %{_builddir}/staging/share/licenses/rustyclam/. %{buildroot}/usr/share/doc/rustyclam/
install -m 0644 %{_builddir}/staging/share/doc/rustyclam/README.md \
  %{buildroot}/usr/share/doc/rustyclam/README.md
find %{buildroot}/usr/share/doc/rustyclam -type d -exec chmod 0755 {} +
find %{buildroot}/usr/share/doc/rustyclam -type f -exec chmod 0644 {} +

%files
%defattr(-,root,root,-)
/usr/bin/rustyclam
/usr/bin/rustyclamd
/usr/bin/rustyclam-helper
/usr/lib/rustyclam
/usr/share/applications/rustyclam.desktop
/usr/share/icons/hicolor/scalable/apps/rustyclam.svg
/usr/lib/systemd/user/rustyclamd.service
%dir %attr(0755,root,root) /usr/lib/systemd/user/default.target.wants
/usr/lib/systemd/user/default.target.wants/rustyclamd.service
/usr/lib/systemd/system/rustyclam-helper.service
%dir %attr(0755,root,root) /usr/lib/systemd/system/multi-user.target.wants
/usr/lib/systemd/system/multi-user.target.wants/rustyclam-helper.service
%dir %attr(0755,root,root) /etc/rustyclam
%config(noreplace) %attr(0600,root,root) /etc/rustyclam/helper.json
%dir %attr(0755,root,root) /var/lib/rustyclam
%dir %attr(0700,root,root) /var/lib/rustyclam/quarantine
%dir %attr(0755,root,root) /var/lib/rustyclam/reports
/usr/share/rustyclam/helper.json.example
/usr/share/doc/rustyclam

%post
for dir in /usr/lib64 /usr/lib; do
  if [ -e "$dir/libmspack.so.0" ] && [ ! -e "$dir/libclammspack.so.0" ] && [ ! -L "$dir/libclammspack.so.0" ]; then
    ln -s libmspack.so.0 "$dir/libclammspack.so.0" || :
  fi
done
if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
  systemctl daemon-reload >/dev/null 2>&1 || :
fi
exit 0

%postun
if [ "${1:-0}" -eq 0 ]; then
  for dir in /usr/lib64 /usr/lib; do
    if [ -L "$dir/libclammspack.so.0" ]; then
      target="$(readlink "$dir/libclammspack.so.0" 2>/dev/null || :)"
      if [ "$target" = "libmspack.so.0" ] || [ "$target" = "$dir/libmspack.so.0" ]; then
        rm -f "$dir/libclammspack.so.0" || :
      fi
    fi
  done
  if [ -d /run/systemd/system ] && command -v systemctl >/dev/null 2>&1; then
    systemctl daemon-reload >/dev/null 2>&1 || :
  fi
fi
exit 0

%changelog
* Wed Dec 30 2026 ivlev.dev <ai@itegroup.ru> - %{pkgversion}-%{pkgrelease}.%{pkgdistro}
- Package prepared staging bundle
