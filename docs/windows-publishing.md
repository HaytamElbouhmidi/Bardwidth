# Trusted Windows publishing

## Distribution status

| Channel | Distribution | Next step |
| --- | --- | --- |
| GitHub ZIPs | GitHub Actions signs build provenance for the ZIPs. `Bardwidth.exe` remains unsigned. | [Verify the download](../README.md#verify-downloads) before extraction. |
| [Microsoft Store](https://apps.microsoft.com/detail/9N2RZRHL8C8H) | Microsoft certifies and signs each approved package for product `9N2RZRHL8C8H`. | Check submission status in [Partner Center](https://partner.microsoft.com/en-us/dashboard/products/9N2RZRHL8C8H/overview). |

For v1.0.0, [GitHub Actions compared the published files with the original build](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51905985836) and signed the comparison. For later releases, [Desktop builds](../.github/workflows/windows.yml) attests the final ZIPs and Linux archive before publication, then verifies the downloads against the release commit. These attestations work without Azure. Windows checks publisher identity separately and may still display a [SmartScreen warning](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation).

## Sign the portable executable

The [SignPath Foundation application](signpath.md) is awaiting a decision. The integration is ready for configuration after approval. Follow the [Code signing policy](../README.md#code-signing-policy) and require manual approval. Leave Azure disabled when using SignPath.

The Windows job stages `dist/Bardwidth.exe` before adding third-party files. It permits signing only for manual runs and release pushes on the official repository’s `main` branch. The [provider check](../windows/signpath.ps1) rejects conflicting switches. When enabled, a signing or verification failure blocks release, including a mismatch between the staged file and the signature report.

## Optional Azure Artifact Signing

Azure is off. The steps below apply only if the maintainer chooses a paid subscription and leaves `SIGNPATH_SIGNING_ENABLED` unset or false.

### Configure the account once

The account owner completes these steps in Azure. No private key or PFX is copied into GitHub.

1. Choose a subscription and review Azure's pricing. In **Subscriptions → Resource providers**, register `Microsoft.CodeSigning`. Create an **Artifact Signing** account in a supported region and save its name and regional endpoint.
2. Give the account owner the **Artifact Signing Identity Verifier** role. In the Azure portal, submit **Identity validations → New identity → Public Trust**. For an individual developer, check the [eligibility and billing requirements](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) first. Microsoft currently supports individuals in the US and Canada. The billing account type must be Individual and the legal name and address must match the ID.
3. After approval, create a **Public Trust** certificate profile using that identity. Copy its name and exact certificate subject.
4. In **Microsoft Entra ID → App registrations**, register an application for Bardwidth signing. Give its service principal the [Artifact Signing Certificate Profile Signer role](https://learn.microsoft.com/en-us/azure/artifact-signing/tutorial-assign-roles) scoped to that certificate profile.
5. In that app registration, open **Certificates & secrets → Federated credentials → Add credential**. Use the values below for the protected `main` branch. Use the custom issuer option if the GitHub template omits the IDs. See the [Azure signing action’s OIDC guide](https://github.com/Azure/artifact-signing-action/blob/main/docs/OIDC.md).

| Field | Value |
| --- | --- |
| Issuer | `https://token.actions.githubusercontent.com` |
| Audience | `api://AzureADTokenExchange` |
| Default subject for this repository | `repo:HaytamElbouhmidi@324233701/Bardwidth@1492208249:ref:refs/heads/main` |

GitHub's [immutable subject format](https://docs.github.com/en/actions/reference/security/oidc#immutable-subject-claims) includes the owner and repository IDs for repositories created after July 15, 2026. [Bardwidth’s repository metadata](https://api.github.com/repos/HaytamElbouhmidi/Bardwidth) gives the IDs above and a creation date of December 11, 2026. If you customized OIDC claims, check the subject for this workflow before saving the credential. Match it exactly and restrict signing to `main`.

Protect `main` and restrict who can modify its release workflows. The Windows signing step runs only on `main` outside pull request events. The composite also rejects pull request events. The exact branch subject and federated credential must agree before Azure will issue a signing token.

### GitHub configuration

In GitHub, open [Settings → Secrets and variables → Actions → Variables](https://github.com/HaytamElbouhmidi/Bardwidth/settings/variables/actions) and choose **New repository variable** for each entry. They identify the signing account and public publisher identity, with no private key or client secret. Leave `WINDOWS_SIGNING_ENABLED` unset until the account owner completes setup.

| Variable | Exact value to provide |
| --- | --- |
| `AZURE_CLIENT_ID` | Entra application client ID |
| `AZURE_TENANT_ID` | Entra tenant ID |
| `AZURE_SUBSCRIPTION_ID` | Existing subscription ID |
| `AZURE_SIGNING_ENDPOINT` | HTTPS regional endpoint of the existing account |
| `AZURE_SIGNING_ACCOUNT` | Artifact Signing account name |
| `AZURE_CERTIFICATE_PROFILE` | Public-trust certificate profile name |
| `WINDOWS_EXPECTED_PUBLISHER` | Exact full certificate `Subject` of the validated publisher |
| `WINDOWS_SIGNING_ENABLED` | Set to `true` last, after checking the other seven values |

The publisher value must come from the approved certificate profile or a verified signed sample. It is not a marketing display name, a substring or an assumed `CN` value. The verifier compares the complete subject and checks Windows trust validation, the timestamp certificate and SignTool's verification result.

### Verify signing before a release

1. In [Actions → Desktop builds](https://github.com/HaytamElbouhmidi/Bardwidth/actions/workflows/windows.yml), choose **Run workflow** on `main`. This dispatch uses the real signing service and can incur charges. It builds the packages without publishing a desktop release.
2. Confirm that **Sign and verify Bardwidth with Azure** ran and the summary says **Windows publisher signature verified**.
3. Download **Windows-publishing-reports** and check the exact publisher, timestamp authority and executable hash in `windows-signature-report.json`. Keep this report outside `dist` to preserve updater compatibility.

The [Azure action](../.github/actions/windows-signing/action.yml) uses GitHub OIDC and SHA-256 for the executable and RFC 3161 timestamp. Keep the pinned yt-dlp and Node executables byte-for-byte identical to their upstream releases.

### Signature verification

```powershell
./windows/verify-signature.ps1 `
  -Files ./dist/Bardwidth.exe `
  -ExpectedPublisher $env:WINDOWS_EXPECTED_PUBLISHER `
  -ReportPath ./signing-report.json
```

The command requires a regular EXE or DLL file, a valid embedded Authenticode signature, the exact configured publisher, a timestamp certificate and a successful `signtool verify /pa /all /tw /v` result. A missing timestamp, mismatched publisher, untrusted certificate, tampering, catalog-only signature or SignTool warning stops the release step. Microsoft documents these checks in [SignTool](https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool) and [Get-AuthenticodeSignature](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.security/get-authenticodesignature).

The report records the signed file hash, publisher, signer thumbprint, timestamp authority and verification time. The release ZIP and GitHub asset digest must be produced after signing, because signing changes the executable bytes.

## Portable downloads and updater compatibility

Since v0.14.0, each desktop release publishes two Windows ZIP assets from the same compiled and, when configured, signed executable. Their application version, recognition models, README, license and PNG documentation are identical.

| Asset | Intended use | Included helpers |
| --- | --- | --- |
| `Bardwidth-Windows-x64-full.zip` | Main Windows download and v0.14+ updater | Pinned yt-dlp, Node.js, integrity manifest and upstream notices |
| `Bardwidth-Windows-x64.zip` | Compatibility update for v0.13 and earlier portable updaters | Existing verified first-use download path |

The v0.13 updater hardcodes the old asset name, permits a strict original file list and limits compressed and expanded sizes to 96 MiB and 128 MiB. The compatibility ZIP keeps those exact constraints. Windows packaging copies only the original PNG documentation under `docs`, because v0.13 rejects Markdown in that directory. Maintenance documents remain in the repository.

The v0.14 updater prefers the full asset. It falls back to the legacy name only when a release has no full asset, which also permits verification of older public releases. An invalid full asset cannot silently fall back to the smaller asset. The full parser limits the archive to 256 MiB and its expanded files to 384 MiB, with independent limits on every accepted path.

`runtime/components.json` declares exactly one versioned yt-dlp executable and one versioned Node executable. The updater requires their upstream notices, exact sizes, SHA-256 hashes and Windows x64 PE headers. Unknown files, duplicate paths, links, traversal, extra binaries and an inconsistent manifest are rejected. The manifest is authenticated by the SHA-256 check on the complete GitHub release asset. This allows a current updater to verify a future release's new helper versions without embedding future hashes in advance. Playback independently checks those helpers against the new application's compiled pins before execution.

The install stages and verifies every file first, then replaces the runtime and application files with rollback on failure. The main executable is replaced last. Existing versioned helpers and unrelated user files are left intact. A failure to launch the replacement restores the prior application, manifest and replaced helper files.

CI exercises the actual full ZIP with the current parser and the actual compatibility ZIP with the frozen v0.13 parser in `windows/legacy-update`. The release job repeats these checks on the final archives before publishing and compares the downloaded file payloads after publication. Signing reports are separate CI artifacts.

A user updating through v0.13 receives the compatibility build once and can use its verified helper download fallback. New downloads and subsequent updates made by v0.14 use the full bundle. A user who wants all components in the first download should use the full ZIP linked in the README.

## Prepare the Microsoft Store package

### Reserved product identity

The `windows-store` GitHub environment already contains the four values below. Check them against the reserved Bardwidth product in Partner Center before changing any settings.

| Variable | Partner Center value |
| --- | --- |
| `STORE_IDENTITY_NAME` | Package Identity Name |
| `STORE_PUBLISHER` | Package Identity Publisher |
| `STORE_PUBLISHER_DISPLAY_NAME` | Publisher Display Name |
| `STORE_DISPLAY_NAME` | Reserved product display name |

The packaging workflow fails before compilation if these values are missing. It does not invent an identity or reserve a name. The manifest uses a full-trust desktop application with the `runFullTrust` restricted capability and a Windows 10 build 19041 minimum. See Microsoft's [manual desktop packaging guide](https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-manual-conversion).

Starting with Bardwidth **2.0.2.0**, the MSIX version matches the version shown in both apps, the GitHub release title and the Linux packages. [Microsoft reserves the fourth part](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements#package-version-numbering) and requires `0` at submission. The packaging scripts append `.0` to the Cargo version. For compatibility with older portable updaters, keep Cargo at `2.0.2` and the GitHub tag at `v2.0.2` for this release.

The first two Store submissions used a higher major number. Bardwidth 1.0.0 used [MSIX 2.0.0.0](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51905145445), and 1.0.1 used MSIX 2.0.1.0. Both the 1.0.1 Store submission and the [GitHub release](https://github.com/HaytamElbouhmidi/Bardwidth/releases/tag/v1.0.1) include the GitHub, Ko-fi and Patreon buttons in **Settings → Credits**.

### Run the packaging workflow

Run [Prepare Microsoft Store package](../.github/workflows/windows-store.yml) manually from `main`. Download **Bardwidth-Microsoft-Store-input** for the MSIX, `publishing-report.json` and manifest. Use [Render Windows Store screenshots](../.github/workflows/store-screens.yml) separately for four Windows views with sample data. The extra 960 × 600 Credits preview in `layout-checks` checks the minimum window size and is too small for the listing.

The package contains:

- `Bardwidth.exe`
- Hash-verified yt-dlp and Node executables under `runtime`
- Hash-verified recognition models under `vision`
- The application license, third-party notices and pinned upstream helper license texts
- Store assets and the exact configured `AppxManifest.xml`

Runtime executable pins are read from `src/youtube_runtime.rs`, so packaging and playback use one version and checksum definition. Other package assets are pinned in `windows/store-assets.json`. Downloads have a size limit, cancellation deadline and SHA-256 check. No downloaded helper is executed during packaging.

The workflow calls MakeAppx with SHA-256 block maps and semantic validation enabled. A second check verifies the identity, required files and hashes inside the completed ZIP-based MSIX. It also compares the packaged `Bardwidth.exe` size and SHA-256 hash against the exact first-party build supplied to packaging. A missing, duplicated, stale or changed executable fails verification. The publishing report records that application hash alongside the MSIX hash. MakeAppx validation is limited and does not prove that the app installs or passes certification. Microsoft's [MakeAppx documentation](https://learn.microsoft.com/en-us/windows/msix/package/create-app-package-with-makeappx-tool) makes that distinction explicit.

Upload the unsigned MSIX only to Partner Center. [Microsoft signs approved packages](https://learn.microsoft.com/en-us/windows/msix/package/sign-msix-package-guide) during Store publishing. A manual package build stops before submission. The [stable release workflow](../.github/workflows/distribute.yml) can also submit updates.

For a local Windows SDK build, the equivalent command is:

```powershell
cargo build --release --locked
./windows/prepare-store-package.ps1 `
  -Executable ./target/release/bardwidth.exe `
  -IdentityName $env:STORE_IDENTITY_NAME `
  -Publisher $env:STORE_PUBLISHER `
  -PublisherDisplayName $env:STORE_PUBLISHER_DISPLAY_NAME `
  -DisplayName $env:STORE_DISPLAY_NAME `
  -OutputDirectory ./store-dist
```

Use a new output directory for each build. The script does not overwrite an existing package tree.

## Runtime behavior in a package

Bardwidth checks package identity with `GetCurrentPackageFullName`. A packaged process receives `Status::PackageManaged`, does not read portable updater consent, does not check GitHub for a replacement executable and cannot start an in-place portable update. An unexpected identity API error also blocks component changes. Package identity does not prove Microsoft Store acquisition, so the UI identifies Windows package management without claiming every sideloaded package came from the Store. Microsoft documents the return-code distinction in [Detect package identity and runtime context](https://learn.microsoft.com/en-us/windows/msix/detect-package-identity).

YouTube playback in a package requires both pinned helpers next to the application under `runtime`. If either file is missing or fails verification, Bardwidth asks for package repair or an update through the Store or package provider. It does not download replacement executables into AppData. Portable builds prefer the same verified bundled helpers. A compatibility download or a source build without the bundle retains the verified first-use download fallback.

Bundling the helpers removes their first-use executable download from the Store build. It does not establish approval for every interaction with an external media service. The Store certification notes must describe playback, helper execution, local screen capture and any information sent in music searches accurately.

## Automatic Store updates

[Microsoft requires](https://learn.microsoft.com/en-us/windows/apps/publish/msstore-dev-cli/github-actions) a live initial submission, a Partner Center tenant association and an Entra application assigned the Partner Center Manager role. Verify that the developer account supports the required role. This application has significant access, so dedicate it to publishing. Keep its sign-in separate from Windows Authenticode signing.

1. Add an [Entra federated credential](https://learn.microsoft.com/en-us/entra/workload-id/workload-identity-federation-create-trust) to the application. Use the values in the table below. The [identity check](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51910519503) obtained the subject from GitHub.
2. Keep the GitHub environment `windows-store-publish` restricted to the `main` branch. Set environment variables `STORE_TENANT_ID` and `STORE_CLIENT_ID` to the directory and application IDs. No Microsoft password, subscription key or client secret is needed.
3. Run [Distribute stable Bardwidth release](https://github.com/HaytamElbouhmidi/Bardwidth/actions/workflows/distribute.yml) on `main` with **check only** enabled. Look for **Microsoft API access confirmed** in the identity job. A message about GitHub identity alone means Microsoft still needs configuration.

| Federated credential field | Value |
| --- | --- |
| Issuer | `https://token.actions.githubusercontent.com` |
| Audience | `api://AzureADTokenExchange` |
| Subject | `repo:HaytamElbouhmidi@324233701/Bardwidth@1492208249:environment:windows-store-publish` |

New submissions require Bardwidth 2.0.2.0 or later. The Windows runner builds the tagged commit and saves the MSIX. A separate job on `main` checks the product, publisher, architecture, version, manifest and file hashes. When both Microsoft IDs are absent, the job records the verified release commit and MSIX SHA-256 in a warning and stops before contacting Microsoft. Match both values to the build before submitting through Partner Center. A partial configuration fails.

With both IDs configured, the job requests a short-lived Entra token and uses the [Microsoft Store submission API](https://learn.microsoft.com/en-us/windows/uwp/monetize/manage-app-submissions) to replace the x64 package. It updates the previous four-part version in the release notes and certification instructions, keeps the optional support disclosure and checks for concurrent edits before submitting. It preserves the rest of the listing, free pricing and automatic publication.

If another draft or review is pending, the job stops without changing it. If an error occurs after draft creation, review that specific submission before retrying. The job never deletes a submission. Avoid editing an API-created draft in Partner Center while the API is processing it. A successful commit starts Microsoft processing. Check Partner Center for the final certification result.

## Manual Store update fallback

If automatic submission is unavailable and no draft or review is pending, follow Microsoft's [Store update instructions](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/publish-update-to-your-app-on-store) once the initial product is published.

1. Keep the same product and package identity. Check that the MSIX version is higher than the last submission and exactly matches the four-part version in the GitHub release title.
2. Review the manifest, assets and package report. Run the Windows App Certification Kit. Test installation, repair, upgrade and uninstall on Windows 10 and 11. Verify playback, game recognition, preserved settings and library paths, and that the portable updater stays disabled.
3. In Partner Center, choose **Start update** for Bardwidth. Upload the new MSIX under **Packages**. Check the listing, screenshots, [privacy notice](privacy.md), ratings, restricted capabilities and third-party rights. Keep public help requests on [GitHub Issues](https://github.com/HaytamElbouhmidi/Bardwidth/issues).
4. Describe the optional Ko-fi and Patreon links in **Settings → Credits** to reviewers and review section 10.8 of the [Store policies](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies). Bardwidth opens the selected page in a browser, collects no payment information and unlocks no paid features.
5. Review price, markets and publication timing, then choose **Submit for certification**. Check the result in Partner Center.

See the [Store readiness checklist](https://learn.microsoft.com/en-us/windows/apps/publish/store-readiness-checklist), [yt-dlp's release documentation](https://github.com/yt-dlp/yt-dlp#licensing) and the [pinned Node license](https://github.com/nodejs/node/blob/v24.24.0/LICENSE).

## CI validation commands

```powershell
./windows/test-publishing.ps1
./windows/test-signpath.ps1
./windows/test-portable-package.ps1 -Directory ./dist
cargo test --locked bundled_helpers_require_both_pinned_files_without_network_setup
cargo test --locked packaged_installs_never_read_consent_start_network_or_change_files
cargo test --locked unexpected_windows_errors_never_enable_portable_updates
```

The publishing test runs PowerShell parser checks, pinned-asset parsing, Store version mapping, exact packaged-build checks and negative publisher/timestamp cases without Azure credentials. Small synthetic archives verify that the application comparison accepts the expected bytes and rejects changed, truncated, missing or duplicate executables. On Windows the suite also rejects an unsigned file and exercises the signature verifier against the runner's trusted, timestamped PowerShell executable. Linux can run the parser and policy checks when PowerShell is available, but it cannot establish Windows Authenticode trust.

After a package is built, repeat its structural and component check. Pass the three-part Cargo version to `-AppVersion` so the verifier can derive the four-part package version.

```powershell
./windows/verify-store-package.ps1 `
  -Package ./store-dist/Bardwidth-Store-x64-2.0.2.0.msix `
  -Executable ./target/release/bardwidth.exe `
  -IdentityName $env:STORE_IDENTITY_NAME `
  -Publisher $env:STORE_PUBLISHER `
  -AppVersion 2.0.2
```

No local parser test, checksum, valid Authenticode signature or MakeAppx result should be labeled as a SmartScreen reputation test or Microsoft Store certification.
