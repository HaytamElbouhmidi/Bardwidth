#!/usr/bin/env bash
# Offline checks only. Replace networking and privileged operations with fixtures.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
bash -n "$here/install-v2.sh"
for script in package-apt package-rpm package-pacman publish-v2; do
    bash -n "$here/$script.sh"
done
# shellcheck source=install-v2.sh
. "$here/install-v2.sh"

base=$(realpath -e "${TMPDIR:-/tmp}")
sandbox=$(mktemp -d "$base/bardwidth-test.XXXXXXXX")
cleanup() {
    GNUPGHOME="$sandbox/keys" gpgconf --kill gpg-agent || true
    if [[ $(realpath -e "$sandbox") == "$base"/bardwidth-test.???????? ]]; then
        rm -rf -- "$sandbox"
    fi
}
trap cleanup EXIT

expect_failure() {
    if ( "$@" ) >"$sandbox/failure.log" 2>&1; then
        printf 'Expected refusal of %s\n' "$*" >&2
        exit 1
    fi
}

require_clean_system "$sandbox"
for file in etc/apt/keyrings/bardwidth.gpg etc/pki/rpm-gpg/RPM-GPG-KEY-Bardwidth \
            etc/pacman.d/bardwidth.conf usr/bin/bardwidth etc/apt/sources.list.d/bardwidth-v2.sources; do
    root=$(mktemp -d "$sandbox/root.XXXXXXXX")
    install -Dm644 /dev/null "$root/$file"
    expect_failure require_clean_system "$root"
done
for file in etc/apt/sources.list.d/renamed.list etc/yum.repos.d/other.repo etc/pacman.conf; do
    root=$(mktemp -d "$sandbox/root.XXXXXXXX")
    mkdir -p "$root/${file%/*}"
    printf '[Bardwidth]\n' > "$root/$file"
    expect_failure require_clean_system "$root"
done
expect_failure main --install 7D3115D8C32C295E797A1089913D52A2451D1D12
for marker in 0.25.0 1.0.1 2.0.1; do
    [[ $(bash "$here/install-v2.sh" --package-version "$marker") == "$marker" ]]
done
for marker in 2.0.2 2.0.10 2.1.0 3.0.0; do
    [[ $(bash "$here/install-v2.sh" --package-version "$marker") == "$marker.0" ]]
done
expect_failure bash "$here/install-v2.sh" --package-version 2.0.2.0
expect_failure bash "$here/install-v2.sh" --package-version 2.0.02

export GNUPGHOME="$sandbox/keys"
(umask 077 && mkdir "$GNUPGHOME")
[[ $repository == 'https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/packages-v2' ]]
[[ $fingerprint != '7D3115D8C32C295E797A1089913D52A2451D1D12' ]]
[[ $(gpg --batch --with-colons --show-keys "$here/bardwidth-v2.asc" |
    awk -F: '$1 == "pub" {p=1} p && $1 == "fpr" {print $10; p=0}') == "$fingerprint" ]]

# Keep the private test key outside each installer's verification directory.
gpg --batch --pinentry-mode loopback --passphrase '' --quick-generate-key \
    'Disposable Bardwidth installer test' ed25519 cert 1d
fingerprint=$(gpg --batch --with-colons --list-keys | awk -F: '$1 == "fpr" {print $10}')
gpg --batch --pinentry-mode loopback --passphrase '' --quick-add-key "$fingerprint" ed25519 sign 1d
make_feed() {
    local GNUPGHOME="$sandbox/keys"
    feed="$sandbox/feed-$1"
    mkdir "$feed"
    gpg --batch --armor --export "$fingerprint" > "$feed/bardwidth-v2.asc"
    printf '%s\n' "$1" > "$feed/version.txt"
    gpg --batch --armor --detach-sign "$feed/version.txt"
    gpg --batch --clearsign --output "$feed/InRelease" "$feed/version.txt"
    cp "$feed/version.txt" "$feed/repomd.xml"
    cp "$feed/version.txt.asc" "$feed/repomd.xml.asc"
    cp "$feed/version.txt" "$feed/bardwidth-v2.db"
    cp "$feed/version.txt.asc" "$feed/bardwidth-v2.db.sig"
    latest_tag=v$1
}

fetch() { cp "$feed/${1##*/}" "$work/"; }
curl() { printf '%s/tag/%s' "$releases" "$latest_tag"; }
sudo() { printf '%s\n' "$*" >> "$work/actions"; cat >/dev/null; }
check_feed() {
    work=$(mktemp -d "$sandbox/verify.XXXXXXXX")
    verify_feed
}

check_install() {
    local expected=$1
    check_feed
    [[ ! -e $work/actions ]]
    install_feed < /dev/null
    case "$manager" in
        apt)
            grep -Fxq "apt-get install bardwidth=$expected" "$work/actions"
            grep -Fxq 'Signed-By: /etc/apt/keyrings/bardwidth-v2.gpg' "$work/bardwidth-v2.sources"
            grep -Fxq 'Pin-Priority: -1' "$work/bardwidth-v2"
            ;;
        dnf)
            grep -Fxq "dnf --refresh install bardwidth-$expected-1.x86_64" "$work/actions"
            grep -Fxq 'gpgcheck=1' "$work/bardwidth-v2.repo"
            grep -Fxq 'repo_gpgcheck=1' "$work/bardwidth-v2.repo"
            grep -Fxq 'includepkgs=bardwidth' "$work/bardwidth-v2.repo"
            ;;
        pacman)
            grep -Fxq "pacman -Syu --needed bardwidth-v2/bardwidth=$expected-1" "$work/actions"
            grep -Fxq 'SigLevel = Required TrustedOnly' "$work/bardwidth-v2.conf"
            grep -Fxq "pacman-key --lsign-key $fingerprint" "$work/actions"
            ;;
    esac
}

make_feed 2.0.2
for manager in apt dnf pacman; do
    check_install 2.0.2.0
done
latest_tag=v2.0.2.0 expect_failure check_feed
make_feed 1.0.0
for manager in apt dnf pacman; do
    check_install 1.0.0
done

latest_tag=v1.0.1 expect_failure check_feed
printf 'changed\n' >> "$feed/bardwidth-v2.db"
expect_failure check_feed
manager=apt
printf '1.0.1\n' > "$feed/version.txt"
latest_tag=v1.0.1 expect_failure check_feed
printf '1.0.0\n' > "$feed/version.txt"
cat "$here/bardwidth.asc" >> "$feed/bardwidth-v2.asc"
expect_failure check_feed
cp "$here/bardwidth.asc" "$feed/bardwidth-v2.asc"
expect_failure check_feed
printf 'Bardwidth v2 installer checks passed.\n'
