# Bardwidth v0.14.0
# Bundle the same pinned music helpers used by the application.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Directory)

. (Join-Path $PSScriptRoot 'publishing-common.ps1')
$root = Split-Path -Parent $PSScriptRoot
$destination = Get-Item -LiteralPath $Directory
if (-not $destination.PSIsContainer -or ($destination.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'The portable package destination must be a regular directory.'
}
$runtime = New-Item -ItemType Directory -Path (Join-Path $destination.FullName 'runtime')
$licenses = New-Item -ItemType Directory -Path (Join-Path $destination.FullName 'licenses')
$assets = Get-PinnedRuntimeAssets (Join-Path $root 'src/youtube_runtime.rs')
$components = foreach ($asset in $assets) {
    Invoke-VerifiedDownload -Uri $asset.Url -Destination (Join-Path $runtime.FullName $asset.File) -Sha256 $asset.Sha256 -ExpectedBytes $asset.Bytes
    [ordered]@{
        name = if ($asset.Name -eq 'HELPER') { 'yt-dlp' } else { 'node' }
        file = $asset.File
        bytes = $asset.Bytes
        sha256 = $asset.Sha256
    }
}
[ordered]@{
    schema_version = 1
    components = @($components)
} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $runtime.FullName 'components.json') -Encoding utf8NoBOM
$additional = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'store-assets.json') -Raw | ConvertFrom-Json
foreach ($asset in $additional.assets | Where-Object { $_.kind -eq 'license' }) {
    Invoke-VerifiedDownload -Uri $asset.url -Destination (Join-Path $licenses.FullName $asset.file) -Sha256 $asset.sha256 -ExpectedBytes $asset.bytes
}
Write-Host 'Bundled pinned yt-dlp, Node.js and upstream license notices.'
