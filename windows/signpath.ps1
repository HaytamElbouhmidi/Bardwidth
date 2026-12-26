# Provider selection and SignPath checks shared by CI and offline tests.
. (Join-Path $PSScriptRoot 'publishing-common.ps1')

function Get-WindowsSigningProvider {
    param(
        [string]$Repository, [string]$Ref, [string]$EventName, [string]$Subject,
        [string]$Version, [string]$AzureEnabled, [string]$SignPathEnabled
    )
    if ($Repository -ne 'HaytamElbouhmidi/Bardwidth' -or $Ref -cne 'refs/heads/main') {
        return 'none'
    }
    if ($EventName -ceq 'push') {
        if ($Subject -notlike 'Release Bardwidth v*' -and $Subject -ne 'project creep') { return 'none' }
        if ($Subject -cne "Release Bardwidth v$Version" -and $Subject -cne 'project creep') {
            throw 'Release subject must match the Cargo version.'
        }
    } elseif ($EventName -cne 'workflow_dispatch') {
        return 'none'
    }
    foreach ($switchValue in @($AzureEnabled, $SignPathEnabled)) {
        if ($switchValue -notin @('', 'false', 'true')) { throw 'Signing switches must be true, false or unset.' }
    }
    if ($AzureEnabled -eq 'true' -and $SignPathEnabled -eq 'true') {
        throw 'Choose only one Windows signing provider. Disable Azure before enabling SignPath.'
    }
    if ($SignPathEnabled -eq 'true') { return 'signpath' }
    if ($AzureEnabled -eq 'true') { return 'azure' }
    return 'none'
}

function Assert-SignPathConfiguration {
    param(
        [string]$ApiToken, [string]$OrganizationId, [string]$Project,
        [string]$SigningPolicy, [string]$ArtifactConfiguration, [string]$Publisher
    )
    $id = [guid]::Empty
    if (-not [guid]::TryParse($OrganizationId, [ref]$id) -or $id -eq [guid]::Empty) {
        throw 'Configure a valid SignPath organization ID.'
    }
    foreach ($value in @($ApiToken, $Project, $SigningPolicy, $ArtifactConfiguration, $Publisher)) {
        if ([string]::IsNullOrWhiteSpace($value) -or $value -match '[\r\n]') {
            throw 'Configure the SignPath API token, project, policy, artifact configuration and publisher.'
        }
    }
}

function Assert-SignPathExecutable {
    param([string]$Directory, [string]$Version)
    $files = @(Get-ChildItem -LiteralPath $Directory -Force)
    if ($files.Count -ne 1 -or $files[0].Name -cne 'Bardwidth.exe') {
        throw 'SignPath expects a single Bardwidth.exe.'
    }
    $binary = Assert-RegularFile $files[0].FullName
    Assert-BardwidthProductInfo -Info ([Diagnostics.FileVersionInfo]::GetVersionInfo($binary)) -AppVersion $Version
    return $binary
}
