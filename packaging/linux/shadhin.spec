%global debug_package %{nil}
%{!?_ver:%global _ver 0.1.0}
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
Suggests:       ibus
%else
Requires:       libxcb
Requires:       libxkbcommon
Requires:       libxkbcommon-x11
Requires:       hicolor-icon-theme
Recommends:     fcitx5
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
%{_datadir}/ibus/component/shadhin.xml
%{_datadir}/applications/shadhin.desktop
%{_datadir}/icons/hicolor/scalable/apps/shadhin.svg
%{_datadir}/icons/hicolor/scalable/status/shadhin.svg
%{_datadir}/icons/hicolor/scalable/apps/fcitx-shadhin.svg
%{_datadir}/pixmaps/shadhin.svg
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
rm -f /usr/lib/*/fcitx5/libbangla.so /usr/lib/fcitx5/libbangla.so \
  /usr/share/fcitx5/addon/bangla.conf /usr/share/fcitx5/inputmethod/bangla.conf \
  /usr/share/ibus/component/bangla.xml /etc/xdg/autostart/bangla-ime.desktop \
  /etc/xdg/autostart/bangla-ime-setup.desktop 2>/dev/null || true
for bus in /run/user/*/bus; do
  [ -S "$bus" ] || continue
  uid=$(basename "$(dirname "$bus")")
  case "$uid" in ""|*[!0-9]*) continue ;; esac
  [ "$uid" -ge 1000 ] || continue
  usr=$(id -nu "$uid" 2>/dev/null || true)
  [ -n "$usr" ] && [ "$usr" != "root" ] || continue
  homedir=$(getent passwd "$usr" 2>/dev/null | cut -d: -f6 || true)
  [ -n "$homedir" ] || continue
  disp="${DISPLAY:-}"
  if [ -z "$disp" ]; then
    for xs in /tmp/.X11-unix/X*; do
      [ -S "$xs" ] || continue
      xnum="${xs##*/X}"
      case "$xnum" in *[!0-9]*|"") continue ;; esac
      disp=":$xnum"
      break
    done
  fi
  disp="${disp:-:0}"
  pkill -u "$usr" -x bangla-gui >/dev/null 2>&1 || true
  pkill -u "$usr" -x shadhin >/dev/null 2>&1 || true
  su -s /bin/sh "$usr" -c 'HOME="$1" XDG_RUNTIME_DIR="/run/user/$2" DBUS_SESSION_BUS_ADDRESS="unix:path=$3" DISPLAY="$4" /usr/bin/shadhin-enable-input --force --no-gui && if command -v systemd-run >/dev/null 2>&1; then systemd-run --user --collect --quiet /usr/bin/shadhin --tray >/dev/null 2>&1 || nohup /usr/bin/shadhin --tray </dev/null >/dev/null 2>&1 & else nohup /usr/bin/shadhin --tray </dev/null >/dev/null 2>&1 & fi' sh "$homedir" "$uid" "$bus" "$disp" </dev/null >/dev/null 2>&1 || true
done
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
exit 0
