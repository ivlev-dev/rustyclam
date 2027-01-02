[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$StagingDir,

    [Parameter(Mandatory = $true)]
    [string]$OutputDir,

    [Parameter(Mandatory = $true)]
    [string]$Version,

    [Parameter(Mandatory = $true)]
    [ValidateSet('amd64', 'arm64')]
    [string]$Arch,

    [Parameter()]
    [string]$Icon = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$wixVersion = '5.0.2'
$archName = $Arch.ToLowerInvariant()
$wixArch = if ($archName -eq 'amd64') { 'x64' } else { 'arm64' }

$versionMatch = [regex]::Match($Version, '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$')
if (-not $versionMatch.Success) {
    throw "Version must be a numeric semver in MAJOR.MINOR.PATCH form (for example 0.1.0). Windows Installer does not support prerelease or build metadata in ProductVersion."
}
$major = [int]$versionMatch.Groups[1].Value
$minor = [int]$versionMatch.Groups[2].Value
$patch = [int]$versionMatch.Groups[3].Value
if ($major -gt 255 -or $minor -gt 255 -or $patch -gt 65535) {
    throw 'MSI version limits: major < 256, minor < 256, patch < 65536.'
}
$msiVersion = "$major.$minor.$patch"

if (-not (Test-Path -LiteralPath $StagingDir -PathType Container)) {
    throw "StagingDir was not found: $StagingDir"
}
$stagingPath = (Resolve-Path -LiteralPath $StagingDir).ProviderPath.TrimEnd('\', '/')

$requiredDirs = @(
    'certs',
    'conf_examples'
)
$requiredFiles = @(
    'rustyclam.exe',
    'rustyclamd.exe',
    'freshclam.exe',
    'libclamav.dll',
    'libfreshclam.dll',
    'libclammspack.dll',
    'libclamunrar.dll',
    'libclamunrar_iface.dll',
    'certs\clamav.crt',
    'README.md',
    'LICENSE',
    'LICENSE-PROTOCOL',
    'LICENSE-APP',
    'OFL.txt'
)
foreach ($directory in $requiredDirs) {
    $path = Join-Path $stagingPath $directory
    if (-not (Test-Path -LiteralPath $path -PathType Container)) {
        throw "Staging directory is missing required directory: $directory"
    }
}
foreach ($file in $requiredFiles) {
    $path = Join-Path $stagingPath $file
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Staging directory is missing required file: $file"
    }
}

$iconPath = $null
if (-not [string]::IsNullOrWhiteSpace($Icon)) {
    if (-not (Test-Path -LiteralPath $Icon -PathType Leaf)) {
        throw "Icon file was not found: $Icon"
    }
    $iconPath = (Resolve-Path -LiteralPath $Icon).ProviderPath
    if ([System.IO.Path]::GetExtension($iconPath).ToLowerInvariant() -ne '.ico') {
        throw 'Icon must be a Windows .ico file. SVG and other formats are not supported by MSI.'
    }
}

$outputPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir)
if (Test-Path -LiteralPath $outputPath -PathType Leaf) {
    throw "OutputDir points to a file: $outputPath"
}
if (-not (Test-Path -LiteralPath $outputPath -PathType Container)) {
    New-Item -ItemType Directory -Path $outputPath -Force | Out-Null
}

$wxsPath = Join-Path $PSScriptRoot 'RustyClam.wxs'
if (-not (Test-Path -LiteralPath $wxsPath -PathType Leaf)) {
    throw "WiX source template was not found: $wxsPath"
}

$installWixScript = Join-Path $PSScriptRoot 'install-wix.ps1'
if (-not (Test-Path -LiteralPath $installWixScript -PathType Leaf)) {
    throw "WiX bootstrap script was not found: $installWixScript"
}
$wixExe = & $installWixScript -WixVersion $wixVersion
if ([string]::IsNullOrWhiteSpace($wixExe) -or -not (Test-Path -LiteralPath $wixExe -PathType Leaf)) {
    throw "Failed to resolve WiX executable: $wixExe"
}

$msiName = "RustyClam-$msiVersion-$archName.msi"
$msiPath = Join-Path $outputPath $msiName
if (Test-Path -LiteralPath $msiPath -PathType Leaf) {
    Remove-Item -LiteralPath $msiPath -Force
}

$intermediateDir = Join-Path ([System.IO.Path]::GetTempPath()) ("rustyclam-msi-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $intermediateDir -Force | Out-Null

$wixArgs = @(
    'build',
    $wxsPath,
    '-arch', $wixArch,
    '-bindpath', "staging=$stagingPath",
    '-d', "Version=$msiVersion",
    '-intermediateFolder', $intermediateDir,
    '-pdbtype', 'none',
    '-o', $msiPath
)
if ($null -ne $iconPath) {
    $wixArgs += @('-d', "IconPath=$iconPath")
}

$exitCode = 1
try {
    Write-Host "Building $msiName for $archName"
    & $wixExe @wixArgs
    $exitCode = $LASTEXITCODE
}
finally {
    Remove-Item -LiteralPath $intermediateDir -Recurse -Force -ErrorAction SilentlyContinue
}

if ($exitCode -ne 0) {
    throw "wix build failed with exit code $exitCode"
}
if (-not (Test-Path -LiteralPath $msiPath -PathType Leaf)) {
    throw "MSI was not produced: $msiPath"
}

Write-Host "MSI created: $msiPath"
