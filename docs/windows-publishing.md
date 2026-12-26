# Trusted Windows publishing

Maintained by Haytam Elbouhmidi.

I maintain separate distribution paths for the portable Windows build and a Microsoft Store package. Signing establishes the publisher of the portable executable. Store distribution supplies a different trust and update path.

## What this work provides

The repository now contains an Azure Artifact Signing composite action, strict release signature checks and a manual workflow that prepares an MSIX input for Partner Center. The scripts do not create an Azure subscription, validate a legal identity, reserve a Store name, submit an application or publish a release.

The [v0.18.0 desktop release run](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49140150237) succeeded with its first-party signing step skipped. The public run therefore does not establish trusted publisher signing. No reviewed Store package, certification result or published Store product is recorded in this repository. These observations describe the verified release evidence and do not establish whether the owner has an unconfigured Azure or Partner Center account.

The account owner supplies the existing Azure account and certificate profile identifiers or the reserved Partner Center product identity described below. Identity documents stay in Microsoft's verification flow. Private keys, access tokens, client secrets and identity documents do not belong in source, logs or chat. A successful local script test cannot establish that a release is signed or that Microsoft has approved the application.

Microsoft states that Store-distributed packages avoid SmartScreen download warnings. A trusted signature on a new direct download can still receive a reputation warning. EV certificates no longer provide an immediate reputation bypass. I do not use self-signed certificates, remove Mark of the Web or change Windows protection settings. See [SmartScreen reputation for Windows developers](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation).

| Distribution | Trust mechanism | Update owner | Remaining setup |
| --- | --- | --- | --- |
| Portable ZIP | Public-trust signature on Bardwidth.exe | Bardwidth's verified portable updater | Validated signing identity and OIDC configuration |
| Microsoft Store MSIX | Microsoft signs the certified package | Microsoft Store and Windows | Reserved Store identity, certification and a tested Store flight |

## SignPath Foundation

The application is pending. Version 1.0.0 shipped unsigned. The existing `WINDOWS_SIGNING_ENABLED` switch selects Azure only. Leave it unset for SignPath.

1. Before enabling signing, require MFA on GitHub and SignPath for everyone with access. Confirm the reviewer and approver in the [Code signing policy](../README.md#code-signing-policy).
2. After acceptance, configure build verification for this repository's GitHub Actions release build. Restrict signing to the first-party `Bardwidth.exe` and require manual approval. Exclude the runtime, models and third-party executables.
3. Enforce [SignPath's metadata restrictions](https://signpath.org/terms) for product name `Bardwidth` and a consistent product version. The Windows build embeds Cargo's version in both the product and file version. Portable and Store packaging check these values. The separate MSIX identity version still follows the mapping below.
4. Add and test the SignPath integration before publishing. Verify the returned executable's Authenticode chain, exact approved publisher and trusted timestamp before packaging. Link the [Code signing policy](https://github.com/HaytamElbouhmidi/Bardwidth#code-signing-policy) from each signed release page. Update the pending status and attribution only when a signed build has been verified.

## Sign the portable executable

The following instructions use Azure Artifact Signing.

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
2. Confirm that **Sign and verify the first-party Windows executable** ran and the summary says **Windows publisher signature verified**. Pull request builds always skip signing.
3. Download **Windows-publishing-reports**. Check the exact publisher and timestamp authority in `windows-signature-report.json`. Keep the release on hold if the report is absent or verification fails. Signing establishes the publisher identity. Windows determines SmartScreen reputation separately.

### Main workflow integration

The Windows job already includes the signing composite after compilation and before any packaging. The release job depends on that Windows job. If signing is enabled, incomplete settings, an Azure error or signature verification failure stop the job and prevent release publication. If signing is disabled, the build summary explicitly reports that trusted publisher signing is unavailable.

The integrated step is:

```yaml
- name: Sign and verify the first-party Windows executable
  if: github.ref == 'refs/heads/main' && github.event_name != 'pull_request' && vars.WINDOWS_SIGNING_ENABLED == 'true'
  uses: ./.github/actions/windows-signing
  with:
    client-id: ${{ vars.AZURE_CLIENT_ID }}
    tenant-id: ${{ vars.AZURE_TENANT_ID }}
    subscription-id: ${{ vars.AZURE_SUBSCRIPTION_ID }}
    endpoint: ${{ vars.AZURE_SIGNING_ENDPOINT }}
    signing-account-name: ${{ vars.AZURE_SIGNING_ACCOUNT }}
    certificate-profile-name: ${{ vars.AZURE_CERTIFICATE_PROFILE }}
    expected-publisher: ${{ vars.WINDOWS_EXPECTED_PUBLISHER }}
    files: ${{ github.workspace }}\target\release\bardwidth.exe
    report-path: ${{ github.workspace }}\windows-signature-report.json
```

The Windows job has `contents: read` and `id-token: write` permissions. The latter permits OIDC token creation. The Azure federated credential must still restrict the accepted repository and branch. Pull request builds do not authenticate to Azure or sign files.

The composite uses `azure/login@v3` and `Azure/artifact-signing-action@v2`, following the current [official action interface](https://github.com/Azure/artifact-signing-action). Both the file digest and RFC 3161 timestamp digest are SHA-256. Authentication is limited to the Azure CLI session established by OIDC, with other credential sources excluded. Dependency caching is disabled for the signing action.

Sign only first-party files. The pinned yt-dlp and Node executables must remain byte-for-byte identical to their upstream releases. Signing or modifying those files would change their hashes and correctly prevent the runtime from accepting them.

Keep the signing report outside the portable `dist` folder. The portable updater accepts a specific package layout, so unrelated reporting files must not be added to the update ZIP.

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

### Create an individual Store developer account

For a new publisher account under my own name, I start at [Microsoft Store developer registration](https://storedeveloper.microsoft.com). Microsoft's [individual developer onboarding guide](https://learn.microsoft.com/en-us/windows/apps/publish/whats-new-individual-developer) documents the free registration flow through this entry point.

1. Select **Get started for free**, choose **Individual developer**, and sign in with the Microsoft account I will use to manage the publisher account.
2. Complete the account-owner identity verification directly in the registration flow using an original government-issued ID and the requested mobile selfie. The repository scripts do not perform this step.
3. Review the verified profile details, finish account setup, and select **Go to Partner Center dashboard**. Use the same Microsoft account when prompted to sign in again.
4. Once the developer account is active, create the application in Partner Center and reserve **Bardwidth**, subject to name availability.
5. Open the reserved product's identity details and copy the four values in the next table into the `windows-store` GitHub environment.

Account verification and name reservation prepare the publisher identity. The application still needs the packaging, testing, submission and Microsoft certification steps described below.

### Supply the actual reserved identity

Create or select the product in Partner Center and copy the identity values from that product. Configure these variables in the `windows-store` GitHub environment:

| Variable | Partner Center value |
| --- | --- |
| `STORE_IDENTITY_NAME` | Package Identity Name |
| `STORE_PUBLISHER` | Package Identity Publisher |
| `STORE_PUBLISHER_DISPLAY_NAME` | Publisher Display Name |
| `STORE_DISPLAY_NAME` | Reserved product display name |

The packaging workflow fails before compilation if these values are missing. It does not invent an identity or reserve a name. The manifest uses a full-trust desktop application with the `runFullTrust` restricted capability and a Windows 10 build 19041 minimum. See Microsoft's [manual desktop packaging guide](https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-manual-conversion).

The Store package version maps application `major.minor.patch` to `(major + 1).minor.patch.0`. For Bardwidth 0.19.0, that is 1.19.0.0. This keeps the first component nonzero and the Store-reserved fourth component zero while preserving an ordered release sequence. The application continues to display 0.19.0. The parser rejects noncanonical components with leading zeros. See [Store package version requirements](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements).

### Run the packaging workflow

Run **Prepare Microsoft Store package** manually from `main` after the identity variables are configured. It builds the current application, includes the two pinned runtime executables and recognition models, creates the manifest and renders the small Store marks in the project palette.

The package contains:

- `Bardwidth.exe`
- Hash-verified yt-dlp and Node executables under `runtime`
- Hash-verified recognition models under `vision`
- The application license, third-party notices and pinned upstream helper license texts
- Store assets and the exact configured `AppxManifest.xml`

Runtime executable pins are read from `src/youtube_runtime.rs`, so packaging and playback use one version and checksum definition. Other package assets are pinned in `windows/store-assets.json`. Downloads have a size limit, cancellation deadline and SHA-256 check. No downloaded helper is executed during packaging.

The workflow calls MakeAppx with SHA-256 block maps and semantic validation enabled. A second check verifies the identity, required files and hashes inside the completed ZIP-based MSIX. It also compares the packaged `Bardwidth.exe` size and SHA-256 hash against the exact first-party build supplied to packaging. A missing, duplicated, stale or changed executable fails verification. The publishing report records that application hash alongside the MSIX hash. MakeAppx validation is limited and does not prove that the app installs or passes certification. Microsoft's [MakeAppx documentation](https://learn.microsoft.com/en-us/windows/msix/package/create-app-package-with-makeappx-tool) makes that distinction explicit.

The output is an **unsigned Partner Center input**, not an installer to distribute directly to users. Microsoft signs approved MSIX packages during Store publishing, so this path does not need a self-signed development certificate. The artifact is not submitted automatically. See [MSIX signing for Store distribution](https://learn.microsoft.com/en-us/windows/msix/package/sign-msix-package-guide).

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

## Remaining Store release gates

These steps require the actual publisher account or a Windows installation and are not reported as completed by the repository change.

1. Reserve the product and configure its exact Partner Center identity.
2. Build the MSIX on a Windows SDK runner and review the manifest, marks and package report.
3. Run Windows App Certification Kit and resolve its findings.
4. Submit a private Store flight and test installation, repair, update and uninstall through the Store.
5. Exercise local and YouTube playback, bundled helper execution, output-device selection, game scanning and screen recognition in the installed package. Test on Windows 10 and Windows 11 with their normal protections enabled.
6. Verify that settings and music-library paths survive a Store update and that the portable updater remains unavailable.
7. Complete the Store listing, privacy policy, age rating and restricted-capability justification. Describe the external playback service and screen recognition clearly.
8. Review the upstream helper redistribution notices and corresponding-source obligations for the exact bundled releases. The yt-dlp Windows executable includes dependencies with additional licenses, so its source repository's Unlicense alone is not a complete binary notice.
9. Obtain certification and publish through the configured account.

The authoritative references for certification and disclosure are Microsoft's [Store readiness checklist](https://learn.microsoft.com/en-us/windows/apps/publish/store-readiness-checklist) and [Store policies](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies). Upstream binary licensing is described in [yt-dlp's release documentation](https://github.com/yt-dlp/yt-dlp#licensing) and the [pinned Node license](https://github.com/nodejs/node/blob/v24.24.0/LICENSE). These account and compatibility gates remain real work even after structural packaging succeeds.

## CI validation commands

```powershell
./windows/test-publishing.ps1
./windows/test-portable-package.ps1 -Directory ./dist
cargo test --locked bundled_helpers_require_both_pinned_files_without_network_setup
cargo test --locked packaged_installs_never_read_consent_start_network_or_change_files
cargo test --locked unexpected_windows_errors_never_enable_portable_updates
```

The publishing test runs PowerShell parser checks, pinned-asset parsing, Store version mapping, exact packaged-build checks and negative publisher/timestamp cases without Azure credentials. Small synthetic archives verify that the application comparison accepts the expected bytes and rejects changed, truncated, missing or duplicate executables. On Windows the suite also rejects an unsigned file and exercises the signature verifier against the runner's trusted, timestamped PowerShell executable. Linux can run the parser and policy checks when PowerShell is available, but it cannot establish Windows Authenticode trust.

After a package is built, repeat its structural and component check with the configured values:

```powershell
./windows/verify-store-package.ps1 `
  -Package ./store-dist/Bardwidth-Store-x64-1.19.0.0.msix `
  -Executable ./target/release/bardwidth.exe `
  -IdentityName $env:STORE_IDENTITY_NAME `
  -Publisher $env:STORE_PUBLISHER `
  -AppVersion 0.19.0
```

No local parser test, checksum, valid Authenticode signature or MakeAppx result should be labeled as a SmartScreen reputation test or Microsoft Store certification.
