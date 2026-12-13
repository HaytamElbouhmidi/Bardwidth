# Bardwidth release maintenance

Version 0.14.0

## Linux package updates

Desktop release downloads and signed Linux package feeds are separate release outputs. A desktop release can pass while APT, pacman and DNF still offer an older version. The workflow now reports a missing signing key as a warning and puts the blocked feed status in its run summary.

Package construction is still checked when the production key is missing. The release workflow creates a disposable signing key inside each packaging job, builds and verifies the three package formats, and discards that key. Those test packages never advance the trusted `packages` branch. The desktop release waits for these packaging checks.

The existing public package identity is:

```text
7D3115D8C32C295E797A1089913D52A2451D1D12
```

Keep that identity when restoring updates. Existing installations trust it. A replacement key needs an explicit trust migration before those installations can accept it.

### Restore the existing signing setup

This path is available only if the original private key or a usable backup is found. No backup is currently available to the maintainer.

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

### Replace a lost private key

**Status: planned, not executed.** No replacement identity has been created or published, and no existing installation has been migrated. The current installer and repair workflow still require the original fingerprint. Uploading a different key to `BARDWIDTH_SIGNING_KEY` does not make those paths ready for a replacement identity.

If the original private key cannot be found, create a new signing identity and publish a separately identified feed, for example `packages-v2`. Keep the existing `packages` branch, its public key and its signed packages intact. Existing clients can keep their current installation and trust configuration while they decide whether to migrate. They will not receive new releases from the frozen feed.

The replacement procedure is:

1. On the maintainer's trusted PC, create a persistent signing identity with GnuPG. Record the complete primary fingerprint. Make an encrypted offline backup of the private key and its recovery material, then verify that the backup can be restored in an isolated keyring before uploading any signing material to Actions. Keep the backup separate from GitHub. A disposable CI test key is not a production identity.
2. Prepare the replacement feed, installer and workflow together. Use a separate public-key file, repository URL and Actions secret, such as `BARDWIDTH_SIGNING_KEY_V2`. Keep the original restoration workflow tied to the original key. If CI uses a signing subkey, verify that every package format validates its relationship to the pinned primary fingerprint and that signing works without an interactive prompt. Keep private key material on the trusted PC, in the encrypted backup and in the configured secret, never in source, release assets, logs or chat.
3. Commit the replacement public key and its full fingerprint for review. Publish that fingerprint and the migration instructions in the official Bardwidth release notes. Update every fingerprint check used by the replacement installer, signing jobs and publisher in the same reviewed change. The current checks are in `linux/install.sh`, `.github/workflows/windows.yml`, `.github/workflows/linux-feed-repair.yml` and `linux/publish-feeds.sh`, with the public key in `linux/bardwidth.asc`. Implement separate replacement paths or explicit migration logic without silently changing the identity behind the existing trusted feed.
4. Build and verify the APT, RPM and pacman outputs using the replacement identity before publishing the new feed. Preserve the current release-asset digest checks, expected-fingerprint checks, repository signature checks and version-downgrade rejection. A valid new signature proves possession of the new key. It does not establish continuity with the unavailable old key.
5. Publish a one-time, reviewed reinstall or trust-bootstrap procedure for existing users. It must show the old and new fingerprints and feed URLs, explain the trust change, and verify the downloaded key against the exact new fingerprint. Users should obtain this procedure from the official release and review the published identity before accepting it. Ordinary updates from the old feed cannot perform this transition on their own.
6. Test the transition on an existing installation of each supported package manager. Confirm that the unmodified client rejects the new signer, the reviewed migration accepts only the intended signer, and the normal package manager then installs the new version while preserving Bardwidth's saved settings and library. Publish the observed results before recommending the migration.

The migration installer must recognize the exact existing Bardwidth configuration before replacing or disabling it. Back up that configuration and retain its public key. Stop for manual review when a user has customized the repository settings. Prepare the new configuration separately and restore the previous configuration if repository validation fails. Do not remove the old feed remotely to force clients into a new trust decision.

| Package manager | Replacement configuration and required checks |
| --- | --- |
| APT | Use a distinct key file under `/etc/apt/keyrings`, a replacement feed URL and an explicit `Signed-By` reference. Retain the Bardwidth-only package pin. The [APT authentication documentation](https://manpages.debian.org/trixie/apt/apt-secure.8.en.html) describes repository signature verification and local key files. |
| DNF | Use a distinct repository ID and key file. Keep `gpgcheck=1`, `repo_gpgcheck=1` and `includepkgs=bardwidth`. Verify package and repository metadata signatures. The [DNF configuration reference](https://dnf.readthedocs.io/en/latest/conf_ref.html) documents the separate checks and key storage. |
| pacman | Use a distinct repository entry and the replacement feed URL. Verify the full fingerprint before importing and locally signing the new key. Keep `SigLevel = Required TrustedOnly`. The [pacman-key manual](https://man.archlinux.org/man/pacman-key.8.en) describes import, fingerprint inspection and local trust. |

Never use `trusted=yes`, `--nogpgcheck` or `SigLevel = Never` to make the migration pass. Future planned key rotation should introduce the next trusted key while the current signer is still available. That future mechanism cannot replace the explicit trust bootstrap required after this key loss.

### Verify an installed update

Use a disposable machine or container for each supported package manager. Install the previous signed package, refresh the configured Bardwidth feed and update through the normal package manager. Confirm the installed version with `dpkg-query -W bardwidth`, `pacman -Q bardwidth` or `rpm -q bardwidth`.

Record the prior version, new version, distro version, successful signature validation and launch result in the release notes. A syntax check or package build alone does not establish that an installed client can update successfully.

### Current recovery dependency

The release environment checked for v0.13.0 did not have `BARDWIDTH_SIGNING_KEY`. The production feed remained at v0.9.0. The original restoration workflow is ready if that key is found. Otherwise, the replacement identity and explicit trust migration above must be implemented, reviewed and verified before system updates can resume for migrated clients. Neither recovery path has completed. Use the portable Linux archive while package-feed recovery is pending.
