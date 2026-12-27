# Use the same generated PNGs as the executable, window and Linux launchers.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Destination)

. (Join-Path $PSScriptRoot 'publishing-common.ps1')
$images = Get-BardwidthStoreLogos
$directory = New-Item -ItemType Directory -Path $Destination -ErrorAction Stop
foreach ($image in $images.GetEnumerator()) {
    Copy-Item -LiteralPath $image.Value -Destination (Join-Path $directory.FullName $image.Key)
}
