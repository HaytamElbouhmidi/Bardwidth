#!/usr/bin/env bash
# Bardwidth 0.6.0 | Build and verify a signed x86-64 RPM repository.
set -euo pipefail

if [[ $# -ne 4 ]]; then
    printf 'Usage\n  %s PORTABLE_TAR DISTRO_REPO_DIR VERSION FINGERPRINT\n' "$0" >&2
    exit 2
fi

artifact=$1
repo_dir=$2
version=$3
fingerprint=${4^^}
project_files=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

if [[ ! -s "$artifact" || ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    printf 'Provide the portable Linux archive and a version such as 0.6.0.\n' >&2
    exit 2
fi
if [[ ! "$fingerprint" =~ ^[A-F0-9]{40}$ || ! -d "${GNUPGHOME:-}" ]]; then
    printf 'Set GNUPGHOME to the imported signing keyring and provide its full fingerprint.\n' >&2
    exit 2
fi

for command in gpg rpmdb rpmkeys rpmbuild rpmsign createrepo_c; do
    if ! command -v "$command" >/dev/null; then
        printf 'Install %s before building the RPM repository.\n' "$command" >&2
        exit 2
    fi
done

key=$(gpg --batch --with-colons --fingerprint --list-secret-keys "$fingerprint" |
    awk -F: '$1 == "fpr" && !seen { print toupper($10); seen = 1 }')
if [[ "$key" != "$fingerprint" ]]; then
    printf 'The requested private signing key is unavailable in GNUPGHOME.\n' >&2
    exit 2
fi

public_version=$(bash "$project_files/install-v2.sh" --package-version "$version")
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
mkdir -p "$stage"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS,rpmdb}
install -m 0644 "$artifact" "$stage/SOURCES/Bardwidth-Linux-x64.tar.gz"
install -m 0644 "$project_files/bardwidth.desktop" "$stage/SOURCES/bardwidth.desktop"
install -m 0644 "$project_files/../assets/branding/bardwidth-256.png" "$stage/SOURCES/bardwidth.png"

rpmbuild -bb --target x86_64 \
    --define "_topdir $stage" \
    --define "bardwidth_version $public_version" \
    "$project_files/bardwidth.spec"

package="$stage/RPMS/x86_64/bardwidth-$public_version-1.x86_64.rpm"
test -s "$package"
rpm -qpl "$package" | grep -Fx '/usr/share/icons/hicolor/256x256/apps/bardwidth.png'
# Set both signing key macros for current and older RPM releases.
rpmsign --addsign \
    --define "_openpgp_sign gpg" \
    --define "_openpgp_sign_id $fingerprint" \
    --define "_gpg_name $fingerprint" \
    --define "_gpg_digest_algo sha256" \
    --define "_gpg_sign_cmd_extra_args --batch --no-tty" \
    --define "__gpg $(command -v gpg)" \
    "$package"

gpg --batch --armor --export "$fingerprint" > "$stage/signing-key.asc"
rpmdb --dbpath "$stage/rpmdb" --initdb
rpmkeys --dbpath "$stage/rpmdb" --import "$stage/signing-key.asc"
verification=$(LC_ALL=C rpmkeys --dbpath "$stage/rpmdb" --verbose --checksig "$package")
if ! grep -Eiq 'signature.*: OK$' <<<"$verification"; then
    printf 'The RPM signature could not be verified.\n' >&2
    exit 1
fi

mkdir -p "$repo_dir"
install -m 0644 "$package" "$repo_dir/"
createrepo_c --no-database --general-compress-type gz "$repo_dir"
metadata="$repo_dir/repodata/repomd.xml"
gpg --batch --yes --armor --detach-sign --digest-algo SHA256 --local-user "$fingerprint" \
    --output "$metadata.asc" "$metadata"
gpg --batch --verify "$metadata.asc" "$metadata"
printf 'Verified signed RPM and repository metadata in %s\n' "$repo_dir"
