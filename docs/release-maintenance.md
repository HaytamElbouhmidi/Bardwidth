# Bardwidth release maintenance

Version 1.0.0

## Portable Linux installation and updates

The current rootless installation path is `linux/install-portable.py`. It installs the verified official Linux archive into `~/.local/opt/Bardwidth` and creates a separate desktop launcher for the current account. It refuses an existing application folder or launcher. Saved settings and the music library remain in the existing user state directory.

Portable releases from v0.18.0 provide **Settings > Updates**, which versions before v0.21.0 call **App updates**. **Check for updates** is manual. Startup checks are off by default and require the saved opt-in. **Update and restart** downloads the selected stable release only after that action. Linux releases through v0.17.1 need the current portable installation once before they can use this update path.

### Explicit migration from the original system package

The v0.19.0 installer provides `--migrate-package` for an existing original APT, RPM or pacman installation. Run it under the normal desktop account after closing Bardwidth. It recognizes the protected system desktop entry, wrapper and original application directory. Customized layouts require manual review. The migration never writes to the package's application files, package database, repository configuration or trusted key.

A fresh migration downloads the current official archive, verifies its release digest and strict portable contract, and installs it into `~/.local/opt/Bardwidth`. It creates `$XDG_DATA_HOME/applications/bardwidth.desktop`, defaulting to `~/.local/share/applications/bardwidth.desktop`. That user entry has the same desktop file ID as the original system entry. The user entry takes precedence for that account under the [Desktop Entry specification](https://specifications.freedesktop.org/desktop-entry/latest/file-naming.html). `/usr/bin/bardwidth` continues to invoke the package.

An existing portable installation can be selected without replacing its files when it has safe user-owned directories, all expected bounded regular resources, a matching supported version and marker, the expected executable architecture, pinned recognition model hashes and an exact installer-generated launcher. The migration moves that existing launcher from `bardwidth-portable.desktop` to `bardwidth.desktop`. It refuses a marker-only tree, missing resources, symlinks, shared write access, custom launchers and target collisions. This reuses the account's existing portable executable. It does not establish a new publisher signature for it.

`--restore-package-launcher` reverses the menu selection. It recognizes the original package again and moves only the exact generated user launcher to `bardwidth.desktop.portable-backup`. This inactive backup preserves the portable launcher and lets the package entry become visible again. It refuses a preexisting backup. A subsequent `--migrate-package` can move that backup into place again after validation. Both directions use an exclusive atomic rename and sync the containing directory. Application files, music and saved state remain unchanged by either launcher move.

The portable copy reads the same saved user state and uses native updates from then on. Automatic checks remain opt-in. The installed system package still belongs to its package manager, and its frozen signing identity is retained. Restoring the old menu entry does not restore an older copy of saved state.

Existing installations through v0.17.1 do not gain a native updater by rerunning the fresh installer over their files. If an old or incomplete tree occupies the destination, the error explains how to close Bardwidth, move the application directory and its launcher to separate backup names, and rerun the installer. Saved data stays in its original state directory. The manual alternative is a new empty portable folder and an explicit launcher change.

The Python suite checks fresh migration, selection of an existing portable copy, reversal and reactivation, exact preservation of the package, key, repository and saved library, and refusal of custom or colliding launchers and unsafe installed resources. These tests use disposable directories. They do not remove a real package or change a desktop account's menu.

### Portable release contract

The updater accepts only the exact `Bardwidth-Linux-x64.tar.gz` asset from a newer stable release in the official `HaytamElbouhmidi/Bardwidth` repository. HTTPS authenticates the connection to GitHub. Release metadata must provide the expected asset URL, a bounded nonzero byte count, and a SHA-256 digest. Downloads are size checked and hashed before extraction. Redirects are limited to GitHub release storage.

The archive has one `Bardwidth-Linux-x64` root. It contains the Linux executable and launcher, README, license notices, both recognition models, allowed documentation files, and these identity files:

```text
version.txt
portable-update.json
```

`version.txt` contains the exact release version followed by a newline. The marker is generated from Cargo metadata and has this schema:

```json
{"format":1,"product":"Bardwidth","distribution":"portable-linux-x64","version":"0.19.0"}
```

The validator rejects links, special files, repeated or unsupported paths, unknown marker fields, mismatched versions, an executable with the wrong ELF architecture, and oversized archive contents. It assigns known file permissions instead of trusting archive modes. The updater accepts user-owned writable portable folders and rejects system-managed installation paths. It never requests elevated privileges or changes package-manager trust.

### Portable recovery

The replacement is staged on the same filesystem as the installed application. A durable journal records the expected original and replacement files. A complete copy of the previous executable is verified and atomically published as `bardwidth-recovery` before the application closes. The worker waits for the previous process to finish saving its state, retains original files during replacement, and launches the new build.

The replacement confirms startup after its native window has rendered. The worker keeps the previous files until that confirmation. A failed or timed-out startup restores the previous version. A later ordinary launch also recovers an interrupted transaction. If the interruption left `bardwidth-bin` unavailable, run the retained helper from the portable folder:

```bash
./bardwidth-recovery
```

Keep that folder intact during recovery. A changed installed file or invalid recovery record is preserved for inspection instead of being overwritten. A preparation that never began replacement can be discarded without undoing user edits to the installed files.

The full unit suite covers rollback, interrupted replacement, startup confirmation from real child processes, failed and hung startup, recovery-record validation, archive validation, and installation locking. Release packaging also passes the exact built archive through the native validator and the fresh portable-installer tests. These gates complement the existing Windows update and compatibility checks.

Portable update metadata and checksums are independent of the signed APT, RPM and pacman feeds described below. The portable route leaves those feeds and their pinned public key intact.

## Recognition model maintenance

`.gitattributes` marks both OCR dictionaries and ONNX assets with `-text`. Their SHA-256 pins cover exact upstream bytes, so checkout newline conversion, including Windows `autocrlf`, must not rewrite them. Keep dictionary order, UTF-8 bytes and LF endings unchanged. Update assets and reviewed pins together only for an intentional model revision.

The v0.19.0 packaging configuration uses the unchanged official PP-OCRv6 tiny ONNX model as `vision/text-recognition.onnx`, with the original Robert Knight detector at `vision/text-detection.onnx`. The unchanged English PP-OCRv5 mobile ONNX model is embedded from `assets/models/en-ppocrv5-rec.onnx` for bounded retries of queue text and sparse racing banners. The archives still contain exactly two external model filenames, preserving the existing Windows and Linux updater file contracts.

`windows/store-assets.json` records the exact external and embedded model sizes, SHA-256 values, and pinned upstream recognition revisions. Both desktop packaging jobs and Store packaging use those external download pins. `tools/gameplay/fetch.py --models` fetches the same v0.19.0 pair for reproduction. The application verifies model bytes before loading. Attribution, upstream configurations, dictionaries and the complete PaddleOCR Apache 2.0 license are recorded in [THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md). The detector retains its separate CC BY-SA 4.0 notice.

The portable installer selects fixed model pins by the requested release family. v0.18.x accepts the original 9,713,177-byte recognizer with SHA-256 `86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5`. v0.19.x through v0.25.x and v1.0.x accept the 4,462,639-byte v6 recognizer with SHA-256 `9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6`. Both require the same 2,499,479-byte detector. Fresh installation and validation of an existing portable copy use the same version-specific size and hash checks. This lets the installer on main install or migrate v0.18 as well as later releases. A new release raises the version in `Cargo.toml`, `linux/install-portable.py` and `windows/store-assets.json` together, and the installer tests compare all three. Unknown release families and model substitutions are rejected until their pins receive an explicit maintenance update.

From v0.18.0, `src/game_text/detector_model.rs` adapts the verified detector in memory from a spatial shape of 800 rows by 600 columns to 384 rows by 640 columns. It adjusts the twelve corresponding INT64 crop endpoints. Learned weights, biases, operator attributes and classification thresholds remain unchanged, and the original detector file is never rewritten.

The adapter rejects an unexpected model layout. Its tests verify the exact permitted edits and compare every other model field represented by RTen, including operator nodes, tensor attributes, opset imports and metadata. Desktop and Store packaging run the retained-tensor check against the actual packaged detector. The v0.19.0 model replacement may ship only after its integrated corpus and asynchronous Reader gates pass. Model loading, original-image recognition, current capture timestamps and fresh-reader latency remain separate validation gates. Packaging preparation or model-byte preservation alone does not establish recognition accuracy or latency. Historical reports retain the original model hashes for the versions they measured.

## Linux package updates

Desktop release downloads and signed Linux package feeds are separate release outputs. A desktop release can pass while APT, pacman and DNF still offer an older version. The workflow now reports a missing signing key as a warning and puts the blocked feed status in its run summary.

Package construction is still checked when the production key is missing. The release workflow creates a disposable signing key inside each packaging job, builds and verifies the three package formats, and discards that key. Those test packages never advance the trusted `packages` branch. The desktop release waits for these packaging checks.

The existing public package identity is:

```text
7D3115D8C32C295E797A1089913D52A2451D1D12
```

Keep that identity when restoring updates. Existing installations trust it. A replacement key needs an explicit trust migration before those installations can accept it.

### Restore the existing signing setup

Existing installations trust the fingerprint above. The repository contains only the public key. If the original private key and its backups are unavailable, use [portable Linux updates](#portable-linux-installation-and-updates) and plan the [separate feed migration](#replace-a-lost-private-key). A newly generated key cannot sign for the old identity.

1. On the trusted computer that holds the original key, check the public file and local secret key. Both primary fingerprints must match the value above. A public key alone or an offline stub such as `sec#` is insufficient.

```bash
gpg --show-keys --fingerprint linux/bardwidth.asc
gpg --list-secret-keys --fingerprint 7D3115D8C32C295E797A1089913D52A2451D1D12
```

2. Confirm that the key is dedicated to this feed, backed up securely and usable by unattended GnuPG in a clean keyring. The workflow has no passphrase input. If the key needs a passphrase or hardware token, stop and arrange a compatible protected signing workflow. Keep its existing protection in place.
3. Review access to the repository and workflows before sharing signing authority. On the trusted computer, authenticate the GitHub CLI as a maintainer and run this Bash block only when ready to set or replace the encrypted Actions secret `BARDWIDTH_SIGNING_KEY`. It checks the export before writing and passes it to [GitHub CLI](https://cli.github.com/manual/gh_secret_set) through standard input. Never paste private material into chat, an issue, logs or a commit.

```bash
(
  set +x
  set -euo pipefail
  fingerprint=7D3115D8C32C295E797A1089913D52A2451D1D12
  gh auth status --hostname github.com
  signing_key=$(gpg --armor --export-secret-keys "$fingerprint")
  [[ "$signing_key" == "-----BEGIN PGP PRIVATE KEY BLOCK-----"* ]]
  printf '%s\n' "$signing_key" |
    gh secret set BARDWIDTH_SIGNING_KEY --repo HaytamElbouhmidi/Bardwidth
  unset signing_key
)
```

4. When ready to publish the feeds, open [Repair Linux update feeds](https://github.com/HaytamElbouhmidi/Bardwidth/actions/workflows/linux-feed-repair.yml). Choose **Run workflow**, select `main` and enter the exact tag from the [published stable release](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest). A pull request version or unpublished tag will fail. Only use a reviewed, trusted tag because its packaging scripts run with access to the signing key.
5. Check the **release-archive**, **packages** (APT, RPM and pacman) and **publish** jobs, then [test the installed updates](#verify-an-installed-update) on disposable systems. The publish job changes the live feeds.

The repair workflow downloads the already published Linux archive, checks GitHub's SHA-256 asset digest, builds each distro package from that archive and verifies the pinned signing identity. The publisher verifies the APT, RPM and pacman repository signatures before advancing the `packages` branch. It rejects version downgrades.

The workflow does not rebuild or replace the desktop release. It does not disable package signature verification.

### Replace a lost private key

**Status: planned, not executed.** No replacement identity has been created or published, and no existing installation has been migrated. The system-package installer and repair workflow still require the original fingerprint. Uploading a different key to `BARDWIDTH_SIGNING_KEY` does not make those paths ready for a replacement identity.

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

The [v0.18.0 desktop release run](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49140150237) completed its package construction and validation jobs while production feed publication was skipped. The original `BARDWIDTH_SIGNING_KEY` remained unavailable, and the signed feed remained at v0.9.0. The original restoration workflow is ready if that key is found. Otherwise, the replacement identity and explicit trust migration above must be implemented, reviewed and verified before system updates can resume for migrated clients. Neither signing recovery path has completed.

The explicit package-to-portable migration is the available user-level upgrade path. It gives the account a current portable application with native future updates while preserving the existing package trust. It does not claim that the system package was upgraded or that its feed has resumed. The legacy system installer continues to reject an out-of-date feed before making repository changes.
