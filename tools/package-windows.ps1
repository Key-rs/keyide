#requires -Version 5.1
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$Offline,
    [string]$OutputDir = '',
    [string]$Makensis = 'makensis.exe',
    [string]$UpdateManifestUrl = '',
    [string]$UpdatePublicKey = '',
    [string]$UpdateDownloadHosts = '',
    [switch]$RequireAuthenticode
)

$ErrorActionPreference = 'Stop'

$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = Join-Path $repo 'dist'
}
$OutputDir = [System.IO.Path]::GetFullPath($OutputDir)
$appCargo = Join-Path $repo 'app\Cargo.toml'
$appToml = Get-Content -LiteralPath $appCargo -Raw
$versionMatch = [regex]::Match($appToml, '(?ms)^\[package\].*?^version\s*=\s*"([^"]+)"')
if (-not $versionMatch.Success) {
    throw "Could not read the package version from $appCargo"
}
$version = $versionMatch.Groups[1].Value
$versionCore = ($version -split '[-+]')[0]
$versionParts = @($versionCore -split '\.')
if ($versionParts.Count -lt 3 -or ($versionParts | Where-Object { $_ -notmatch '^\d+$' })) {
    throw "Cannot derive numeric NSIS file version from '$version'"
}
$fileVersion = "$($versionParts[0]).$($versionParts[1]).$($versionParts[2]).0"

$targetDir = $env:CARGO_TARGET_DIR
if ([string]::IsNullOrWhiteSpace($targetDir)) {
    $targetDir = Join-Path $repo 'target'
} elseif (-not [IO.Path]::IsPathRooted($targetDir)) {
    $targetDir = Join-Path $repo $targetDir
}
$releaseExe = Join-Path $targetDir 'release\keyide.exe'
$updaterExe = Join-Path $targetDir 'release\keyide-updater.exe'

if (-not [string]::IsNullOrWhiteSpace($UpdateManifestUrl)) {
    $env:KEYIDE_UPDATE_MANIFEST_URL = $UpdateManifestUrl.Trim()
}
if (-not [string]::IsNullOrWhiteSpace($UpdatePublicKey)) {
    $env:KEYIDE_UPDATE_PUBLIC_KEY = $UpdatePublicKey.Trim()
}
if (-not [string]::IsNullOrWhiteSpace($UpdateDownloadHosts)) {
    $env:KEYIDE_UPDATE_DOWNLOAD_HOSTS = $UpdateDownloadHosts.Trim()
}
if ($RequireAuthenticode) {
    $env:KEYIDE_UPDATE_REQUIRE_AUTHENTICODE = '1'
}

if (-not $SkipBuild) {
    Push-Location $repo
    try {
        $env:CARGO_PROFILE_RELEASE_DEBUG = '0'
        $cargoArgs = @('build', '--release', '--locked', '-p', 'keyide', '-p', 'keyide-updater')
        if ($Offline) {
            $cargoArgs += '--offline'
        }
        & cargo @cargoArgs
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
}

if (-not (Test-Path -LiteralPath $releaseExe -PathType Leaf)) {
    throw "Release binary not found: $releaseExe"
}
if (-not (Test-Path -LiteralPath $updaterExe -PathType Leaf)) {
    throw "Updater helper not found: $updaterExe"
}

$compiler = Get-Command -Name $Makensis -CommandType Application
New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null
$fileName = "KeyIDE-$version-windows-x64-Setup.exe"
$installer = Join-Path $OutputDir $fileName
$definition = Join-Path $repo 'packaging\windows\KeyIDE.nsi'
& $compiler.Source '/V2' '/WX' '/INPUTCHARSET' 'UTF8' "/DAPP_VERSION=$version" "/DFILE_VERSION=$fileVersion" "/DREPO=$repo" `
    "/DRELEASE_EXE=$releaseExe" "/DUPDATER_EXE=$updaterExe" "/DSETUP_EXE=$installer" $definition
if ($LASTEXITCODE -ne 0) {
    throw "NSIS installer compilation failed with exit code $LASTEXITCODE"
}

$stream = [IO.File]::OpenRead($installer)
$sha256 = [Security.Cryptography.SHA256]::Create()
try {
    $hash = [BitConverter]::ToString($sha256.ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
} finally {
    $sha256.Dispose()
    $stream.Dispose()
}
Set-Content -LiteralPath "$installer.sha256" -Value "$hash  $fileName" -Encoding Ascii
Write-Host "Installer: $installer"
Write-Host "SHA-256:   $hash"
