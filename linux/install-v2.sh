#!/usr/bin/env bash
# Fresh installations only. The original packages branch has a different signer.
set -euo pipefail
export LC_ALL=C

repository=https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/packages-v2
releases=https://github.com/HaytamElbouhmidi/Bardwidth/releases
fingerprint=3E2C2775ACAE767A7E5443103AA8E96A0330774F

fail() {
    printf 'Bardwidth installation stopped. %s\n' "$*" >&2
    exit 1
}

# Keep Git tags and signed update markers on the three-part Cargo version.
# All package builders call this same standalone installer to name their files.
package_version() {
    local major minor patch
    [[ $1 =~ ^(0|[1-9][0-9]{0,5})(\.(0|[1-9][0-9]{0,5})){2}$ ]] || fail 'Invalid release version.'
    IFS=. read -r major minor patch <<< "$1"
    if (( major > 2 || (major == 2 && (minor > 0 || patch >= 2)) )); then
        printf '%s.0\n' "$1"
    else
        printf '%s\n' "$1"
    fi
}

require_clean_system() {
    local root=$1 path
    local guidance="Existing Bardwidth files or repository settings found. Keep them intact and see https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/linux-v2.md"
    for path in "$root"/usr/{bin/bardwidth,lib/bardwidth,libexec/bardwidth,share/applications/bardwidth.desktop} \
                "$root"/etc/apt/{keyrings,preferences.d,sources.list.d}/bardwidth* \
                "$root"/etc/pki/rpm-gpg/RPM-GPG-KEY-Bardwidth* \
                "$root"/etc/yum.repos.d/bardwidth* "$root"/etc/pacman.d/bardwidth*; do
        [[ ! -e $path && ! -L $path ]] || fail "$guidance"
    done
    # Catch feed declarations under custom filenames as well.
    for path in "$root"/etc/apt/sources.list "$root"/etc/apt/sources.list.d/*.{list,sources} \
                "$root"/etc/dnf/dnf.conf "$root"/etc/yum.repos.d/*.repo \
                "$root"/etc/pacman.conf "$root"/etc/pacman.d/*.conf; do
        [[ -e $path || -L $path ]] || continue
        [[ -f $path && -r $path ]] || fail "Cannot inspect $path."
        if grep -iq bardwidth "$path"; then
            fail "$guidance"
        else
            [[ $? == 1 ]] || fail "Cannot read $path."
        fi
    done
}

detect_manager() {
    [[ $(uname -s) == Linux && $(uname -m) == x86_64 ]] || fail 'A Linux x86-64 desktop is required.'
    local glibc distro configured
    glibc=$(getconf GNU_LIBC_VERSION)
    [[ $glibc =~ ^glibc[[:space:]]+([0-9]+)\.([0-9]+) ]] &&
        (( BASH_REMATCH[1] > 2 || (BASH_REMATCH[1] == 2 && BASH_REMATCH[2] >= 35) )) ||
        fail 'glibc 2.35 or later is required.'
    # shellcheck disable=SC1091
    . /etc/os-release
    distro=" ${ID:-} ${ID_LIKE:-} "
    case "$distro" in
        *' debian '*|*' ubuntu '*) manager=apt; tools=(apt-get) ;;
        *' fedora '*) manager=dnf; tools=(dnf) ;;
        *' arch '*|*' cachyos '*|*' manjaro '*)
            manager=pacman
            tools=(pacman pacman-key pacman-conf)
            [[ -f /etc/pacman.conf && ! -L /etc/pacman.conf ]] || fail 'Review /etc/pacman.conf.'
            configured=$(pacman-conf --repo-list)
            [[ ${configured,,} != *bardwidth* ]] || fail 'Review the existing Bardwidth pacman repository.'
            ;;
        *) fail 'See the portable Linux installer for this distribution.' ;;
    esac
    for tool in sudo install "${tools[@]}"; do
        command -v "$tool" >/dev/null || fail "Install $tool first."
    done
}

fetch() {
    curl -qfsS --proto '=https' --max-time 60 --max-filesize 1048576 \
        --output "$work/${1##*/}" "$repository/$1"
}

verify_signature() {
    local status
    status=$(gpg --batch --no-auto-key-retrieve --status-fd 1 --verify "$@") ||
        fail "Invalid signature for $1."
    awk -v expected="$fingerprint" '
        $2 == "VALIDSIG" { count++; if ($NF == expected || $3 == expected) good = 1 }
        $2 ~ /^(EXPKEYSIG|EXPSIG|REVKEYSIG|BADSIG|ERRSIG)$/ { bad = 1 }
        END { exit !(good && count == 1 && !bad) }
    ' <<<"$status" || fail 'Unexpected or invalid signer.'
}

verify_feed() {
    local details actual latest
    export GNUPGHOME="$work/gnupg"
    (umask 077 && mkdir "$GNUPGHOME")
    fetch bardwidth-v2.asc
    details=$(gpg --batch --with-colons --show-keys "$work/bardwidth-v2.asc")
    actual=$(awk -F: '
        $1 == "sec" || $1 == "ssb" { exit 1 }
        $1 == "pub" { primary = 1 }
        primary && $1 == "fpr" { print $10; primary = 0 }
    ' <<<"$details")
    [[ $actual == "$fingerprint" ]] || fail 'The v2 signing key does not match the pinned primary fingerprint.'
    gpg --batch --import-options import-minimal --import "$work/bardwidth-v2.asc"
    gpg --batch --export "$fingerprint" > "$work/key.gpg"
    gpg --batch --armor --export "$fingerprint" > "$work/key.asc"

    fetch version.txt
    fetch version.txt.asc
    verify_signature "$work/version.txt.asc" "$work/version.txt"
    local version
    version=$(cat "$work/version.txt")
    package=$(package_version "$version")
    latest=$(curl -qfsSI --proto '=https' --max-time 30 --output /dev/null \
        --write-out '%{redirect_url}' "$releases/latest")
    [[ $latest == "$releases/tag/v$version" ]] || fail 'The signed feed does not match the latest stable release.'

    case "$manager" in
        apt)
            fetch apt/InRelease
            verify_signature "$work/InRelease"
            ;;
        dnf)
            fetch rpm/repodata/repomd.xml
            fetch rpm/repodata/repomd.xml.asc
            verify_signature "$work/repomd.xml.asc" "$work/repomd.xml"
            ;;
        pacman)
            fetch pacman/bardwidth-v2.db
            fetch pacman/bardwidth-v2.db.sig
            verify_signature "$work/bardwidth-v2.db.sig" "$work/bardwidth-v2.db"
            ;;
    esac
    printf 'Verified v%s and %s feed metadata with %s.\n' "$package" "$manager" "$fingerprint"
}

install_feed() {
    case "$manager" in
        apt)
            cat > "$work/bardwidth-v2.sources" <<APT
Types: deb
URIs: $repository/apt/
Suites: ./
Architectures: amd64
Signed-By: /etc/apt/keyrings/bardwidth-v2.gpg
APT
            cat > "$work/bardwidth-v2" <<'PIN'
Package: bardwidth
Pin: release o=Bardwidth
Pin-Priority: 500

Package: *
Pin: release o=Bardwidth
Pin-Priority: -1
PIN
            sudo install -Dm644 "$work/key.gpg" /etc/apt/keyrings/bardwidth-v2.gpg
            sudo install -Dm644 "$work/bardwidth-v2" /etc/apt/preferences.d/bardwidth-v2
            sudo install -Dm644 "$work/bardwidth-v2.sources" /etc/apt/sources.list.d/bardwidth-v2.sources
            sudo apt-get update -o APT::Update::Error-Mode=any
            sudo apt-get install "bardwidth=$package"
            ;;
        dnf)
            cat > "$work/bardwidth-v2.repo" <<RPM
[bardwidth-v2]
name=Bardwidth v2
baseurl=$repository/rpm/
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=file:///etc/pki/rpm-gpg/RPM-GPG-KEY-Bardwidth-v2
includepkgs=bardwidth
skip_if_unavailable=0
RPM
            sudo install -Dm644 "$work/key.asc" /etc/pki/rpm-gpg/RPM-GPG-KEY-Bardwidth-v2
            sudo install -Dm644 "$work/bardwidth-v2.repo" /etc/yum.repos.d/bardwidth-v2.repo
            sudo dnf --refresh install "bardwidth-$package-1.x86_64"
            ;;
        pacman)
            cat > "$work/bardwidth-v2.conf" <<PACMAN
[bardwidth-v2]
SigLevel = Required TrustedOnly
Server = $repository/pacman
PACMAN
            sudo pacman-key --add "$work/key.asc"
            sudo pacman-key --lsign-key "$fingerprint"
            sudo install -Dm644 "$work/bardwidth-v2.conf" /etc/pacman.d/bardwidth-v2.conf
            printf '\nInclude = /etc/pacman.d/bardwidth-v2.conf\n' | sudo tee -a /etc/pacman.conf >/dev/null
            sudo pacman -Syu --needed "bardwidth-v2/bardwidth=$package-1"
            ;;
    esac
}

main() {
    [[ $# == 2 ]] || fail 'Usage: bash install-v2.sh --check apt|dnf|pacman OR --install FULL_PRIMARY_FINGERPRINT OR --package-version X.Y.Z'
    case "$1" in
        --package-version)
            package_version "$2"
            return
            ;;
        --check)
            case "$2" in apt|dnf|pacman) manager=$2 ;; *) fail 'Use apt, dnf or pacman.' ;; esac
            ;;
        --install)
            [[ $2 == "$fingerprint" ]] || fail 'Compare the complete v2 fingerprint before installing.'
            (( EUID != 0 )) || fail 'Run as your desktop account. The installation uses sudo after verification.'
            detect_manager
            require_clean_system ''
            ;;
        *) fail 'Choose --check, --install or --package-version.' ;;
    esac
    work=$(mktemp -d)
    trap 'rm -rf -- "$work"' EXIT
    verify_feed
    if [[ $1 == --install ]]; then
        require_clean_system ''
        unset GNUPGHOME
        install_feed
    fi
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
    main "$@"
fi
