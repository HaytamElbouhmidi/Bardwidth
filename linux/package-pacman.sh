#!/usr/bin/env bash
# Bardwidth v0.15.0 | Build a signed Arch Linux and CachyOS x86-64 package feed.
set -euo pipefail
export LC_ALL=C

fail() {
    printf 'Bardwidth pacman package: %s\n' "$*" >&2
    exit 1
}

[[ $# == 4 ]] || fail 'Usage: package-pacman.sh PORTABLE_TAR DISTRO_REPO_DIR VERSION FINGERPRINT'
[[ $3 =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail 'Use a version such as 0.6.0 without the v prefix.'
version=$3
fingerprint=${4^^}
[[ $fingerprint =~ ^[0-9A-F]{40}$ ]] || fail 'Provide the full 40-digit signing key fingerprint.'

for tool in awk bsdtar cmp find flock gpg gzip install mktemp python3 realpath repo-add sha256sum sort vercmp; do
    command -v "$tool" >/dev/null || fail "Install the required tool $tool."
done

input=$(realpath -e -- "$1")
[[ -s $input && -f $input ]] || fail 'The Linux release archive is missing.'
repo=$(realpath -m -- "$2")
script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
[[ -f $script_dir/bardwidth.desktop ]] || fail 'The Bardwidth desktop entry is missing.'
gpg --batch --list-secret-keys "$fingerprint" >/dev/null ||
    fail 'Import the dedicated Bardwidth release signing key before packaging.'

verify_signature() {
    local status
    status=$(gpg --batch --no-auto-key-retrieve --status-fd 1 --verify "$1" "$2") ||
        fail "Could not verify the signature for ${2##*/}."
    awk -v expected="$fingerprint" '
        $1 == "[GNUPG:]" && $2 == "VALIDSIG" && ($3 == expected || $NF == expected) { signer = 1 }
        END { exit !signer }
    ' <<<"$status" || fail "Unexpected signing key for ${2##*/}."
}

mkdir -p -- "$repo"
# Lock the directory itself so the repository has no lock file to publish.
exec {repo_fd}<"$repo"
flock --exclusive "$repo_fd"
work=$(mktemp -d -- "$repo/.package.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
root=$work/root
feed=$work/feed
mkdir -- "$root" "$feed"

public_version=$(bash "$script_dir/install-v2.sh" --package-version "$version")
full_version=$public_version-1
archive=bardwidth-$full_version-x86_64.pkg.tar.zst
existing_db=$repo/bardwidth.db.tar.gz
existing_files=$repo/bardwidth.files.tar.gz

if [[ -e $existing_db || -e $repo/bardwidth.db ]]; then
    [[ -f $existing_db ]] || fail 'The current repository database archive is missing.'
    verify_signature "$existing_db.sig" "$existing_db"
    verify_signature "$existing_files.sig" "$existing_files"
    desc_entry=$(bsdtar -tf "$existing_db" | awk '
        /^bardwidth-[0-9]+\.[0-9]+\.[0-9]+(\.0)?-[0-9]+\/desc$/ { entry = $0; count++ }
        END { if (count != 1) exit 1; print entry }
    ') || fail 'The current database must contain one Bardwidth package.'
    previous=$(bsdtar -xOf "$existing_db" "$desc_entry" | awk '
        $0 == "%VERSION%" { getline; print; found = 1 }
        END { if (!found) exit 1 }
    ') || fail 'The release version is missing from the current database.'
    [[ $previous =~ ^[0-9]+\.[0-9]+\.[0-9]+(\.0)?-[0-9]+$ ]] ||
        fail 'The current repository version has an unexpected format.'
    order=$(vercmp "$full_version" "$previous")
    if (( order < 0 )); then
        fail "Refusing to replace $previous with older version $full_version."
    fi
    if (( order == 0 )); then
        verify_signature "$repo/$archive.sig" "$repo/$archive"
        hash=$(bsdtar -xOf "$existing_db" "$desc_entry" | awk '
            $0 == "%SHA256SUM%" { getline; print; found = 1 }
            END { if (!found) exit 1 }
        ') || fail 'The package digest is missing from the current database.'
        [[ $hash =~ ^[0-9a-f]{64}$ ]] || fail 'The package digest is malformed.'
        printf '%s  %s\n' "$hash" "$repo/$archive" | sha256sum --check --status ||
            fail 'The existing package does not match its database entry.'
        for kind in db files; do
            [[ ! -L $repo/bardwidth.$kind && ! -L $repo/bardwidth.$kind.sig ]] ||
                fail 'The published database aliases must be regular files.'
            cmp -- "$repo/bardwidth.$kind" "$repo/bardwidth.$kind.tar.gz"
            cmp -- "$repo/bardwidth.$kind.sig" "$repo/bardwidth.$kind.tar.gz.sig"
        done
        printf 'Bardwidth %s is already present and signed.\n' "$full_version"
        exit 0
    fi
    cp -- "$existing_db" "$existing_db.sig" "$existing_files" "$existing_files.sig" "$feed/"
fi
[[ ! -e $repo/$archive && ! -e $repo/$archive.sig ]] ||
    fail 'The package version already exists outside the verified repository index.'

# Copy specific regular files into the package tree. Ignore archive ownership and links.
python3 - "$input" "$root" <<'PY'
import pathlib
import shutil
import sys
import tarfile

source, target = map(pathlib.Path, sys.argv[1:])
if source.stat().st_size > 160 * 1024 * 1024:
    sys.exit("The portable Linux archive is unexpectedly large.")

root = "Bardwidth-Linux-x64/"
members = {
    "Bardwidth": ("usr/lib/bardwidth/Bardwidth", 0o755),
    "bardwidth-bin": ("usr/lib/bardwidth/bardwidth-bin", 0o755),
    "vision/text-detection.onnx": ("usr/lib/bardwidth/vision/text-detection.onnx", 0o644),
    "vision/text-recognition.onnx": ("usr/lib/bardwidth/vision/text-recognition.onnx", 0o644),
    "LICENSE": ("usr/share/licenses/bardwidth/LICENSE", 0o644),
    "README.md": ("usr/share/doc/bardwidth/README.md", 0o644),
    "THIRD-PARTY-NOTICES.md": ("usr/share/doc/bardwidth/THIRD-PARTY-NOTICES.md", 0o644),
}
seen = set()
with tarfile.open(source, "r|gz") as image:
    for index, entry in enumerate(image):
        if index >= 4096 or entry.size > 96 * 1024 * 1024:
            sys.exit("The portable Linux archive contains unexpected contents.")
        name = entry.name.removeprefix("./")
        if not name.startswith(root):
            continue
        name = name[len(root):]
        if name in members:
            destination, mode = members[name]
        else:
            path = pathlib.PurePosixPath(name)
            if path.parent != pathlib.PurePosixPath("docs") or path.suffix not in (".png", ".md"):
                continue
            destination, mode = f"usr/share/doc/bardwidth/docs/{path.name}", 0o644
        if name in seen or not entry.isfile() or entry.size == 0:
            sys.exit(f"Invalid release archive entry {name}.")
        seen.add(name)
        output = target / destination
        output.parent.mkdir(parents=True, exist_ok=True)
        with image.extractfile(entry) as content, output.open("wb") as stream:
            shutil.copyfileobj(content, stream, 64 * 1024)
        output.chmod(mode)
missing = set(members) - seen
if missing:
    sys.exit("Missing release files: " + ", ".join(sorted(missing)))
with (target / "usr/lib/bardwidth/bardwidth-bin").open("rb") as executable:
    header = executable.read(20)
if header[:6] != b"\x7fELF\x02\x01" or header[18:20] != b"\x3e\x00":
    sys.exit("The portable executable must be a Linux x86-64 ELF binary.")
PY

install -Dm 644 "$script_dir/bardwidth.desktop" "$root/usr/share/applications/bardwidth.desktop"
install -Dm 644 "$script_dir/../assets/branding/bardwidth-256.png" "$root/usr/share/icons/hicolor/256x256/apps/bardwidth.png"
install -d "$root/usr/bin"
cat >"$root/usr/bin/bardwidth" <<'LAUNCHER'
#!/bin/sh
exec /usr/lib/bardwidth/Bardwidth "$@"
LAUNCHER
chmod 755 "$root/usr/bin/bardwidth"

epoch=${SOURCE_DATE_EPOCH:-$(date +%s)}
[[ $epoch =~ ^[0-9]{1,11}$ ]] || fail 'SOURCE_DATE_EPOCH must be a Unix timestamp.'
cd -- "$root"
installed_size=$(find usr -type f -printf '%s\n' | awk '{ bytes += $1 } END { print bytes }')
cat >.PKGINFO <<METADATA
pkgname = bardwidth
pkgbase = bardwidth
pkgver = $full_version
pkgdesc = An adaptive music player for gaming
url = https://github.com/HaytamElbouhmidi/Bardwidth
builddate = $epoch
packager = Bardwidth Releases
size = $installed_size
arch = x86_64
license = GPL-3.0-only
depend = alsa-lib
depend = gcc-libs
depend = glibc
depend = libglvnd
depend = libxkbcommon
depend = libxkbcommon-x11
depend = libssl.so=3-64
depend = libcrypto.so=3-64
depend = wayland
depend = libpipewire
depend = libpulse
depend = libx11
depend = libxcb
depend = zlib
depend = ca-certificates
optdepend = xdg-desktop-portal: Screen sharing and desktop file picker
optdepend = xdg-desktop-portal-kde: KDE Plasma screen sharing
optdepend = xdg-desktop-portal-gnome: GNOME screen sharing
optdepend = mesa: OpenGL driver on Mesa-supported hardware
xdata = pkgtype=pkg
METADATA
find usr .PKGINFO -exec touch -d "@$epoch" {} +

# Arch's mtree lists the installed content and file hashes. Normalize owners as root.
owners=(--uid 0 --gid 0 --uname root --gname root)
entries() {
    printf '%s\0' .PKGINFO
    find usr -print0 | sort -z
}
entries |
    bsdtar --null -cnf - --format=mtree "${owners[@]}" \
        --options '!all,use-set,type,uid,gid,mode,time,size,sha256,link' -T - |
    gzip -n -c > .MTREE
touch -d "@$epoch" .MTREE
{
    printf '%s\0' .MTREE
    entries
} |
    bsdtar --null -cnf "$feed/$archive" --format=ustar --zstd "${owners[@]}" -T -
bsdtar -xOf "$feed/$archive" usr/share/icons/hicolor/256x256/apps/bardwidth.png |
    cmp - "$script_dir/../assets/branding/bardwidth-256.png"
gpg --batch --local-user "$fingerprint" --detach-sign --output "$feed/$archive.sig" "$feed/$archive"
verify_signature "$feed/$archive.sig" "$feed/$archive"

repo-add --sign --key "$fingerprint" --include-sigs \
    "$feed/bardwidth.db.tar.gz" "$feed/$archive"
for kind in db files; do
    signed=$feed/bardwidth.$kind.tar.gz
    verify_signature "$signed.sig" "$signed"
    # A GitHub raw URL needs bytes at these names. It does not follow archive symlinks.
    rm -f -- "$feed/bardwidth.$kind" "$feed/bardwidth.$kind.sig"
    cp -- "$signed" "$feed/bardwidth.$kind"
    cp -- "$signed.sig" "$feed/bardwidth.$kind.sig"
done

# Leave signed previous packages available to clients that already synced the old index.
mv -- "$feed/$archive" "$feed/$archive.sig" "$repo/"
for kind in db files; do
    for ext in "$kind" "$kind.sig" "$kind.tar.gz" "$kind.tar.gz.sig"; do
        mv -fT -- "$feed/bardwidth.$ext" "$repo/bardwidth.$ext"
    done
done
printf 'Built and verified %s and the signed Bardwidth databases.\n' "$archive"
