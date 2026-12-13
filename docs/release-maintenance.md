# Bardwidth release maintenance

Version 0.14.0

## Linux package updates

Desktop release downloads and signed Linux package feeds are separate release outputs. A desktop release can pass while APT, pacman and DNF still offer an older version. The workflow now reports a missing signing key as a warning and puts the blocked feed status in its run summary.

Package construction is still checked when the production key is missing. The release workflow creates a disposable signing key inside each packaging job, builds and verifies the three package formats, and discards that key. Those test packages never advance the trusted `packages` branch. The desktop release waits for these packaging checks.

The existing public package identity is:

```text
7D3115D8C32C295E797A1089913D52A2451D1D12
```

Keep that identity when restoring updates. Existing installations trust it. A replacement key cannot update those installations without an explicit trust migration.

### Restore the existing signing setup

1. Locate the original private key or a backup for the fingerprint above. The public file `linux/bardwidth.asc` cannot recreate the private key.
2. On the trusted computer that holds the key, confirm that GnuPG lists its secret part.
3. Save that existing key directly to the repository's encrypted Actions secret named `BARDWIDTH_SIGNING_KEY`. Do not paste private key material into an issue, commit, log or chat.
4. Run **Actions > Repair Linux update feeds > Run workflow** and enter the current published tag, for example `v0.14.0`.

For an authenticated GitHub CLI on the computer holding the key:

```bash
gpg --list-secret-keys 7D3115D8C32C295E797A1089913D52A2451D1D12
gpg --armor --export-secret-keys 7D3115D8C32C295E797A1089913D52A2451D1D12 |
  gh secret set BARDWIDTH_SIGNING_KEY --repo HaytamElbouhmidi/Bardwidth
gh workflow run linux-feed-repair.yml --repo HaytamElbouhmidi/Bardwidth \
  --field release_tag=v0.14.0
```

The repair workflow downloads the already published Linux archive, checks GitHub's SHA-256 asset digest, builds each distro package from that archive and verifies the pinned signing identity. The publisher verifies the APT, RPM and pacman repository signatures before advancing the `packages` branch. It rejects version downgrades.

The workflow does not rebuild or replace the desktop release. It does not disable package signature verification.

### Verify an installed update

Use a disposable machine or container for each supported package manager. Install the previous signed package, refresh the configured Bardwidth feed and update through the normal package manager. Confirm the installed version with `dpkg-query -W bardwidth`, `pacman -Q bardwidth` or `rpm -q bardwidth`.

Record the prior version, new version, distro version, successful signature validation and launch result in the release notes. A syntax check or package build alone does not establish that an installed client can update successfully.

### Current recovery dependency

The release environment checked for v0.13.0 did not have `BARDWIDTH_SIGNING_KEY`. The production feed remained at v0.9.0. This recovery workflow is ready for the original key, but the feed is not repaired until the signing and publishing run succeeds.
