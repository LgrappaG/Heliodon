<#
.SYNOPSIS
    Installs Heliodon Krita Docker plugin + release `formcore.dll` into `%APPDATA%\krita\pykrita\`.
#>
[CmdletBinding()]
param(
    [switch]$Build
)

$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent $PSScriptRoot
$PluginSrc = Join-Path $RepoRoot 'plugins\krita-heliodon'
$DllPath = Join-Path $RepoRoot 'target\release\formcore.dll'

# Prevent DLL lock if Krita is currently running.
$kritaProc = Get-Process -Name 'krita' -ErrorAction SilentlyContinue
if ($kritaProc) {
    Write-Error "Krita is currently running (PID $($kritaProc.Id)). Please close Krita before installing to avoid locking formcore.dll."
    exit 1
}

if ($Build -or -not (Test-Path $DllPath)) {
    Write-Host "Building release formcore.dll..." -ForegroundColor Cyan
    Push-Location $RepoRoot
    cargo build --release -p formcore-ffi
    $code = $LASTEXITCODE
    Pop-Location
    if ($code -ne 0) {
        exit $code
    }
}

if (-not (Test-Path $DllPath)) {
    Write-Error "Missing release DLL at $DllPath"
    exit 1
}

$PyKrita = Join-Path $env:APPDATA 'krita\pykrita'
$TargetDir = Join-Path $PyKrita 'krita_heliodon'
$DesktopSrc = Join-Path $PluginSrc 'heliodon.desktop'
$DesktopDst = Join-Path $PyKrita 'heliodon.desktop'

New-Item -ItemType Directory -Force -Path $TargetDir | Out-Null

foreach ($pyFile in (Get-ChildItem -Path $PluginSrc -Filter '*.py' -File)) {
    Copy-Item -Force $pyFile.FullName (Join-Path $TargetDir $pyFile.Name)
}
$FontsSrc = Join-Path $PluginSrc 'fonts'
if (Test-Path $FontsSrc) {
    $FontsDst = Join-Path $TargetDir 'fonts'
    New-Item -ItemType Directory -Force -Path $FontsDst | Out-Null
    Copy-Item -Recurse -Force (Join-Path $FontsSrc '*') $FontsDst
}
Copy-Item -Force $DllPath (Join-Path $TargetDir 'formcore.dll')
Copy-Item -Force $DesktopSrc $DesktopDst

Write-Host "Installed Heliodon Krita plugin to $TargetDir and $DesktopDst" -ForegroundColor Green
Write-Host "Launch Krita -> Settings -> Configure Krita -> Python Plugin Manager -> enable 'Heliodon'." -ForegroundColor Cyan
