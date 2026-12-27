# Bardwidth Windows publishing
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
$versions = [ordered]@{
    '0.19.0' = '1.19.0.0'
    '1.0.0' = '2.0.0.0'
    '1.0.1' = '2.0.1.0'
    '2.0.2' = '2.0.2.0'
    '2.0.10' = '2.0.10.0'
    '2.1.0' = '2.1.0.0'
    '3.0.0' = '3.0.0.0'
    '65535.65535.65535' = '65535.65535.65535.0'
}
$previous = [version]'0.0.0.0'
foreach ($entry in $versions.GetEnumerator()) {
    $actual = Get-StoreVersion $entry.Key
    if ($actual -cne $entry.Value -or [version]$actual -le $previous) {
        throw "Invalid MSIX version $actual for $($entry.Key)."
    }
    $previous = [version]$actual
}
Assert-Rejected { Get-StoreVersion '0.14.0-preview' }
foreach ($invalidVersion in @('1.0.2', '1.1.0', '2.0.0', '2.0.1', '65536.0.0', '2.65536.0', '2.0.65536', "2.0.2`n")) {
    Assert-Rejected { Get-StoreVersion $invalidVersion }
}
Assert-Rejected { Get-StoreVersion '00.19.0' }
Assert-Rejected { Get-StoreVersion '0.019.0' }
Assert-Rejected { Get-StoreVersion '0.19.00' }

foreach ($entry in $versions.GetEnumerator()) {
    $display = if ([version]$entry.Key -le [version]'1.0.1') { $entry.Key } else { $entry.Value }
    $info = [pscustomobject]@{ ProductName = 'Bardwidth'; ProductVersion = $display; FileVersion = $display }
    Assert-BardwidthProductInfo -Info $info -AppVersion $entry.Key
}
$product = @{ ProductName = 'Bardwidth'; ProductVersion = '2.0.2.0'; FileVersion = '2.0.2.0' }
Assert-Rejected { Assert-BardwidthProductInfo -Info ([pscustomobject]$product) -AppVersion '2.0.2.0' }
foreach ($field in $product.Keys) {
    $invalid = $product.Clone()
    foreach ($wrong in @('2.0.2', '2.0.2.1', '3.0.2.0')) {
        $invalid[$field] = if ($field -eq 'ProductName') { 'Another app' } else { $wrong }
        Assert-Rejected { Assert-BardwidthProductInfo -Info ([pscustomobject]$invalid) -AppVersion '2.0.2' }
    }
    $invalid[$field] = $null
    Assert-Rejected { Assert-BardwidthProductInfo -Info ([pscustomobject]$invalid) -AppVersion '2.0.2' }
}

$packageDirectory = Join-Path ([IO.Path]::GetTempPath()) ('Bardwidth-msix-build-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $packageDirectory | Out-Null
try {
    $logoRoot = New-Item -ItemType Directory -Path (Join-Path $packageDirectory 'logo-test')
    $logoFolder = Join-Path $logoRoot.FullName 'Assets'
    & (Join-Path $PSScriptRoot 'make-store-assets.ps1') -Destination $logoFolder
    $exampleLogos = @{
        'StoreLogo.png' = 50
        'Square150x150Logo.scale-400.png' = 600
        'Square44x44Logo.targetsize-24_altform-unplated.png' = 24
        'Square44x44Logo.targetsize-32_altform-lightunplated.png' = 32
    }
    foreach ($example in $exampleLogos.GetEnumerator()) {
        $expected = Get-FileHash -LiteralPath (Join-Path $root "assets/branding/bardwidth-$($example.Value).png")
        $actual = Get-FileHash -LiteralPath (Join-Path $logoFolder $example.Key)
        if ($expected.Hash -ne $actual.Hash) { throw "Incorrect Store icon $($example.Key)." }
    }
    foreach ($fixture in 'correct-logos', 'stale-logos') {
        $logoPackage = Join-Path $packageDirectory "$fixture.msix"
        if ($fixture -eq 'stale-logos') {
            $logo = Join-Path $logoFolder 'StoreLogo.png'
            $bytes = [IO.File]::ReadAllBytes($logo)
            $bytes[-1] = $bytes[-1] -bxor 1
            [IO.File]::WriteAllBytes($logo, $bytes)
        }
        [IO.Compression.ZipFile]::CreateFromDirectory($logoRoot.FullName, $logoPackage)
        $zip = [IO.Compression.ZipFile]::OpenRead($logoPackage)
        try {
            if ($fixture -eq 'correct-logos') { Assert-BardwidthStoreLogos -Archive $zip }
            else { Assert-Rejected { Assert-BardwidthStoreLogos -Archive $zip } }
        } finally { $zip.Dispose() }
    }

    $expectedExecutable = Join-Path $packageDirectory 'expected.exe'
    $expectedBytes = [Text.Encoding]::ASCII.GetBytes('Current application build fixture')
    [IO.File]::WriteAllBytes($expectedExecutable, $expectedBytes)
    $cases = @(
        @{ Name = 'correct'; Entry = 'Bardwidth.exe'; Bytes = $expectedBytes; Accepted = $true },
        @{ Name = 'changed'; Entry = 'Bardwidth.exe'; Bytes = [Text.Encoding]::ASCII.GetBytes('Changed application build fixture'); Accepted = $false },
        @{ Name = 'short'; Entry = 'Bardwidth.exe'; Bytes = [byte[]]@(1, 2, 3); Accepted = $false },
        @{ Name = 'missing'; Entry = 'other.exe'; Bytes = $expectedBytes; Accepted = $false },
        @{ Name = 'duplicate'; Entry = 'Bardwidth.exe'; Bytes = $expectedBytes; Accepted = $false }
    )
    foreach ($case in $cases) {
        $packagePath = Join-Path $packageDirectory ($case.Name + '.msix')
        $image = [IO.Compression.ZipFile]::Open($packagePath, [IO.Compression.ZipArchiveMode]::Create)
        try {
            $copies = if ($case.Name -eq 'duplicate') { 2 } else { 1 }
            for ($index = 0; $index -lt $copies; $index++) {
                $stream = $image.CreateEntry($case.Entry).Open()
                try { $stream.Write($case.Bytes, 0, $case.Bytes.Length) } finally { $stream.Dispose() }
            }
        } finally {
            $image.Dispose()
        }
        $image = [IO.Compression.ZipFile]::OpenRead($packagePath)
        try {
            if ($case.Accepted) {
                $verified = Assert-PackagedExecutable -Archive $image -Executable $expectedExecutable
                if ($verified.Bytes -ne $expectedBytes.Length -or $verified.Sha256 -ne (Get-FileHash -LiteralPath $expectedExecutable -Algorithm SHA256).Hash.ToLowerInvariant()) {
                    throw 'The expected application build was not verified.'
                }
            } else {
                Assert-Rejected { Assert-PackagedExecutable -Archive $image -Executable $expectedExecutable }
            }
        } finally {
            $image.Dispose()
        }
    }
} finally {
    Remove-Item -LiteralPath $packageDirectory -Recurse -Force
}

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
    Write-Output 'Passed publishing parser, asset, version, packaged-build, signature-policy and Windows signature integration checks.'
} else {
    Write-Output 'Passed publishing parser, asset, version, packaged-build and signature-policy checks. Windows signature integration requires a Windows SDK runner.'
}
