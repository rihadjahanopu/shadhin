%global debug_package %{nil}
%{!?_ver:%global _ver %(python3 scripts/project_version.py)}
%{!?_with_fcitx5:%global _with_fcitx5 1}

Name:           shadhin
Version:        %{_ver}
Release:        1%{?dist}
Summary:        Shadhin offline-first Bengali IME and Voice engine
License:        MIT OR Apache-2.0
URL:            https://github.com/rihadjahanopu/shadhin
ExclusiveArch:  x86_64 aarch64

%if 0%{?suse_version}
Requires:       libxcb1
Requires:       libxkbcommon0
Requires:       libxkbcommon-x11-0
Requires:       hicolor-icon-theme
Recommends:     fcitx5
Recommends:     fcitx5-qt5
Recommends:     fcitx5-qt6
Recommends:     noto-sans-bengali-fonts
Suggests:       noto-serif-bengali-fonts
Suggests:       ibus
%else
Requires:       libxcb
Requires:       libxkbcommon
Requires:       libxkbcommon-x11
Requires:       hicolor-icon-theme
Recommends:     fcitx5
%if 0%{?fedora}
Recommends:     fcitx5-qt5
Recommends:     fcitx5-qt6
Suggests:       google-noto-serif-bengali-fonts
%endif
Recommends:     google-noto-sans-bengali-fonts
Suggests:       ibus
%endif

Provides:       bangla-ime = %{version}-%{release}
Obsoletes:      bangla-ime < %{version}

%description
Offline-first, memory-safe Bengali Input Method Engine (IME) and Voice-to-Text
companion built in Rust with native IBus, Wayland (zwp_input_method_v2), and
Fcitx5 support. Press F12 in any application to toggle English and বাংলা.

%prep
# Staged binaries and assets are populated by `make rpm` into %{_stage_dir}.

%build
# Built prior to rpmbuild staging.

%install
rm -rf %{buildroot}
mkdir -p %{buildroot}
cp -a %{_stage_dir}/. %{buildroot}/

%files
%defattr(-,root,root,-)
/usr/bin/shadhin
/usr/bin/bangla-wayland
/usr/bin/bangla-voice-cli
/usr/bin/shadhin-enable-input
%{_libdir}/shadhin/bangla-ibus
%{_libdir}/libbangla_ffi.a
%{_libdir}/libbangla_ffi.so
%{_includedir}/bangla_core.h
%{_datadir}/shadhin/bn_seed.fst
%{_datadir}/shadhin/99-shadhin-bengali.conf
%{_datadir}/fonts/shadhin/NotoSansBengali-Regular.ttf
%{_datadir}/fonts/shadhin/NotoSansBengali-Bold.ttf
%{_datadir}/fonts/shadhin/OFL-NotoSansBengali.txt
%{_datadir}/fonts/shadhin/Kalpurush.ttf
%{_datadir}/fonts/shadhin/OFL-Kalpurush.txt
%{_datadir}/fonts/shadhin/NotoSansSylotiNagri-Regular.ttf
%{_datadir}/fonts/shadhin/OFL-NotoSansSylotiNagri.txt
%{_datadir}/ibus/component/shadhin.xml
%{_datadir}/applications/shadhin.desktop
%{_datadir}/icons/hicolor/scalable/apps/shadhin.svg
%{_datadir}/icons/hicolor/scalable/status/shadhin.svg
%{_datadir}/icons/hicolor/scalable/apps/fcitx-shadhin.svg
%{_datadir}/pixmaps/shadhin.svg
%config(noreplace) /etc/fonts/conf.d/99-shadhin-bengali.conf
%config(noreplace) /etc/xdg/autostart/shadhin.desktop
%config(noreplace) /etc/xdg/autostart/shadhin-setup.desktop
%if 0%{?_with_fcitx5}
%{_libdir}/fcitx5/libshadhin.so
%{_datadir}/fcitx5/addon/shadhin.conf
%{_datadir}/fcitx5/inputmethod/shadhin.conf
%endif

%post
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
if [ -f /usr/share/shadhin/99-shadhin-bengali.conf ] && [ -d /etc/fonts/conf.d ]; then
  if [ ! -f /etc/fonts/conf.d/99-shadhin-bengali.conf ] || \
     (grep -q 'Shadhin Bengali OpenType shaping policy' /etc/fonts/conf.d/99-shadhin-bengali.conf 2>/dev/null && \
      ! grep -q 'shadhin-fontconfig-version=2' /etc/fonts/conf.d/99-shadhin-bengali.conf 2>/dev/null); then
    cp -f /usr/share/shadhin/99-shadhin-bengali.conf /etc/fonts/conf.d/99-shadhin-bengali.conf || true
    chmod 644 /etc/fonts/conf.d/99-shadhin-bengali.conf || true
  fi
fi
if command -v fc-cache >/dev/null 2>&1; then
  fc-cache -f >/dev/null 2>&1 || true
fi
if command -v ibus >/dev/null 2>&1; then
  ibus write-cache --system >/dev/null 2>&1 || true
fi
if command -v fcitx5-remote >/dev/null 2>&1; then
  fcitx5-remote -r >/dev/null 2>&1 || true
fi
if [ -x /usr/bin/shadhin-enable-input ]; then
  /usr/bin/shadhin-enable-input --system-sessions >/dev/null 2>&1 || true
fi
exit 0

%preun
if [ "$1" -eq 0 ]; then
  pkill -x shadhin >/dev/null 2>&1 || true
  pkill -x bangla-wayland >/dev/null 2>&1 || true
  pkill -x bangla-ibus >/dev/null 2>&1 || true
fi
exit 0

%postun
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
if [ -f /usr/share/shadhin/99-shadhin-bengali.conf ] && [ -d /etc/fonts/conf.d ]; then
  if [ ! -f /etc/fonts/conf.d/99-shadhin-bengali.conf ] || \
     (grep -q 'Shadhin Bengali OpenType shaping policy' /etc/fonts/conf.d/99-shadhin-bengali.conf 2>/dev/null && \
      ! grep -q 'shadhin-fontconfig-version=2' /etc/fonts/conf.d/99-shadhin-bengali.conf 2>/dev/null); then
    cp -f /usr/share/shadhin/99-shadhin-bengali.conf /etc/fonts/conf.d/99-shadhin-bengali.conf || true
    chmod 644 /etc/fonts/conf.d/99-shadhin-bengali.conf || true
  fi
fi
if command -v fc-cache >/dev/null 2>&1; then
  fc-cache -f >/dev/null 2>&1 || true
fi
if command -v ibus >/dev/null 2>&1; then
  ibus write-cache --system >/dev/null 2>&1 || true
fi
if command -v fcitx5-remote >/dev/null 2>&1; then
  fcitx5-remote -r >/dev/null 2>&1 || true
fi
exit 0
