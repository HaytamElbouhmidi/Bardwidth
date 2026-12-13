#!/usr/bin/env bash
# Bardwidth v0.18.0 | Install only a current package feed with its existing signing identity.
set -euo pipefail

repository=https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/packages
fingerprint=7D3115D8C32C295E797A1089913D52A2451D1D12

if [[ $(uname -m) != x86_64 ]]; then
    printf 'Bardwidth packages require a 64-bit Intel or AMD PC.\n' >&2
    exit 1
fi

glibc=$(getconf GNU_LIBC_VERSION 2>/dev/null || true)
if [[ $glibc =~ ^glibc[[:space:]]+([0-9]+)\.([0-9]+) ]]; then
    major=${BASH_REMATCH[1]}
    minor=${BASH_REMATCH[2]}
    if (( major < 2 || (major == 2 && minor < 35) )); then
        printf 'Bardwidth requires glibc 2.35 or newer. This system has %s. No changes were made.\n' "$glibc" >&2
        exit 1
    fi
fi

# Refuse stale feeds before requesting privileges or changing package configuration.
if ! command -v python3 >/dev/null; then
    printf 'Python 3 is required to verify the current Bardwidth release before package installation.\n' >&2
    exit 1
fi
python3 - "$repository/version.txt" <<'PY'
import json
import re
import sys
import urllib.error
import urllib.request


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, request, response, code, message, headers, url):
        return None


def read(url, maximum):
    request = urllib.request.Request(url, headers={"User-Agent": "Bardwidth/0.18.0"})
    with urllib.request.build_opener(NoRedirect()).open(request, timeout=30) as response:
        result = response.read(maximum + 1)
    if len(result) > maximum:
        raise ValueError("Unexpected package-feed metadata size.")
    return result


try:
    release = json.loads(read("https://api.github.com/repos/HaytamElbouhmidi/Bardwidth/releases/latest", 1024 * 1024))
    tag = release.get("tag_name", "")
    if not isinstance(tag, str) or not re.fullmatch(r"v[0-9]{1,6}\.[0-9]{1,6}\.[0-9]{1,6}", tag):
        raise ValueError("The current release version is invalid.")
    if any(component != str(int(component)) for component in tag[1:].split(".")):
        raise ValueError("The current release version contains unexpected leading zeros.")
    if release.get("draft") is not False or release.get("prerelease") is not False:
        raise ValueError("The current release is not a stable release.")
    feed = read(sys.argv[1], 64).decode("ascii").strip()
    if not re.fullmatch(r"[0-9]{1,6}\.[0-9]{1,6}\.[0-9]{1,6}", feed):
        raise ValueError("The Linux package feed version is invalid.")
    if feed != tag[1:]:
        raise ValueError(f"The Linux package feed reports v{feed}, but the current official release is {tag}.")
except (OSError, ValueError, AttributeError, urllib.error.URLError) as error:
    print(f"Bardwidth package installation stopped: {error}", file=sys.stderr)
    print("No package configuration has been changed. Use the verified portable installer described at https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup", file=sys.stderr)
    sys.exit(1)
PY

# shellcheck disable=SC1091
. /etc/os-release
distro=" ${ID:-} ${ID_LIKE:-} "
if [[ $distro == *' debian '* || $distro == *' ubuntu '* ]]; then
    manager=apt
elif [[ $distro == *' arch '* || $distro == *' cachyos '* || $distro == *' manjaro '* ]]; then
    manager=pacman
elif [[ $distro == *' fedora '* ]] && command -v dnf >/dev/null; then
    manager=dnf
else
    printf 'No Bardwidth package feed is available for %s. See the portable Linux download in GitHub Releases.\n' "${PRETTY_NAME:-this distribution}" >&2
    exit 1
fi

root=()
if (( EUID != 0 )); then
    root=(sudo)
fi
if ! command -v gpg >/dev/null; then
    case "$manager" in
        apt) "${root[@]}" apt-get update && "${root[@]}" apt-get install gnupg ;;
        dnf) "${root[@]}" dnf install gnupg2 ;;
        pacman)
            printf 'Install the official gnupg package before running the Bardwidth installer.\n' >&2
            exit 1
            ;;
    esac
fi

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export GNUPGHOME="$work/gnupg"
install -d -m 700 "$GNUPGHOME"

if command -v curl >/dev/null; then
    curl -fsSL --retry 2 --max-time 60 "$repository/bardwidth.asc" -o "$work/bardwidth.asc"
else
    wget -q -T 30 -O "$work/bardwidth.asc" "$repository/bardwidth.asc"
fi
key_details=$(gpg --batch --with-colons --show-keys "$work/bardwidth.asc")
actual=$(awk -F: '$1 == "pub" { primary=1; next } primary && $1 == "fpr" { print $10; primary=0 }' <<< "$key_details")
if [[ $actual != "$fingerprint" ]]; then
    printf 'Bardwidth package signing key verification failed.\n' >&2
    exit 1
fi

case "$manager" in
    apt)
        gpg --batch --dearmor --output "$work/bardwidth.gpg" "$work/bardwidth.asc"
        cat > "$work/bardwidth.sources" <<APT
Types: deb
URIs: $repository/apt/
Suites: ./
Architectures: amd64
Signed-By: /etc/apt/keyrings/bardwidth.gpg
APT
        cat > "$work/bardwidth" <<'PIN'
Package: bardwidth
Pin: release o=Bardwidth
Pin-Priority: 500

Package: *
Pin: release o=Bardwidth
Pin-Priority: -1
PIN
        "${root[@]}" install -d -m 755 /etc/apt/keyrings
        "${root[@]}" install -m 644 "$work/bardwidth.gpg" /etc/apt/keyrings/bardwidth.gpg
        "${root[@]}" install -m 644 "$work/bardwidth" /etc/apt/preferences.d/bardwidth
        "${root[@]}" install -m 644 "$work/bardwidth.sources" /etc/apt/sources.list.d/bardwidth.sources
        "${root[@]}" apt-get update -o APT::Update::Error-Mode=any
        "${root[@]}" apt-get install bardwidth
        ;;
    dnf)
        cat > "$work/bardwidth.repo" <<RPM
[bardwidth]
name=Bardwidth
baseurl=$repository/rpm/
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=file:///etc/pki/rpm-gpg/RPM-GPG-KEY-Bardwidth
includepkgs=bardwidth
RPM
        "${root[@]}" install -d -m 755 /etc/pki/rpm-gpg
        "${root[@]}" install -m 644 "$work/bardwidth.asc" /etc/pki/rpm-gpg/RPM-GPG-KEY-Bardwidth
        "${root[@]}" install -m 644 "$work/bardwidth.repo" /etc/yum.repos.d/bardwidth.repo
        "${root[@]}" dnf install bardwidth
        ;;
    pacman)
        if pacman-conf --repo-list | grep -Fxq bardwidth; then
            configured=$(pacman-conf --repo=bardwidth Server)
            if [[ $configured != "$repository/pacman" && $configured != "$repository/pacman/" ]]; then
                printf 'An existing Bardwidth repository uses a different server. Review /etc/pacman.conf.\n' >&2
                exit 1
            fi
        fi
        "${root[@]}" pacman-key --add "$work/bardwidth.asc"
        "${root[@]}" pacman-key --lsign-key "$fingerprint"
        cat > "$work/bardwidth.conf" <<PACMAN
[bardwidth]
SigLevel = Required TrustedOnly
Server = $repository/pacman
PACMAN
        "${root[@]}" install -m 644 "$work/bardwidth.conf" /etc/pacman.d/bardwidth.conf
        if ! pacman-conf --repo-list | grep -Fxq bardwidth; then
            printf '\nInclude = /etc/pacman.d/bardwidth.conf\n' | "${root[@]}" tee -a /etc/pacman.conf >/dev/null
        fi
        "${root[@]}" pacman -Syu --needed bardwidth/bardwidth
        ;;
esac

printf '\nBardwidth is installed. Open it from your app menu or run bardwidth in the terminal.\n'
