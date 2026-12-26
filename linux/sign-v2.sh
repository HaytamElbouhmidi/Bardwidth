#!/usr/bin/env bash
# Invoked only by the main-only linux-signing-v2 environment.
set -euo pipefail
export LC_ALL=C
case "${FEED:?}" in apt|rpm|pacman) ;; *) exit 2 ;; esac
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$DIGEST" =~ ^[a-f0-9]{64}$ ]]
primary=3E2C2775ACAE767A7E5443103AA8E96A0330774F
signer=85A3CC6E7E8B32949B9D0621B8DDF60117CDAEB0
file=Bardwidth-Linux-x64.tar.gz
printf '%s  %s\n' "$DIGEST" "input/$file" | sha256sum --check
GNUPGHOME=$(mktemp -d)
export GNUPGHOME
trap 'gpgconf --kill gpg-agent || true; rm -rf -- "$GNUPGHOME"' EXIT
printf '%s\n' "${SIGNING_SUBKEY:?Missing signing subkey}" | gpg --batch --import
unset SIGNING_SUBKEY
# Secret primary must be absent. Only the dedicated signing subkey is allowed.
gpg --batch --with-colons --list-secret-keys | awk -F: -v primary="$primary" -v signer="$signer" '
    $1 == "sec" {p++; if ($15 != "#") exit 1}
    $1 == "ssb" {s++; if ($15 != "+") exit 1}
    $1 == "fpr" {n++; if ($10 != (n == 1 ? primary : signer)) exit 1}
    END {if (p != 1 || s != 1 || n != 2) exit 1}'
gpg --batch --dearmor --output "$GNUPGHOME/expected.gpg" linux/bardwidth-v2.asc
gpg --batch --export "$primary" | cmp - "$GNUPGHOME/expected.gpg"
"linux/package-$FEED.sh" "input/$file" "package-feed/$FEED" "$VERSION" "$primary"
if [[ "$FEED" == apt ]]; then
    printf '%s\n' "$VERSION" > package-feed/version.txt
    for path in package-feed/version.txt "input/$file"; do
        output="package-feed/${path##*/}.asc"
        gpg --batch --armor --detach-sign --digest-algo SHA256 --local-user "$signer!" --output "$output" "$path"
        gpgv --keyring "$GNUPGHOME/expected.gpg" "$output" "$path"
    done
fi
