#!/usr/bin/env bash
# Bardwidth v0.15.0 | Build a Debian package and sign its flat APT repository.
set -euo pipefail
export LC_ALL=C

if [[ $# -ne 4 ]]; then
    printf 'Usage: %s PORTABLE_TAR REPO_DIR VERSION SIGNING_FINGERPRINT\n' "$0" >&2
    exit 2
fi

archive=$(realpath -- "$1")
repo=$2
version=$3
fingerprint=${4^^}
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    printf 'Expected a release version such as 0.6.0.\n' >&2
    exit 2
fi
if [[ ! $fingerprint =~ ^([0-9A-F]{40}|[0-9A-F]{64})$ ]]; then
    printf 'Pass the full repository signing fingerprint.\n' >&2
    exit 2
fi

resources=$(dirname -- "$(realpath -- "$0")")
public_version=$(bash "$resources/install-v2.sh" --package-version "$version")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
stage="$work/package"
staged_repo="$work/repo"
unpacked="$work/unpacked"
package="bardwidth_${public_version}_amd64.deb"

mkdir -p -- "$unpacked" "$staged_repo"
tar --extract --gzip --file "$archive" --directory "$unpacked" --no-same-owner --no-same-permissions
portable="$unpacked/Bardwidth-Linux-x64"
binary="$portable/bardwidth-bin"

# Refuse to publish a mislabeled architecture or a build from a newer glibc.
header=$(readelf -W --file-header "$binary")
if [[ $header != *'ELF64'* || $header != *'Advanced Micro Devices X86-64'* ]]; then
    printf 'Bardwidth requires a Linux x86-64 ELF binary.\n' >&2
    exit 1
fi
versions=$(readelf -W --version-info "$binary")
glibc_required=$(printf '%s\n' "$versions" |
    awk '/Name: GLIBC_[0-9]/{for (i=1; i<NF; i++) if ($i == "Name:" && $(i+1) ~ /^GLIBC_[0-9]/) print substr($(i+1), 7)}' |
    sort -Vu | tail -n 1)
if [[ -n $glibc_required ]] && ! dpkg --compare-versions "$glibc_required" le 2.35; then
    printf 'Built against glibc %s. Rebuild on the Ubuntu 22.04 baseline.\n' "$glibc_required" >&2
    exit 1
fi
printf 'Bardwidth binary checked for amd64 and glibc 2.35 compatibility.\n'

libdir="$stage/usr/lib/bardwidth"
docdir="$stage/usr/share/doc/bardwidth"
install -d "$stage/DEBIAN" "$stage/usr/bin" "$stage/usr/share/applications" "$libdir/vision" "$docdir"
install -m 0755 "$portable/bardwidth-bin" "$portable/Bardwidth" "$libdir/"
install -m 0644 "$portable/vision/text-detection.onnx" "$portable/vision/text-recognition.onnx" "$libdir/vision/"
install -m 0644 "$portable/README.md" "$portable/THIRD-PARTY-NOTICES.md" "$docdir/"
install -d "$docdir/docs"
install -m 0644 "$portable"/docs/*.png "$portable"/docs/*.md "$docdir/docs/"
install -m 0644 "$resources/bardwidth.desktop" "$stage/usr/share/applications/"
install -Dm 0644 "$resources/../assets/branding/bardwidth-256.png" "$stage/usr/share/icons/hicolor/256x256/apps/bardwidth.png"
{
    printf 'Bardwidth is licensed under GNU GPL version 3 only.\n'
    printf 'Corresponding source: https://github.com/HaytamElbouhmidi/Bardwidth/archive/refs/tags/v%s.tar.gz\n' "$version"
    printf 'Third-party licenses: see THIRD-PARTY-NOTICES.md in this directory.\n\n'
    cat -- "$portable/LICENSE"
} > "$docdir/copyright"

cat > "$stage/usr/bin/bardwidth" <<'LAUNCH'
#!/bin/sh
exec /usr/lib/bardwidth/Bardwidth "$@"
LAUNCH
chmod 0755 "$stage/usr/bin/bardwidth"

size=$(du -sk -- "$stage/usr" | awk '{print $1}')
cat > "$stage/DEBIAN/control" <<CONTROL
Package: bardwidth
Version: $public_version
Section: sound
Priority: optional
Architecture: amd64
Maintainer: Haytam Elbouhmidi <haytamelbouhmidi@users.noreply.github.com>
Installed-Size: $size
Depends: libc6 (>= 2.35), libgcc-s1, libstdc++6, zlib1g, libasound2t64 | libasound2, libssl3t64 | libssl3, libegl1, libgl1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libpipewire-0.3-0, libpulse0, libx11-6, libx11-xcb1, libxcb1, ca-certificates
Recommends: libgl1-mesa-dri, xdg-desktop-portal
Homepage: https://github.com/HaytamElbouhmidi/Bardwidth
Description: Adaptive music player for gaming
 Bardwidth plays local music and public YouTube links through a native Rust
 mixer. It reads visible game cues through X11 or a shared Wayland source
 to shape energy, mood and crossfades.
CONTROL

dpkg-deb --root-owner-group -Zxz --build "$stage" "$staged_repo/$package"
[[ $(dpkg-deb -f "$staged_repo/$package" Architecture) == amd64 ]]
[[ $(dpkg-deb -f "$staged_repo/$package" Version) == "$public_version" ]]
dpkg-deb --fsys-tarfile "$staged_repo/$package" |
    tar -xOf - ./usr/share/icons/hicolor/256x256/apps/bardwidth.png |
    cmp - "$resources/../assets/branding/bardwidth-256.png"

(
    cd -- "$staged_repo"
    dpkg-scanpackages --arch amd64 . /dev/null > Packages
    gzip -n --keep Packages
    {
        printf 'Origin: Bardwidth\n'
        printf 'Label: Bardwidth\n'
        printf 'Suite: stable\n'
        printf 'Architectures: amd64\n'
        printf 'Date: %s\n' "$(date --rfc-email --utc)"
        printf 'Acquire-By-Hash: yes\n'
        printf 'Description: Signed Bardwidth packages for APT\n'
        for algorithm in SHA256 SHA512; do
            printf '%s:\n' "$algorithm"
            mkdir -p -- "by-hash/$algorithm"
            for index in Packages Packages.gz; do
                digest=$("${algorithm,,}sum" -- "$index")
                digest=${digest%% *}
                printf ' %s %s %s\n' "$digest" "$(stat --format=%s -- "$index")" "$index"
                install -m 0644 "$index" "by-hash/$algorithm/$digest"
            done
        done
    } > Release

    sign=(gpg --batch --local-user "$fingerprint" --digest-algo SHA256 --armor)
    "${sign[@]}" --output InRelease --clearsign Release
    "${sign[@]}" --output Release.gpg --detach-sign Release
    gpg --batch --verify InRelease
    gpg --batch --verify Release.gpg Release
)

mkdir -p -- "$repo"
cp -a -- "$staged_repo/." "$repo/"
printf 'Created %s and signed APT metadata in %s.\n' "$package" "$repo"
