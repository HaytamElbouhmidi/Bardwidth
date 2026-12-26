# Bardwidth v0.15.0
# Exercise both current and legacy staging with the actual portable payload.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Directory)

. (Join-Path $PSScriptRoot 'publishing-common.ps1')
$root = Split-Path -Parent $PSScriptRoot
$metadata = & cargo metadata --locked --no-deps --format-version 1 --manifest-path (Join-Path $root 'Cargo.toml') | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'Could not read the application version.' }
$app = @($metadata.packages | Where-Object { $_.name -eq 'bardwidth' })
if ($app.Count -ne 1) { throw 'Expected one Bardwidth application package.' }
$payload = (Get-Item -LiteralPath $Directory).FullName
$binary = Assert-RegularFile (Join-Path $payload 'Bardwidth.exe')
Assert-BardwidthProductInfo -Info ([Diagnostics.FileVersionInfo]::GetVersionInfo($binary)) -AppVersion $app[0].version
$stage = Join-Path ([IO.Path]::GetTempPath()) ('Bardwidth-package-check-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
$oldArchive = $env:BARDWIDTH_TEST_UPDATE_ZIP
$oldRequirement = $env:BARDWIDTH_TEST_REQUIRE_RUNTIME
try {
    $common = @('Bardwidth.exe', 'README.md', 'LICENSE', 'THIRD-PARTY-NOTICES.md', 'docs', 'vision')
    $legacy = Join-Path $stage 'Bardwidth-Windows-x64.zip'
    $full = Join-Path $stage 'Bardwidth-Windows-x64-full.zip'
    Compress-Archive -LiteralPath @($common | ForEach-Object { Join-Path $payload $_ }) -DestinationPath $legacy -CompressionLevel Optimal
    Compress-Archive -LiteralPath @(($common + @('runtime', 'licenses')) | ForEach-Object { Join-Path $payload $_ }) -DestinationPath $full -CompressionLevel Optimal
    foreach ($archive in @($legacy, $full)) {
        $env:BARDWIDTH_TEST_UPDATE_ZIP = $archive
        $env:BARDWIDTH_TEST_REQUIRE_RUNTIME = if ($archive -eq $full) { '1' } else { '0' }
        & cargo test --release --locked provided_windows_package_can_be_staged -- --ignored
        if ($LASTEXITCODE -ne 0) { throw 'The current updater rejected the built Windows package.' }
    }
    & cargo run --locked --manifest-path (Join-Path $PSScriptRoot 'legacy-update/Cargo.toml') -- $legacy
    if ($LASTEXITCODE -ne 0) { throw 'The frozen v0.13 updater rejected the compatibility package.' }
    [ordered]@{
        version = $app[0].version
        application_sha256 = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant()
        legacy_zip_bytes = (Get-Item -LiteralPath $legacy).Length
        full_zip_bytes = (Get-Item -LiteralPath $full).Length
        legacy_parser = 'v0.13.0 frozen source at a8e1e5783a181fa56f92f16f1c0a8c7c4d2fb350'
        verification = 'Both ZIPs staged without execution. Full helper hashes and PE architecture verified.'
    } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $root 'windows-package-report.json') -Encoding utf8NoBOM
} finally {
    $env:BARDWIDTH_TEST_UPDATE_ZIP = $oldArchive
    $env:BARDWIDTH_TEST_REQUIRE_RUNTIME = $oldRequirement
    Remove-Item -LiteralPath $stage -Recurse -Force
}
Write-Host 'Current and v0.13 update compatibility checks passed for the built Windows payload.'
