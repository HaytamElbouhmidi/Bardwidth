#!/usr/bin/env bash
# Bardwidth v0.14.0 | Verify and publish signed Linux system update feeds.
set -euo pipefail
export LC_ALL=C

[[ $# == 2 ]] || { printf 'Usage: %s PACKAGE_FEEDS VERSION\n' "$0" >&2; exit 2; }
packages=$(realpath -e -- "$1")
version=$2
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 2
resources=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
work=$(mktemp -d)
feed=$work/feed
cleanup() {
    if [[ -d $feed ]]; then
        git worktree remove --force "$feed" >/dev/null 2>&1 || true
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT

gpg --batch --dearmor --output "$work/bardwidth.gpg" "$resources/bardwidth.asc"
gpgv --keyring "$work/bardwidth.gpg" "$packages/apt/InRelease"
gpgv --keyring "$work/bardwidth.gpg" "$packages/rpm/repodata/repomd.xml.asc" "$packages/rpm/repodata/repomd.xml"
gpgv --keyring "$work/bardwidth.gpg" "$packages/pacman/bardwidth.db.sig" "$packages/pacman/bardwidth.db"

if git ls-remote --exit-code origin refs/heads/packages >/dev/null; then
    git fetch origin refs/heads/packages
    git worktree add --detach "$feed" FETCH_HEAD
    previous=$(cat "$feed/version.txt")
    [[ $previous =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
    [[ $(printf '%s\n' "$version" "$previous" | sort -V | tail -1) == "$version" ]]
    if [[ $previous == "$version" ]]; then
        printf 'Signed feeds already contain Bardwidth %s.\n' "$version"
        exit 0
    fi
else
    git worktree add --detach "$feed" HEAD
    git -C "$feed" switch --orphan packages
fi

cp -a "$packages"/. "$feed/"
install -m 755 "$resources/install.sh" "$feed/"
install -m 644 "$resources/bardwidth.asc" "$feed/"
printf '%s\n' "$version" > "$feed/version.txt"
git -C "$feed" add apt rpm pacman install.sh bardwidth.asc version.txt
git -C "$feed" -c user.name='github-actions[bot]' \
    -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
    commit -m "Publish signed Bardwidth v$version Linux packages"
git -C "$feed" push origin HEAD:refs/heads/packages
