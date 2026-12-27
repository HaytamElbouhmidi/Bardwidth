# Bardwidth v0.19.0
# Build an unsigned Partner Center input with exact configured Store identity.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Executable,
    [Parameter(Mandatory)][string]$IdentityName,
    [Parameter(Mandatory)][string]$Publisher,
    [Parameter(Mandatory)][string]$PublisherDisplayName,
    [Parameter(Mandatory)][string]$DisplayName,
    [string]$OutputDirectory = 'store-dist'
)

. (Join-Path $PSScriptRoot 'publishing-common.ps1')
if (-not $IsWindows) { throw 'MSIX packaging requires the Windows SDK on Windows.' }
$root = Split-Path -Parent $PSScriptRoot
if ($IdentityName -notmatch '^[A-Za-z0-9.-]{3,50}$' -or $IdentityName -match '^(?i)(example|placeholder|contoso)') {
    throw 'Copy the exact Package Identity Name from the reserved product in Partner Center.'
}
if ($Publisher -notmatch '^CN=' -or $Publisher -match '(?i)(placeholder|contoso|example)') {
    throw 'Copy the exact Package Identity Publisher from Partner Center.'
}
[Security.Cryptography.X509Certificates.X500DistinguishedName]::new($Publisher) | Out-Null
if ([string]::IsNullOrWhiteSpace($PublisherDisplayName) -or [string]::IsNullOrWhiteSpace($DisplayName)) {
    throw 'Use the Publisher Display Name and reserved product name from Partner Center.'
}
$binary = Assert-RegularFile $Executable
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Choose a new output folder for Store packaging.' }
$output = New-Item -ItemType Directory -Path $OutputDirectory
$stage = New-Item -ItemType Directory -Path (Join-Path $output.FullName 'package')
$vision = New-Item -ItemType Directory -Path (Join-Path $stage.FullName 'vision')
$metadata = & cargo metadata --locked --no-deps --format-version 1 --manifest-path (Join-Path $root 'Cargo.toml') | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'Cargo could not provide the package version.' }
$app = @($metadata.packages | Where-Object { $_.name -eq 'bardwidth' })
if ($app.Count -ne 1) { throw 'Expected one Bardwidth package in Cargo metadata.' }
$version = Get-StoreVersion $app[0].version
Assert-BardwidthProductInfo -Info ([Diagnostics.FileVersionInfo]::GetVersionInfo($binary)) -AppVersion $app[0].version
& (Join-Path $PSScriptRoot 'make-store-assets.ps1') -Destination (Join-Path $stage.FullName 'Assets')

$nameXml = [Security.SecurityElement]::Escape($IdentityName)
$publisherXml = [Security.SecurityElement]::Escape($Publisher)
$publisherDisplayXml = [Security.SecurityElement]::Escape($PublisherDisplayName)
$displayXml = [Security.SecurityElement]::Escape($DisplayName)
$tested = [Environment]::OSVersion.Version.ToString(4)
$manifest = @"
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:uap10="http://schemas.microsoft.com/appx/manifest/uap/windows10/10"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
         IgnorableNamespaces="uap uap10 rescap">
  <Identity Name="$nameXml" Publisher="$publisherXml" Version="$version" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>$displayXml</DisplayName>
    <PublisherDisplayName>$publisherDisplayXml</PublisherDisplayName>
    <Description>Adaptive music for gaming with local screen recognition.</Description>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>
  <Resources><Resource Language="en-us" /></Resources>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="$tested" />
  </Dependencies>
  <Applications>
    <Application Id="Bardwidth" Executable="Bardwidth.exe"
                 uap10:RuntimeBehavior="packagedClassicApp" uap10:TrustLevel="mediumIL">
      <uap:VisualElements DisplayName="$displayXml" Description="Adaptive music for gaming"
                          Square150x150Logo="Assets\Square150x150Logo.png"
                          Square44x44Logo="Assets\Square44x44Logo.png" BackgroundColor="transparent" />
    </Application>
  </Applications>
  <Capabilities>
    <Capability Name="internetClient" />
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>
</Package>
"@
$manifestPath = Join-Path $stage.FullName 'AppxManifest.xml'
$manifest | Set-Content -LiteralPath $manifestPath -Encoding utf8NoBOM
# Build the icon index before copying the runtime so that only logo variants and
# the manifest are indexed. Keep all scales in the same MSIX.
New-BardwidthStoreLogoIndex -Stage $stage.FullName -OutputDirectory $output.FullName
Copy-Item -LiteralPath $binary -Destination (Join-Path $stage.FullName 'Bardwidth.exe')
foreach ($name in @('LICENSE', 'THIRD-PARTY-NOTICES.md')) {
    Copy-Item -LiteralPath (Join-Path $root $name) -Destination $stage.FullName
}

$assets = Get-PinnedRuntimeAssets (Join-Path $root 'src/youtube_runtime.rs')
& (Join-Path $PSScriptRoot 'prepare-portable-runtime.ps1') -Directory $stage.FullName
$additional = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'store-assets.json') -Raw | ConvertFrom-Json
foreach ($asset in $additional.assets | Where-Object { $_.kind -eq 'model' }) {
    Invoke-VerifiedDownload -Uri $asset.url -Destination (Join-Path $vision.FullName $asset.file) -Sha256 $asset.sha256 -ExpectedBytes $asset.bytes
}

$package = Join-Path $output.FullName "Bardwidth-Store-x64-$version.msix"
$makeAppx = Get-WindowsSdkTool 'makeappx.exe'
& $makeAppx pack /v /h SHA256 /no /d $stage.FullName /p $package
if ($LASTEXITCODE -ne 0) { throw 'MakeAppx rejected the Store package.' }
& (Join-Path $PSScriptRoot 'verify-store-package.ps1') -Package $package -Executable $binary -IdentityName $IdentityName -Publisher $Publisher -AppVersion $app[0].version
[pscustomobject]@{
    ToolVersion = '0.19.0'
    ApplicationVersion = $app[0].version
    PackageVersion = $version
    IdentityName = $IdentityName
    Publisher = $Publisher
    Package = [IO.Path]::GetFileName($package)
    Sha256 = (Get-FileHash -LiteralPath $package -Algorithm SHA256).Hash.ToLowerInvariant()
    ApplicationSha256 = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant()
    BuiltAtUtc = [DateTime]::UtcNow.ToString('o')
    Validation = 'MakeAppx structural checks, exact application build and bundled-file verification passed'
    Signing = 'Unsigned Partner Center input. Microsoft signs an approved Store package.'
    Certification = 'Not submitted or approved'
    RuntimeAssets = @($assets)
} | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $output.FullName 'publishing-report.json') -Encoding utf8NoBOM
Write-Output "Prepared Partner Center input: $package"
