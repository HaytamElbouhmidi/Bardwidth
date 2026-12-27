# Bardwidth Windows publishing
# Publishing utilities by Haytam Elbouhmidi, Mechanical Engineer.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Get-WindowsSdkTool {
    param([Parameter(Mandatory)][ValidateSet('signtool.exe', 'makeappx.exe', 'makepri.exe')][string]$Name)
    $command = Get-Command $Name -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin'
    $candidate = Get-ChildItem -LiteralPath $kits -Directory -ErrorAction Stop |
        Where-Object { $_.Name -match '^10\.0\.\d+\.\d+$' } |
        Sort-Object { [version]$_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName "x64/$Name" } |
        Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
        Select-Object -First 1
    if (-not $candidate) { throw "Install the Windows SDK to provide $Name." }
    return $candidate
}

function Get-BardwidthStoreLogos {
    $source = Join-Path (Split-Path -Parent $PSScriptRoot) 'assets/branding'
    $images = @{}
    # Keep unqualified defaults at 100%. Windows resolves higher scales via resources.pri.
    $baseSizes = @{ Square44x44Logo = 44; Square150x150Logo = 150; StoreLogo = 50 }
    foreach ($base in $baseSizes.GetEnumerator()) {
        foreach ($factor in 1, 2, 4) {
            $suffix = if ($factor -eq 1) { '' } else { ".scale-$($factor * 100)" }
            $images["$($base.Key)$suffix.png"] = Join-Path $source "bardwidth-$($base.Value * $factor).png"
        }
    }
    # Use the transparent artwork directly in Start, search, Alt+Tab and the taskbar.
    foreach ($size in 16, 20, 24, 30, 32, 36, 40, 44, 48, 60, 64, 72, 80, 96, 256) {
        foreach ($suffix in '', '_altform-unplated', '_altform-lightunplated') {
            $images["Square44x44Logo.targetsize-$size$suffix.png"] = Join-Path $source "bardwidth-$size.png"
        }
    }
    return $images
}

function New-BardwidthStoreLogoIndex {
    param([Parameter(Mandatory)][string]$Stage, [Parameter(Mandatory)][string]$OutputDirectory)
    $makePri = Get-WindowsSdkTool 'makepri.exe'
    $manifest = Join-Path $Stage 'AppxManifest.xml'
    $config = Join-Path $PSScriptRoot 'store-priconfig.xml'
    $index = Join-Path $Stage 'resources.pri'
    $dump = Join-Path $OutputDirectory 'store-resources.xml'
    & $makePri new /pr $Stage /cf $config /mn $manifest /of $index | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'MakePri could not index the Store logos.' }
    & $makePri dump /if $index /of $dump /dt detailed | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'MakePri could not inspect the Store resource index.' }
    [xml]$resources = Get-Content -LiteralPath $dump -Raw
    $assets = $resources.SelectNodes('//ResourceMapSubtree[@name="Files"]/ResourceMapSubtree[@name="Assets"]/NamedResource')
    foreach ($image in (Get-BardwidthStoreLogos).Keys) {
        $base = $image.Split('.')[0] + '.png'
        $group = $assets | Where-Object { $_.name -ceq $base }
        if (-not $group -or $group.Candidate.Value -cnotcontains "Assets\$image") {
            throw "Windows cannot resolve the $image variant of $base."
        }
    }
}

function Assert-BardwidthStoreLogos {
    param([Parameter(Mandatory)][IO.Compression.ZipArchive]$Archive)
    $images = Get-BardwidthStoreLogos
    $assets = @($Archive.Entries | Where-Object { $_.FullName -like 'Assets/*' })
    if ($assets.Count -ne $images.Count) { throw 'Unexpected Store logo set.' }
    foreach ($image in $images.GetEnumerator()) {
        $entry = $Archive.GetEntry("Assets/$($image.Key)")
        $source = Get-Item -LiteralPath $image.Value
        if (-not $entry -or $entry.Length -ne $source.Length -or $entry.Length -gt 1MB) {
            throw "Missing or damaged Store logo $($image.Key)."
        }
        $stream = $entry.Open()
        try { $actual = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash }
        finally { $stream.Dispose() }
        if ($actual -cne (Get-FileHash -LiteralPath $source.FullName -Algorithm SHA256).Hash) {
            throw "Store logo $($image.Key) differs from $($source.Name)."
        }
    }
}

function Assert-RegularFile {
    param([Parameter(Mandatory)][string]$Path)
    $item = Get-Item -LiteralPath $Path -ErrorAction Stop
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Publishing input must be a regular file without a reparse point.'
    }
    return $item.FullName
}

function Assert-BardwidthProductInfo {
    param(
        [Parameter(Mandatory)][psobject]$Info,
        [Parameter(Mandatory)][string]$AppVersion
    )
    # Cargo and release tags use three components. New EXEs display the complete MSIX version.
    $expected = Get-StoreVersion $AppVersion
    if ([version]$AppVersion -le [version]'1.0.1') { $expected = $AppVersion }
    if ($Info.ProductName -cne 'Bardwidth' -or $Info.ProductVersion -cne $expected -or
        $Info.FileVersion -cne $expected) {
        throw "Expected Bardwidth.exe to identify itself as Bardwidth with product and file version $expected."
    }
}

function Get-PinnedRuntimeAssets {
    param([Parameter(Mandatory)][string]$Source)
    $text = Get-Content -LiteralPath $Source -Raw
    $blocks = [regex]::Matches($text, '(?s)#\[cfg\(windows\)\]\s*const (HELPER|NODE): Asset = Asset \{(.*?)\};')
    if ($blocks.Count -ne 2) { throw 'Expected two Windows runtime pins in youtube_runtime.rs.' }
    $assets = foreach ($block in $blocks) {
        $body = $block.Groups[2].Value
        $fields = @{}
        foreach ($name in @('file', 'url', 'sha256')) {
            $match = [regex]::Match($body, $name + ':\s*"([^"]+)"')
            if (-not $match.Success) { throw "Missing runtime pin field $name." }
            $fields[$name] = $match.Groups[1].Value
        }
        $size = [regex]::Match($body, 'bytes:\s*([0-9_]+)')
        $url = [uri]$fields.url
        if (-not $size.Success -or $fields.sha256 -notmatch '^[a-f0-9]{64}$' -or
            $fields.file -notmatch '^[A-Za-z0-9_.-]+\.exe$' -or
            $url.Scheme -ne 'https' -or $url.Host -notin @('github.com', 'nodejs.org')) {
            throw 'A runtime pin has an unexpected format or origin.'
        }
        [pscustomobject]@{
            Name = $block.Groups[1].Value
            File = $fields.file
            Url = $fields.url
            Bytes = [long]$size.Groups[1].Value.Replace('_', '')
            Sha256 = $fields.sha256
        }
    }
    if (@($assets | Select-Object -ExpandProperty Name -Unique).Count -ne 2) {
        throw 'Runtime pins must contain one helper and one Node executable.'
    }
    return @($assets)
}

function Get-StoreVersion {
    param([Parameter(Mandatory)][string]$AppVersion)
    if ($AppVersion -notmatch '^(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})\z') {
        throw 'Store packaging requires a stable three-part application version.'
    }
    $major = [long]$Matches[1]
    $minor = [long]$Matches[2]
    $build = [long]$Matches[3]
    if ($major -gt 65535 -or $minor -gt 65535 -or $build -gt 65535) {
        throw 'The application version exceeds the MSIX component range.'
    }
    # Historical packages through 1.0.1 used an offset. Their last MSIX was 2.0.1.0.
    if ([version]$AppVersion -le [version]'1.0.1') {
        $major += 1
    } elseif ([version]$AppVersion -lt [version]'2.0.2') {
        throw 'The first release with matching app and Store versions is 2.0.2.'
    }
    return "$major.$minor.$build.0"
}

function Assert-PackagedExecutable {
    param(
        [Parameter(Mandatory)][IO.Compression.ZipArchive]$Archive,
        [Parameter(Mandatory)][string]$Executable
    )
    $binary = Assert-RegularFile $Executable
    $bytes = (Get-Item -LiteralPath $binary).Length
    if ($bytes -le 0 -or $bytes -gt 128MB) { throw 'The expected Bardwidth executable has an unsupported size.' }
    $entries = @($Archive.Entries | Where-Object { $_.FullName -ieq 'Bardwidth.exe' })
    if ($entries.Count -ne 1 -or $entries[0].FullName -cne 'Bardwidth.exe' -or $entries[0].Length -ne $bytes) {
        throw 'The MSIX must contain one Bardwidth.exe with the expected build size.'
    }
    $expected = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash
    $stream = $entries[0].Open()
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        $buffer = [byte[]]::new(65536)
        $total = 0L
        while (($count = $stream.Read($buffer, 0, $buffer.Length)) -gt 0) {
            $total += $count
            if ($total -gt $bytes) { throw 'The packaged executable exceeds the expected build size.' }
            $hash.TransformBlock($buffer, 0, $count, $buffer, 0) | Out-Null
        }
        $hash.TransformFinalBlock([byte[]]::new(0), 0, 0) | Out-Null
        $actual = [Convert]::ToHexString($hash.Hash)
        if ($total -ne $bytes -or -not [string]::Equals($actual, $expected, [StringComparison]::OrdinalIgnoreCase)) {
            throw 'The packaged Bardwidth executable differs from the expected release build.'
        }
    } finally {
        $hash.Dispose()
        $stream.Dispose()
    }
    return [pscustomobject]@{ Path = 'Bardwidth.exe'; Bytes = $bytes; Sha256 = $expected.ToLowerInvariant() }
}

function Assert-AuthenticodeProperties {
    param(
        [Parameter(Mandatory)]$Signature,
        [Parameter(Mandatory)][string]$ExpectedPublisher
    )
    if ([string]::IsNullOrWhiteSpace($ExpectedPublisher)) {
        throw 'The expected certificate publisher must be configured explicitly.'
    }
    if ($Signature.Status.ToString() -ne 'Valid' -or -not $Signature.SignerCertificate) {
        throw 'The file does not have a valid trusted Authenticode signature.'
    }
    if (-not [string]::Equals($Signature.SignerCertificate.Subject, $ExpectedPublisher, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'The Authenticode publisher differs from the configured certificate subject.'
    }
    if (-not $Signature.TimeStamperCertificate) {
        throw 'The Authenticode signature has no verified timestamp certificate.'
    }
    if ($Signature.SignatureType.ToString() -ne 'Authenticode') {
        throw 'An embedded Authenticode signature is required for first-party executables.'
    }
}

function Invoke-VerifiedDownload {
    param(
        [Parameter(Mandatory)][uri]$Uri,
        [Parameter(Mandatory)][string]$Destination,
        [Parameter(Mandatory)][ValidatePattern('^[a-fA-F0-9]{64}$')][string]$Sha256,
        [long]$ExpectedBytes = 0,
        [long]$MaximumBytes = 150MB
    )
    if ($Uri.Scheme -ne 'https') { throw 'Publishing downloads require HTTPS.' }
    if (Test-Path -LiteralPath $Destination) { throw 'The download destination already exists.' }
    $temporary = $Destination + '.' + [guid]::NewGuid().ToString('N') + '.part'
    $handler = [Net.Http.HttpClientHandler]::new()
    $handler.MaxAutomaticRedirections = 5
    $client = [Net.Http.HttpClient]::new($handler)
    $deadline = [Threading.CancellationTokenSource]::new(180000)
    $client.Timeout = [TimeSpan]::FromMinutes(3)
    $client.DefaultRequestHeaders.UserAgent.ParseAdd('Bardwidth-Publishing/0.19.0')
    try {
        $response = $client.GetAsync($Uri, [Net.Http.HttpCompletionOption]::ResponseHeadersRead, $deadline.Token).GetAwaiter().GetResult()
        try {
            $response.EnsureSuccessStatusCode() | Out-Null
            if ($response.RequestMessage.RequestUri.Scheme -ne 'https') { throw 'The download redirected away from HTTPS.' }
            $length = $response.Content.Headers.ContentLength
            if ($length -and ($length -gt $MaximumBytes -or ($ExpectedBytes -gt 0 -and $length -ne $ExpectedBytes))) {
                throw 'The download has an unexpected size.'
            }
            $inputStream = $response.Content.ReadAsStreamAsync().GetAwaiter().GetResult()
            $outputStream = [IO.File]::Open($temporary, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
            try {
                $buffer = [byte[]]::new(65536)
                $total = 0L
                while (($count = $inputStream.ReadAsync($buffer, 0, $buffer.Length, $deadline.Token).GetAwaiter().GetResult()) -gt 0) {
                    $total += $count
                    if ($total -gt $MaximumBytes -or ($ExpectedBytes -gt 0 -and $total -gt $ExpectedBytes)) {
                        throw 'The download exceeded its size limit.'
                    }
                    $outputStream.Write($buffer, 0, $count)
                }
            } finally {
                $outputStream.Dispose()
                $inputStream.Dispose()
            }
            if ($ExpectedBytes -gt 0 -and $total -ne $ExpectedBytes) { throw 'The download was incomplete.' }
            $hash = (Get-FileHash -LiteralPath $temporary -Algorithm SHA256).Hash
            if (-not [string]::Equals($hash, $Sha256, [StringComparison]::OrdinalIgnoreCase)) {
                throw 'The publishing download failed SHA-256 verification.'
            }
            Move-Item -LiteralPath $temporary -Destination $Destination
        } finally {
            $response.Dispose()
        }
    } finally {
        $client.Dispose()
        $deadline.Dispose()
        if (Test-Path -LiteralPath $temporary) { Remove-Item -LiteralPath $temporary }
    }
}
