# Bardwidth v0.14.0
# Publishing regression checks without an Azure identity or signing certificate.
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
foreach ($file in Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*.ps1' -File) {
    $tokens = $null
    $errors = $null
    [Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref]$tokens, [ref]$errors) | Out-Null
    if ($errors.Count) { throw "PowerShell parser rejected $($file.Name): $errors" }
}
. (Join-Path $PSScriptRoot 'publishing-common.ps1')

function Assert-Rejected {
    param([scriptblock]$Operation)
    $rejected = $false
    try { & $Operation | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw 'A publishing guard accepted an invalid input.' }
}

$pins = @(Get-PinnedRuntimeAssets (Join-Path $root 'src/youtube_runtime.rs'))
if ($pins.Count -ne 2 -or @($pins | Where-Object { $_.Bytes -le 0 }).Count) {
    throw 'Windows runtime asset parsing failed.'
}
if ((Get-StoreVersion '0.14.0') -ne '1.14.0.0' -or (Get-StoreVersion '1.0.2') -ne '2.0.2.0') {
    throw 'MSIX version mapping changed unexpectedly.'
}
Assert-Rejected { Get-StoreVersion '0.14.0-preview' }
Assert-Rejected { Get-StoreVersion '65535.0.0' }

$signature = [pscustomobject]@{
    Status = 'Valid'
    SignerCertificate = [pscustomobject]@{ Subject = 'CN=Publishing test fixture' }
    TimeStamperCertificate = [pscustomobject]@{ Subject = 'CN=Timestamp test fixture' }
    SignatureType = 'Authenticode'
}
Assert-AuthenticodeProperties $signature 'CN=Publishing test fixture'
Assert-Rejected { Assert-AuthenticodeProperties $signature 'CN=Other publisher' }
$signature.Status = 'HashMismatch'
Assert-Rejected { Assert-AuthenticodeProperties $signature 'CN=Publishing test fixture' }
$signature.Status = 'Valid'
$signature.TimeStamperCertificate = $null
Assert-Rejected { Assert-AuthenticodeProperties $signature 'CN=Publishing test fixture' }
$signature.TimeStamperCertificate = [pscustomobject]@{ Subject = 'CN=Timestamp test fixture' }
$signature.SignatureType = 'Catalog'
Assert-Rejected { Assert-AuthenticodeProperties $signature 'CN=Publishing test fixture' }

if ($IsWindows) {
    $directory = Join-Path ([IO.Path]::GetTempPath()) ('Bardwidth-publishing-test-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $directory | Out-Null
    try {
        $unsigned = Join-Path $directory 'unsigned.exe'
        [IO.File]::WriteAllBytes($unsigned, [Text.Encoding]::ASCII.GetBytes('Unsigned publishing test fixture'))
        Assert-Rejected { & (Join-Path $PSScriptRoot 'verify-signature.ps1') -Files $unsigned -ExpectedPublisher 'CN=Publishing test fixture' }
        $trustedFile = Join-Path $PSHOME 'pwsh.exe'
        $trustedSignature = Get-AuthenticodeSignature -LiteralPath $trustedFile
        if ($trustedSignature.Status.ToString() -ne 'Valid' -or -not $trustedSignature.TimeStamperCertificate) {
            throw 'The Windows runner must provide a valid timestamped PowerShell executable for the signature integration test.'
        }
        & (Join-Path $PSScriptRoot 'verify-signature.ps1') -Files $trustedFile -ExpectedPublisher $trustedSignature.SignerCertificate.Subject
        Assert-Rejected { & (Join-Path $PSScriptRoot 'verify-signature.ps1') -Files $trustedFile -ExpectedPublisher 'CN=Unexpected publisher' }
    } finally {
        Remove-Item -LiteralPath $directory -Recurse -Force
    }
    Write-Output 'Passed publishing parser, asset, version, signature-policy and Windows signature integration checks.'
} else {
    Write-Output 'Passed publishing parser, asset, version and signature-policy checks. Windows signature integration requires a Windows SDK runner.'
}
