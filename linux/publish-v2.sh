#!/usr/bin/env bash
# Publish a complete signed snapshot to the separate v2 feed.
set -euo pipefail
export LC_ALL=C

[[ $# == 3 ]] || { printf 'Usage: %s PACKAGE_FEEDS VERSION LINUX_ARCHIVE\n' "$0" >&2; exit 2; }
[[ -d $1 && ! -L $1 && -f $3 && ! -L $3 && -s $3 ]]
[[ -d $1/apt && -d $1/rpm && -d $1/pacman ]]
packages=$(realpath -e -- "$1")
version=$2
archive=$(realpath -e -- "$3")
version_pattern='^(0|[1-9][0-9]{0,5})(\.(0|[1-9][0-9]{0,5})){2}$'
[[ $version =~ $version_pattern && ${archive##*/} == Bardwidth-Linux-x64.tar.gz ]] || exit 2
resources=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
branch=refs/heads/packages-v2

# Use the same isolated key and signature checks as a new client.
key=$resources/bardwidth-v2.asc
[[ -f $key && ! -L $key && -f $resources/install-v2.sh && ! -L $resources/install-v2.sh ]]
# shellcheck source=install-v2.sh
. "$resources/install-v2.sh"
public_version=$(package_version "$version")
[[ $fingerprint == 3E2C2775ACAE767A7E5443103AA8E96A0330774F ]]
unexpected=$(find "$packages" \( -name '.*' -o \( ! -type d ! -type f \) \) -print -quit)
[[ -z $unexpected ]] || { printf 'Unexpected package entry %s\n' "$unexpected" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export GNUPGHOME="$work/gnupg"
(umask 077 && mkdir "$GNUPGHOME")
actual=$(gpg --batch --with-colons --show-keys "$key" | awk -F: '
    $1 == "sec" || $1 == "ssb" { exit 1 }
    $1 == "pub" { primary = 1 }
    primary && $1 == "fpr" { print $10; primary = 0 }
')
[[ $actual == "$fingerprint" ]] || { printf 'Unexpected v2 key.\n' >&2; exit 1; }
gpg --batch --import-options import-minimal --import "$key"

feed=$work/feed
mkdir "$feed"
cp -R -- "$packages"/{apt,rpm,pacman} "$feed/"
install -m 644 "$packages"/{version.txt,version.txt.asc,Bardwidth-Linux-x64.tar.gz.asc} "$key" "$feed/"
install -m 755 "$resources/install-v2.sh" "$feed/"

verify_signature "$feed/version.txt.asc" "$feed/version.txt"
printf '%s\n' "$version" | cmp - "$feed/version.txt"
verify_signature "$feed/Bardwidth-Linux-x64.tar.gz.asc" "$archive"
tar -xOzf "$archive" Bardwidth-Linux-x64/version.txt | cmp - "$feed/version.txt"

verify_signature "$feed/apt/InRelease"
verify_signature "$feed/apt/Release.gpg" "$feed/apt/Release"
[[ -s $feed/apt/bardwidth_${public_version}_amd64.deb ]]
verify_signature "$feed/rpm/repodata/repomd.xml.asc" "$feed/rpm/repodata/repomd.xml"
[[ -s $feed/rpm/bardwidth-$public_version-1.x86_64.rpm ]]
pkg=$feed/pacman/bardwidth-$public_version-1-x86_64.pkg.tar.zst
verify_signature "$pkg.sig" "$pkg"
for kind in db files; do
    file=$feed/pacman/bardwidth.$kind
    verify_signature "$file.sig" "$file"
    # GitHub raw URLs need actual file content for the database aliases.
    for suffix in '' .sig; do
        cmp "$file$suffix" "$file.tar.gz$suffix"
        install -m 644 "$file$suffix" "$feed/pacman/bardwidth-v2.$kind$suffix"
    done
done

# Fetch only the new feed and verify its signed version before advancing it.
parents=()
if git ls-remote --exit-code origin "$branch" >/dev/null; then
    git fetch --no-tags --depth=1 origin "$branch"
    parent=$(git rev-parse --verify 'FETCH_HEAD^{commit}')
    git show "$parent:version.txt" > "$work/previous"
    git show "$parent:version.txt.asc" > "$work/previous.asc"
    verify_signature "$work/previous.asc" "$work/previous"
    previous=$(cat "$work/previous")
    [[ $previous =~ $version_pattern ]]
    printf '%s\n' "$previous" | cmp - "$work/previous"
    if [[ $previous == "$version" ]]; then
        git show "$parent:Bardwidth-Linux-x64.tar.gz.asc" > "$work/archive.asc"
        verify_signature "$work/archive.asc" "$archive"
        printf 'The v2 feed already contains v%s.\n' "$public_version"
        exit 0
    fi
    [[ $(printf '%s\n' "$previous" "$version" | sort -V | tail -1) == "$version" ]] ||
        { printf 'Refusing to downgrade v%s to v%s.\n' "$(package_version "$previous")" "$public_version" >&2; exit 1; }
    parents=(-p "$parent")
else
    # ls-remote returns 2 for no matching ref. A network or auth error must stop.
    [[ $? == 2 ]] || exit 1
fi

# An isolated index keeps the source checkout and the original feed untouched.
git_dir=$(git rev-parse --absolute-git-dir)
tree=$(
    export GIT_INDEX_FILE="$work/index" GIT_DIR="$git_dir" GIT_WORK_TREE="$feed"
    cd "$feed" || exit 1
    git -c core.autocrlf=false add --force --all -- . || exit 1
    git write-tree
)
commit=$(git -c user.name='github-actions[bot]' \
    -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
    commit-tree "$tree" "${parents[@]}" -m "Publish signed Bardwidth v$public_version Linux packages (v2)")
# A newer stable release can appear while package signatures and the previous feed are checked.
python3 "$resources/verify_v2_release.py" --recheck
git push origin "$commit:$branch"
