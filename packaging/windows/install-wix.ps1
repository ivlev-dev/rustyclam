[CmdletBinding()]
param(
    [Parameter()]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$WixVersion = '5.0.2'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

function Get-WixVersionOutput {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Executable
    )

    try {
        $output = & $Executable --version 2>$null
        if ($LASTEXITCODE -ne 0) {
            return $null
        }
        $text = ($output | Out-String).Trim()
        if ($text.Length -eq 0) {
            return $null
        }
        return $text
    }
    catch {
        return $null
    }
}

$major = $WixVersion.Split('.')[0]

$existing = Get-Command wix -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if ($null -ne $existing) {
    $existingVersion = Get-WixVersionOutput -Executable $existing.Source
    if ($null -ne $existingVersion -and $existingVersion.StartsWith("$major.")) {
        return $existing.Source
    }
}

$tempRoot = if (-not [string]::IsNullOrWhiteSpace($env:RUNNER_TEMP)) {
    $env:RUNNER_TEMP
}
else {
    [System.IO.Path]::GetTempPath()
}
$toolDir = Join-Path $tempRoot "rustyclam-wix-$WixVersion"
$toolExe = Join-Path $toolDir 'wix.exe'

if (Test-Path -LiteralPath $toolExe -PathType Leaf) {
    $toolVersion = Get-WixVersionOutput -Executable $toolExe
    if ($null -ne $toolVersion -and $toolVersion.StartsWith("$major.")) {
        return $toolExe
    }
}
if (Test-Path -LiteralPath $toolDir) {
    Remove-Item -LiteralPath $toolDir -Recurse -Force
}

$dotnet = Get-Command dotnet -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if ($null -eq $dotnet) {
    throw 'dotnet was not found in PATH. Install the .NET runtime or SDK to install WiX as a .NET tool.'
}

New-Item -ItemType Directory -Path $toolDir -Force | Out-Null
Write-Host "Installing WiX $WixVersion into $toolDir"
& $dotnet.Source tool install wix --tool-path $toolDir --version $WixVersion | Out-Host
if ($LASTEXITCODE -ne 0) {
    throw "dotnet tool install wix failed with exit code $LASTEXITCODE"
}

if (-not (Test-Path -LiteralPath $toolExe -PathType Leaf)) {
    throw "WiX executable was not found after installation: $toolExe"
}

$installedVersion = Get-WixVersionOutput -Executable $toolExe
if ($null -eq $installedVersion -or -not $installedVersion.StartsWith("$major.")) {
    throw "Installed WiX has an unexpected version: $installedVersion"
}

return $toolExe
