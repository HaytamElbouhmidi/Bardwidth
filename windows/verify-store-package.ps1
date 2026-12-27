# Bardwidth v0.19.0
# Verify Store identity, expected application build and unmodified components.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Package,
    [Parameter(Mandatory)][string]$Executable,
    [Parameter(Mandatory)][string]$IdentityName,
    [Parameter(Mandatory)][string]$Publisher,
    [Parameter(Mandatory)][string]$AppVersion
)

. (Join-Path $PSScriptRoot 'publishing-common.ps1')
$path = Assert-RegularFile $Package
$version = Get-StoreVersion $AppVersion
$archive = [IO.Compression.ZipFile]::OpenRead($path)
try {
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($entry in $archive.Entries) {
        $name = $entry.FullName.Replace('\', '/')
        if ($name.StartsWith('/') -or $name.Split('/') -contains '..' -or $name.Contains(':') -or -not $seen.Add($name)) {
            throw 'The MSIX contains an unsafe or duplicate member name.'
        }
    }
    Assert-PackagedExecutable -Archive $archive -Executable $Executable | Out-Null
    function Read-PackageXml {
        param([string]$Name)
        $entry = $archive.GetEntry($Name)
        if (-not $entry -or $entry.Length -gt 1MB) { throw "Missing or oversized package document $Name." }
        $reader = [IO.StreamReader]::new($entry.Open())
        try { return [xml]$reader.ReadToEnd() } finally { $reader.Dispose() }
    }
    $manifest = Read-PackageXml 'AppxManifest.xml'
    $identity = $manifest.Package.Identity
    if ($identity.Name -cne $IdentityName -or $identity.Publisher -cne $Publisher -or
        $identity.Version -ne $version -or $identity.ProcessorArchitecture -ne 'x64') {
        throw 'The MSIX identity differs from the configured Partner Center values.'
    }
    if ($manifest.Package.Applications.Application.Executable -ne 'Bardwidth.exe') {
        throw 'The Store manifest does not launch the packaged Bardwidth executable.'
    }
    $visual = $manifest.Package.Applications.Application.VisualElements
    if ($manifest.Package.Properties.Logo -cne 'Assets\StoreLogo.png' -or
        $visual.Square44x44Logo -cne 'Assets\Square44x44Logo.png' -or
        $visual.Square150x150Logo -cne 'Assets\Square150x150Logo.png' -or
        $visual.BackgroundColor -cne 'transparent' -or
        -not $archive.GetEntry('resources.pri') -or $archive.GetEntry('resources.pri').Length -eq 0) {
        throw 'The Store manifest or resource index is missing the shared Bardwidth logos.'
    }
    Assert-BardwidthStoreLogos -Archive $archive
    $blockMap = Read-PackageXml 'AppxBlockMap.xml'
    if ($blockMap.BlockMap.HashMethod -ne 'http://www.w3.org/2001/04/xmlenc#sha256') {
        throw 'The MSIX block map must use SHA-256.'
    }
    $root = Split-Path -Parent $PSScriptRoot
    $pins = @(Get-PinnedRuntimeAssets (Join-Path $root 'src/youtube_runtime.rs') | ForEach-Object {
        [pscustomobject]@{
            Path = "runtime/$($_.File)"
            Bytes = $_.Bytes
            Sha256 = $_.Sha256
        }
    })
    $additional = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'store-assets.json') -Raw | ConvertFrom-Json
    $pins += @($additional.assets | ForEach-Object {
        $folder = if ($_.kind -eq 'model') { 'vision' } else { 'licenses' }
        [pscustomobject]@{
            Path = "$folder/$($_.file)"
            Bytes = $_.bytes
            Sha256 = $_.sha256
        }
    })
    foreach ($pin in $pins) {
        $entry = $archive.GetEntry($pin.Path)
        if (-not $entry -or ($pin.Bytes -gt 0 -and $entry.Length -ne $pin.Bytes) -or $entry.Length -gt 150MB) {
            throw "The package is missing an intact pinned component: $($pin.Path)"
        }
        $stream = $entry.Open()
        $hash = [Security.Cryptography.SHA256]::Create()
        try {
            $digest = [Convert]::ToHexString($hash.ComputeHash($stream)).ToLowerInvariant()
        } finally {
            $hash.Dispose()
            $stream.Dispose()
        }
        if ($digest -ne $pin.Sha256) { throw "A packaged component failed SHA-256 verification: $($pin.Path)" }
    }
    foreach ($required in @('Bardwidth.exe', 'LICENSE', 'THIRD-PARTY-NOTICES.md', 'runtime/components.json')) {
        if (-not $archive.GetEntry($required)) { throw "The package is missing $required." }
    }
} finally {
    $archive.Dispose()
}
Write-Output 'Verified the Store package identity, expected application build and pinned components. Store certification remains pending.'
