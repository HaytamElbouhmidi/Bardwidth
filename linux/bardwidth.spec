# Bardwidth v0.15.0 | Install the native Linux release and bundled vision models.
%global debug_package %{nil}

Name:           bardwidth
Version:        %{bardwidth_version}
Release:        1
Summary:        Adaptive music player for gaming
License:        GPL-3.0-only
URL:            https://github.com/HaytamElbouhmidi/Bardwidth
Source0:        Bardwidth-Linux-x64.tar.gz
Source1:        bardwidth.desktop
Source2:        bardwidth.png
BuildArch:      x86_64

# The window renderer loads these libraries at runtime.
Requires:       libEGL.so.1()(64bit)
Requires:       libGL.so.1()(64bit)
Requires:       libX11.so.6()(64bit)
Requires:       libX11-xcb.so.1()(64bit)
Requires:       libxcb.so.1()(64bit)
Requires:       libxkbcommon.so.0()(64bit)
Requires:       libxkbcommon-x11.so.0()(64bit)
Requires:       libwayland-client.so.0()(64bit)
Requires:       libpipewire-0.3.so.0()(64bit)
Requires:       libpulse.so.0()(64bit)
Requires:       libstdc++.so.6()(64bit)
Requires:       libz.so.1()(64bit)
Requires:       xdg-desktop-portal
Requires:       ca-certificates

%description
Bardwidth follows the pace of a game and crossfades between tracks in a
personal music library or a YouTube queue. It runs visual cue recognition
locally.

%prep
%setup -q -n Bardwidth-Linux-x64

%build

%install
app_dir="%{buildroot}%{_libexecdir}/bardwidth"
install -d -m 0755 "$app_dir/vision"
install -m 0755 Bardwidth bardwidth-bin "$app_dir/"
install -m 0644 vision/text-detection.onnx vision/text-recognition.onnx "$app_dir/vision/"
install -D -m 0644 "%{SOURCE1}" "%{buildroot}%{_datadir}/applications/bardwidth.desktop"
install -D -m 0644 "%{SOURCE2}" "%{buildroot}%{_datadir}/icons/hicolor/256x256/apps/bardwidth.png"
install -d -m 0755 "%{buildroot}%{_bindir}"
cat > "%{buildroot}%{_bindir}/bardwidth" <<'LAUNCHER'
#!/bin/sh
exec "%{_libexecdir}/bardwidth/Bardwidth" "$@"
LAUNCHER
chmod 0755 "%{buildroot}%{_bindir}/bardwidth"

%files
%license LICENSE
%doc README.md THIRD-PARTY-NOTICES.md docs
%{_bindir}/bardwidth
%{_datadir}/applications/bardwidth.desktop
%{_datadir}/icons/hicolor/256x256/apps/bardwidth.png
%{_libexecdir}/bardwidth/
