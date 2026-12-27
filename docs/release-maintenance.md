# Bardwidth release maintenance

## Publish a stable release

Starting with **2.0.2.0**, the Windows and Linux apps, GitHub release title, Linux packages and [Store package](windows-publishing.md#reserved-product-identity) use the same four-part version. For example, version 2.0.3.0 uses Cargo version `2.0.3` and GitHub tag `v2.0.3`. Older portable updaters expect three-part versions.

### Keep the logo consistent

The [rounded five-bar SVG](../assets/branding/bardwidth.svg) is the source for the sidebar, window, Windows executable, Store assets and Linux launchers. After a design change, run `python tools/branding.py --write` and commit the generated PNGs and ICO together. Run `python tools/branding.py` to check them. Each Windows build also verifies the icon sizes in the compiled executable. Keep the Store listing set to use the package logo and refresh any screenshots of the old design.

### Release steps

1. Update the three-part version in Cargo.toml, Cargo.lock, the portable installer and the Store asset manifest together. Use a new stable version higher than the last one. Name the release notes `docs/release-vX.Y.Z.md` and use `Bardwidth X.Y.Z.0` as the heading.
2. Use the existing `Release Bardwidth vX.Y.Z` commit on `main` to build and publish all desktop downloads. Alternatively, publish a GitHub release tagged `vX.Y.Z` from the matching commit on `main`. Use the first method when you want GitHub to create the Windows portable ZIPs too.
3. Check [Desktop builds](https://github.com/HaytamElbouhmidi/Bardwidth/actions/workflows/windows.yml) for the automated release, or [Distribute stable Bardwidth release](https://github.com/HaytamElbouhmidi/Bardwidth/actions/workflows/distribute.yml) for a release published in GitHub. Both paths verify that the release is the newest published stable version and that the tag matches Cargo and main history. Drafts, prereleases and bare tag pushes do not publish updates.

The [release event](../.github/workflows/on-release.yml) dispatches the trusted `main` workflow. [Desktop builds calls it directly](../.github/workflows/windows.yml) because releases made with GitHub's workflow token do not trigger another release event. Other tools using that token must also dispatch the workflow explicitly.

Linux and [Microsoft Store](windows-publishing.md#automatic-store-updates) publication run independently after validation. A missing Linux archive can be recovered from the matching successful, attested main push build while GitHub retains it. Existing assets are never overwritten. An unsigned replacement archive will be rejected. The Store path builds the tagged source even if the main branch has advanced.

For a read-only check, run **Distribute stable Bardwidth release** on `main` with **check only** enabled. To retry publication after a failure, review any existing Partner Center submission first, then rerun the failed jobs or dispatch with the latest stable tag and **check only** disabled.

## Verify GitHub downloads

For v1.0.0, the [verification run](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51905985836) checked the release tag and [original build](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51886205815), compared both Windows ZIP payloads and the exact Linux archive with retained build outputs, then signed the comparison. The files themselves are unchanged.

For subsequent releases, [Desktop builds](../.github/workflows/windows.yml) attests all three final archives before publication. It downloads them again and verifies the workflow identity, branch and release commit. Use the [version-specific verification commands](../README.md#verify-downloads). Windows publisher signing and [Store packaging](windows-publishing.md) run separately.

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

`version.txt` contains the three-part Cargo version followed by a newline. The portable update marker uses the same version, as shown here for Bardwidth 2.0.2.0.

```json
{"format":1,"product":"Bardwidth","distribution":"portable-linux-x64","version":"2.0.2"}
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

The portable installer selects fixed model pins by the requested release family. v0.18.x accepts the original 9,713,177-byte recognizer with SHA-256 `86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5`. v0.19.x through v0.25.x, v1.0.x and v2.0.x accept the 4,462,639-byte v6 recognizer with SHA-256 `9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6`. Both recognizers require the same 2,499,479-byte detector. Fresh installation and validation of an existing portable copy use the same version-specific size and hash checks. This lets the installer on main install or migrate v0.18 as well as later releases. A new release raises the version in `Cargo.toml`, `linux/install-portable.py` and `windows/store-assets.json` together, and the installer tests compare all three. Unknown release families and model substitutions are rejected until their pins receive an explicit maintenance update.

From v0.18.0, `src/game_text/detector_model.rs` adapts the verified detector in memory from a spatial shape of 800 rows by 600 columns to 384 rows by 640 columns. It adjusts the twelve corresponding INT64 crop endpoints. Learned weights, biases, operator attributes and classification thresholds remain unchanged, and the original detector file is never rewritten.

The adapter rejects an unexpected model layout. Its tests verify the exact permitted edits and compare every other model field represented by RTen, including operator nodes, tensor attributes, opset imports and metadata. Desktop and Store packaging run the retained-tensor check against the actual packaged detector. The v0.19.0 model replacement may ship only after its integrated corpus and asynchronous Reader gates pass. Model loading, original-image recognition, current capture timestamps and fresh-reader latency remain separate validation gates. Packaging preparation or model-byte preservation alone does not establish recognition accuracy or latency. Historical reports retain the original model hashes for the versions they measured.

## Linux package updates

The [v2 publishing run](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51905655819) signed the v1.0.0 portable Linux archive and published APT, RPM and pacman packages to [packages-v2](https://github.com/HaytamElbouhmidi/Bardwidth/tree/packages-v2). [Fresh installations](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51907710662) passed in Ubuntu 24.04, Fedora 44 and Arch Linux containers. The checks verified signed metadata, installed version, launcher files and recognition model hashes. Desktop playback and upgrades between v2 releases need separate tests.

| Feed | Primary fingerprint | Status |
| --- | --- | --- |
| `packages-v2` | `3E2C2775ACAE767A7E5443103AA8E96A0330774F` | Current, fresh installations only |
| `packages` | `7D3115D8C32C295E797A1089913D52A2451D1D12` | Frozen at 0.9.0. Original private key unavailable. |

The [v2 installer](linux-v2.md) rejects existing Bardwidth package files and repository entries. Users of the old feed can [switch their launcher to a portable installation](#explicit-migration-from-the-original-system-package) without changing system trust. The old key cannot establish trust in the new feed.

### Publish and verify v2

After desktop publication, [the distribution workflow](../.github/workflows/distribute.yml) starts [Sign and publish Linux v2](../.github/workflows/linux-v2.yml) on `main` with the verified tag and commit. It waits for that run to finish. Only the package jobs in the separate Linux run read the signing subkey. For a manual retry of the latest stable release, run the Linux workflow from `main` with both inputs blank.

The signing workflow checks the latest stable release against Cargo and GitHub’s SHA-256 digest. Version 1.0.0 uses a pinned archive digest. Later releases also require the desktop build attestation for the tagged commit.

Only the dedicated signing subkey `85A3CC6E7E8B32949B9D0621B8DDF60117CDAEB0` belongs in the `linux-signing-v2` environment secret `BARDWIDTH_SIGNING_KEY_V2`. [The signing script](../linux/sign-v2.sh) checks the key against [the public certificate](../linux/bardwidth-v2.asc) and rejects a private primary key. Keep the primary key and recovery material out of CI. Renew the signing subkey and publish the updated certificate before December 25, 2028 UTC.

The publisher verifies the signed version, archive and repository metadata, rejects downgrades and pushes only to `packages-v2`. It adds `Bardwidth-Linux-x64.tar.gz.asc` to the release when missing and verifies the downloaded signature. Check the [archive signature](../README.md#verify-downloads) and run all three [read-only metadata checks](linux-v2.md#check-the-feed-without-installing) after publication.

### Verify an installed update

On a disposable system for each package manager, test a fresh v2 install and launch. When a newer signed release is available, update through the package manager. Record the distro, signature checks, launch result and versions before and after the upgrade using `dpkg-query -W bardwidth`, `rpm -q bardwidth` or `pacman -Q bardwidth`. Check that the library and settings survive the update.

### Restore the existing signing setup

The [original repair workflow](../.github/workflows/linux-feed-repair.yml) is reserved for recovery of the old `packages` key. Leave `BARDWIDTH_SIGNING_KEY` unset while it is missing. The desktop workflow uses disposable test keys for legacy package checks in the meantime. Those packages never reach either live feed.

If the original key is recovered, verify its full fingerprint against [the original public key](../linux/bardwidth.asc), confirm a secure backup and review the release tag and packaging scripts before restoring the original secret. The repair workflow advances the old feed using the published stable archive. Never substitute the v2 key or disable client signature checks.
