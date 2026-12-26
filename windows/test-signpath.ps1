# No account, credentials, network access or signing service required.
. (Join-Path $PSScriptRoot 'signpath.ps1')

function Assert-SigningRejected {
    param([scriptblock]$Operation)
    try { & $Operation | Out-Null } catch { return }
    throw 'An invalid signing request was accepted.'
}

$release = @{
    Repository = 'HaytamElbouhmidi/Bardwidth'
    Ref = 'refs/heads/main'
    EventName = 'push'
    Subject = 'Release Bardwidth v1.0.0'
    Version = '1.0.0'
}
if ((Get-WindowsSigningProvider @release) -ne 'none') { throw 'Signing must be opt-in.' }
if ((Get-WindowsSigningProvider @release -AzureEnabled true) -ne 'azure') { throw 'Azure selection failed.' }
if ((Get-WindowsSigningProvider @release -SignPathEnabled true) -ne 'signpath') { throw 'SignPath selection failed.' }
Assert-SigningRejected { Get-WindowsSigningProvider @release -AzureEnabled true -SignPathEnabled true }
Assert-SigningRejected { Get-WindowsSigningProvider @release -SignPathEnabled 'tru' }
foreach ($change in @(
    @{ Repository = 'fork/Bardwidth' }, @{ Ref = 'refs/heads/development-test' },
    @{ Ref = 'refs/heads/MAIN' }, @{ EventName = 'pull_request' },
    @{ EventName = 'pull_request_target' }, @{ Subject = 'Documentation update' }
)) {
    $other = $release.Clone()
    foreach ($field in $change.Keys) { $other[$field] = $change[$field] }
    if ((Get-WindowsSigningProvider @other -SignPathEnabled true) -ne 'none') {
        throw 'A non-release build could sign.'
    }
}
$release.Subject = 'Release Bardwidth v1.0.1'
Assert-SigningRejected { Get-WindowsSigningProvider @release -SignPathEnabled true }
$release.Subject = 'project creep'
if ((Get-WindowsSigningProvider @release -SignPathEnabled true) -ne 'signpath') { throw 'Legacy release trigger failed.' }
$release.Subject = ''
$release.EventName = 'workflow_dispatch'
if ((Get-WindowsSigningProvider @release -SignPathEnabled true) -ne 'signpath') { throw 'Manual signing failed.' }

$config = @{
    ApiToken = 'test'
    OrganizationId = [guid]::NewGuid().ToString()
    Project = 'bardwidth'
    SigningPolicy = 'release'
    ArtifactConfiguration = 'windows'
    Publisher = 'CN=Test publisher'
}
Assert-SignPathConfiguration @config
foreach ($field in $config.Keys) {
    $invalid = $config.Clone()
    $invalid[$field] = ' '
    Assert-SigningRejected { Assert-SignPathConfiguration @invalid }
}
$config.OrganizationId = [guid]::Empty.ToString()
Assert-SigningRejected { Assert-SignPathConfiguration @config }

$stage = Join-Path ([IO.Path]::GetTempPath()) ('Bardwidth-signpath-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
try {
    Assert-SigningRejected { Assert-SignPathExecutable -Directory $stage -Version '1.0.0' }
    'invalid' | Set-Content -LiteralPath (Join-Path $stage 'Bardwidth.exe')
    Assert-SigningRejected { Assert-SignPathExecutable -Directory $stage -Version '1.0.0' }
    'unexpected' | Set-Content -LiteralPath (Join-Path $stage 'Node.exe')
    Assert-SigningRejected { Assert-SignPathExecutable -Directory $stage -Version '1.0.0' }
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
Write-Output 'Passed Windows signing provider selection, SignPath configuration and input checks.'
