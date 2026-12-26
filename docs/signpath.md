# SignPath for Windows downloads

Bardwidth has applied to [SignPath Foundation](https://signpath.org/). Signing stays off until the Foundation approves the project and provides a production certificate. The existing 1.0.0 ZIPs stay unsigned. [GitHub attestations](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations) verify the source of a download independently. Windows can still show a SmartScreen reputation warning for a signed executable.

## Configure the approved project

1. Confirm the [Code signing policy](../README.md#code-signing-policy), [Foundation terms](https://signpath.org/terms), MFA and manual reviewer access. Protect `main` and restrict changes to release workflows.
2. Connect the approved project to [GitHub Actions](https://docs.signpath.io/trusted-build-systems/github). Restrict the production signing policy to the official `HaytamElbouhmidi/Bardwidth` repository, `.github/workflows/windows.yml`, GitHub-hosted runners and `refs/heads/main`. Require manual approval for every request.
3. Use the [artifact configuration](https://docs.signpath.io/artifact-configuration/examples) below. The workflow sends a ZIP containing only the compiled player. It supplies Cargo's version before adding the bundled helpers or recognition models.

```xml
<artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
  <parameters>
    <parameter name="version" required="true" />
  </parameters>
  <zip-file>
    <pe-file path="Bardwidth.exe" product-name="Bardwidth"
             product-version="${version}" file-version="${version}">
      <authenticode-sign />
    </pe-file>
  </zip-file>
</artifact-configuration>
```

## Configure GitHub Actions

Store a submitter-only token as the [Actions secret](https://github.com/HaytamElbouhmidi/Bardwidth/settings/secrets/actions) `SIGNPATH_API_TOKEN`. Use [Actions variables](https://github.com/HaytamElbouhmidi/Bardwidth/settings/variables/actions) for the remaining settings.

| Variable | Value |
| --- | --- |
| `WINDOWS_SIGNING_ENABLED` | Leave unset or set to `false` to disable Azure. |
| `SIGNPATH_ORGANIZATION_ID` | Organization GUID from SignPath |
| `SIGNPATH_PROJECT_SLUG` | Approved Bardwidth project slug |
| `SIGNPATH_SIGNING_POLICY_SLUG` | Production policy slug with manual approval |
| `SIGNPATH_ARTIFACT_CONFIGURATION_SLUG` | Slug of the ZIP configuration above |
| `WINDOWS_EXPECTED_PUBLISHER` | Exact full Subject of the Foundation production certificate, confirmed with SignPath |
| `SIGNPATH_SIGNING_ENABLED` | Set to `true` last. Enabling both providers stops the signing build. |

## Verify before release

Run [Desktop builds](https://github.com/HaytamElbouhmidi/Bardwidth/actions/workflows/windows.yml) manually on `main`. Confirm the repository, commit, workflow, version and files in SignPath before approving within one hour. A manual run does not publish a release. For pushes, only the existing release triggers on `main` request signing.

Check `windows-signature-report.json` in `Windows-publishing-reports`. Compare its publisher, timestamp authority and executable SHA-256 with the approved request and packaged file. The job stops on missing settings, timeout, unexpected files, metadata mismatch, untrusted signatures, missing timestamps or a changed executable. Both GitHub ZIPs use the verified file. Store packaging runs independently.

After the first verified signature, update the pending status and attribution in the [Code signing policy](../README.md#code-signing-policy) and link that policy from each signed release.
