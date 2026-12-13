# Bardwidth v0.14.0
# Verify the publishing identity and timestamp before a portable release is packaged.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string[]]$Files,
    [Parameter(Mandatory)][string]$ExpectedPublisher,
    [string]$ReportPath
)

. (Join-Path $PSScriptRoot 'publishing-common.ps1')
if (-not $IsWindows) { throw 'Authenticode release verification requires Windows.' }
$tool = Get-WindowsSdkTool 'signtool.exe'
$records = foreach ($file in $Files) {
    $path = Assert-RegularFile $file
    if ([IO.Path]::GetExtension($path).ToLowerInvariant() -notin @('.exe', '.dll')) {
        throw 'The first-party signature check only accepts EXE and DLL files.'
    }
    $signature = Get-AuthenticodeSignature -LiteralPath $path
    Assert-AuthenticodeProperties -Signature $signature -ExpectedPublisher $ExpectedPublisher
    $verification = & $tool verify /pa /all /tw /v $path 2>&1
    $exitCode = $LASTEXITCODE
    $verification | ForEach-Object { Write-Host $_ }
    if ($exitCode -ne 0) {
        throw 'SignTool did not verify every signature and timestamp without warnings.'
    }
    [pscustomobject]@{
        File = [IO.Path]::GetFileName($path)
        Sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        Publisher = $signature.SignerCertificate.Subject
        SignerThumbprint = $signature.SignerCertificate.Thumbprint
        TimestampAuthority = $signature.TimeStamperCertificate.Subject
        TimestampThumbprint = $signature.TimeStamperCertificate.Thumbprint
        VerifiedAtUtc = [DateTime]::UtcNow.ToString('o')
    }
}
if ($ReportPath) {
    [pscustomobject]@{
        Version = '0.14.0'
        Files = @($records)
    } |
        ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $ReportPath -Encoding utf8NoBOM
}
Write-Output "Verified $(@($records).Count) first-party signature records."
