<#
.SYNOPSIS
    Heliodon (ProjectY) Windows pre-flight environment checker (strictly non-destructive).
.DESCRIPTION
    Verifies Rust/MSVC, Android NDK/JDK/Gradle targets, naga-cli, Python/ruff,
    Node/pnpm, and Windows Krita x64 runtime paths. Prints 1-line fix commands
    for any missing tools or environment variables.
#>
[CmdletBinding()]
param(
    [switch]$SoftExit
)

$ErrorActionPreference = 'Continue'

$script:PassCount = 0
$script:WarnCount = 0
$script:FailCount = 0
$script:Results = New-Object System.Collections.Generic.List[object]

function Add-CheckResult {
    param(
        [Parameter(Mandatory = $true)][ValidateSet('PASS', 'WARN', 'FAIL')][string]$Status,
        [Parameter(Mandatory = $true)][string]$Check,
        [Parameter(Mandatory = $true)][string]$Detail,
        [string]$Fix = ''
    )

    switch ($Status) {
        'PASS' { $script:PassCount++; $color = 'Green' }
        'WARN' { $script:WarnCount++; $color = 'Yellow' }
        'FAIL' { $script:FailCount++; $color = 'Red' }
    }

    $tag = "[$Status]"
    Write-Host ("{0,-6} {1,-28} {2}" -f $tag, $Check, $Detail) -ForegroundColor $color
    if ($Fix) {
        Write-Host ("       Fix: {0}" -f $Fix) -ForegroundColor DarkGray
    }

    $script:Results.Add([pscustomobject]@{
        Status = $Status
        Check  = $Check
        Detail = $Detail
        Fix    = $Fix
    })
}

function Parse-SemVer {
    param([string]$Text)
    if ($Text -match '(\d+)\.(\d+)\.(\d+)') {
        return [version]::new([int]$Matches[1], [int]$Matches[2], [int]$Matches[3])
    }
    return $null
}

Write-Host "=== Heliodon (ProjectY) Windows Environment Doctor ===" -ForegroundColor Cyan

# 1. Rust & Cargo (MSRV >= 1.87.0 for wgpu 31.x) + MSVC
$rustcCmd = Get-Command rustc -ErrorAction SilentlyContinue
$cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
if ($rustcCmd -and $cargoCmd) {
    $rustcVerStr = (& rustc --version 2>$null) -join ' '
    $cargoVerStr = (& cargo --version 2>$null) -join ' '
    $rustcVer = Parse-SemVer $rustcVerStr
    $minRust = [version]::new(1, 87, 0)
    if ($rustcVer -and $rustcVer -ge $minRust) {
        Add-CheckResult 'PASS' 'Rust / Cargo' "$rustcVerStr | $cargoVerStr"
    }
    else {
        Add-CheckResult 'FAIL' 'Rust / Cargo' "$rustcVerStr (requires >= 1.87.0 for wgpu 31)" 'rustup update stable'
    }
}
else {
    Add-CheckResult 'FAIL' 'Rust / Cargo' 'rustc or cargo not found on PATH' 'winget install Rustlang.Rustup'
}

$installedTargets = @()
if (Get-Command rustup -ErrorAction SilentlyContinue) {
    $installedTargets = @(& rustup target list --installed 2>$null)
}

if ($installedTargets -contains 'x86_64-pc-windows-msvc') {
    Add-CheckResult 'PASS' 'Rust MSVC Target' 'x86_64-pc-windows-msvc installed'
}
else {
    Add-CheckResult 'FAIL' 'Rust MSVC Target' 'x86_64-pc-windows-msvc missing' 'rustup target add x86_64-pc-windows-msvc'
}

# Check MSVC link.exe via PATH or vswhere
$linkCmd = Get-Command link.exe -ErrorAction SilentlyContinue
$hasMsvcTools = $false
if ($linkCmd -and ($linkCmd.Source -match 'MSVC|Microsoft Visual Studio')) {
    $hasMsvcTools = $true
    Add-CheckResult 'PASS' 'MSVC Build Tools' $linkCmd.Source
}
else {
    $vsWhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vsWhere) {
        $vsPath = (& $vsWhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null) | Select-Object -First 1
        if ($vsPath) {
            $hasMsvcTools = $true
            Add-CheckResult 'PASS' 'MSVC Build Tools' "VS C++ Tools found at $vsPath"
        }
    }
}
if (-not $hasMsvcTools) {
    Add-CheckResult 'FAIL' 'MSVC Build Tools' 'MSVC C++ linker (link.exe) / VS Build Tools not detected' 'winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --quiet --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"'
}

# 2. Rust Android & Optional WASM Targets
$missingAndroidTargets = @()
foreach ($t in @('aarch64-linux-android', 'x86_64-linux-android')) {
    if ($installedTargets -notcontains $t) { $missingAndroidTargets += $t }
}
if ($missingAndroidTargets.Count -eq 0) {
    Add-CheckResult 'PASS' 'Rust Android Targets' 'aarch64-linux-android, x86_64-linux-android'
}
else {
    Add-CheckResult 'FAIL' 'Rust Android Targets' ("Missing: " + ($missingAndroidTargets -join ', ')) 'rustup target add aarch64-linux-android x86_64-linux-android'
}

if ($installedTargets -contains 'wasm32-unknown-unknown') {
    Add-CheckResult 'PASS' 'Rust WASM Target (Opt A)' 'wasm32-unknown-unknown installed'
}
else {
    Add-CheckResult 'WARN' 'Rust WASM Target (Opt A)' 'wasm32-unknown-unknown not installed (needed if PC Option A is selected)' 'rustup target add wasm32-unknown-unknown'
}

# 3. cargo-ndk
$cargoNdkCmd = Get-Command cargo-ndk -ErrorAction SilentlyContinue
if ($cargoNdkCmd) {
    $ndkCliVer = (& cargo-ndk --version 2>$null) -join ' '
    Add-CheckResult 'PASS' 'cargo-ndk' "$ndkCliVer ($($cargoNdkCmd.Source))"
}
else {
    Add-CheckResult 'FAIL' 'cargo-ndk' 'cargo-ndk not installed' 'cargo install cargo-ndk'
}

# 4. Android SDK & NDK
$sdkCandidates = @($env:ANDROID_HOME, $env:ANDROID_SDK_ROOT, "$env:LOCALAPPDATA\Android\Sdk") | Where-Object { $_ -and (Test-Path $_) }
$resolvedSdk = $sdkCandidates | Select-Object -First 1
if ($env:ANDROID_HOME -or $env:ANDROID_SDK_ROOT) {
    $activeSdk = if ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { $env:ANDROID_HOME }
    if (Test-Path $activeSdk) {
        Add-CheckResult 'PASS' 'Android SDK Env' $activeSdk
    }
    else {
        Add-CheckResult 'FAIL' 'Android SDK Env' "Env points to missing path: $activeSdk" 'winget install Google.AndroidStudio'
    }
}
elseif ($resolvedSdk) {
    Add-CheckResult 'FAIL' 'Android SDK Env' "SDK found at $resolvedSdk, but ANDROID_HOME / ANDROID_SDK_ROOT is unset" "setx ANDROID_HOME `"$resolvedSdk`""
}
else {
    Add-CheckResult 'FAIL' 'Android SDK Env' 'ANDROID_HOME / ANDROID_SDK_ROOT unset and default SDK path missing' 'winget install Google.AndroidStudio'
}

$ndkDirCandidate = $null
if ($resolvedSdk -and (Test-Path "$resolvedSdk\ndk")) {
    $ndkDirCandidate = Get-ChildItem "$resolvedSdk\ndk" -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
}
if ($env:ANDROID_NDK_HOME -and (Test-Path $env:ANDROID_NDK_HOME)) {
    Add-CheckResult 'PASS' 'ANDROID_NDK_HOME' $env:ANDROID_NDK_HOME
}
elseif ($ndkDirCandidate) {
    Add-CheckResult 'FAIL' 'ANDROID_NDK_HOME' "NDK found at $($ndkDirCandidate.FullName) but ANDROID_NDK_HOME is unset" "setx ANDROID_NDK_HOME `"$($ndkDirCandidate.FullName)`""
}
else {
    $sdkMgrHint = if ($resolvedSdk) { "`"$resolvedSdk\cmdline-tools\latest\bin\sdkmanager.bat`" `"ndk;27.2.12479018`"" } else { 'Install Android Studio SDK Manager -> NDK (Side by side)' }
    Add-CheckResult 'FAIL' 'ANDROID_NDK_HOME' 'ANDROID_NDK_HOME not set and no NDK directory detected' $sdkMgrHint
}

# 5. JAVA_HOME, Gradle, & ADB
$javaCmd = Get-Command java -ErrorAction SilentlyContinue
if ($env:JAVA_HOME -and (Test-Path "$env:JAVA_HOME\bin\java.exe")) {
    $jVer = (& "$env:JAVA_HOME\bin\java.exe" -version 2>&1 | Select-Object -First 1) -join ''
    Add-CheckResult 'PASS' 'JAVA_HOME' "$env:JAVA_HOME ($jVer)"
}
elseif ($javaCmd) {
    $guessedJavaHome = Split-Path -Parent (Split-Path -Parent $javaCmd.Source)
    $jVer = (& $javaCmd.Source -version 2>&1 | Select-Object -First 1) -join ''
    Add-CheckResult 'FAIL' 'JAVA_HOME' "java found ($jVer) at $($javaCmd.Source), but JAVA_HOME is unset" "setx JAVA_HOME `"$guessedJavaHome`""
}
else {
    Add-CheckResult 'FAIL' 'JAVA_HOME' 'Java JDK 17/21 not found' 'winget install EclipseAdoptium.Temurin.21.JDK'
}

$gradleCmd = Get-Command gradle -ErrorAction SilentlyContinue
if ($gradleCmd) {
    Add-CheckResult 'PASS' 'Gradle CLI' $gradleCmd.Source
}
else {
    Add-CheckResult 'WARN' 'Gradle CLI' 'Global gradle not on PATH (Phase 3 Android repo will provide gradlew.bat wrapper)' 'winget install Gradle.Gradle'
}

$adbCmd = Get-Command adb -ErrorAction SilentlyContinue
$adbFallback = if ($resolvedSdk -and (Test-Path "$resolvedSdk\platform-tools\adb.exe")) { "$resolvedSdk\platform-tools\adb.exe" } else { $null }
if ($adbCmd) {
    Add-CheckResult 'PASS' 'Android ADB' $adbCmd.Source
}
elseif ($adbFallback) {
    Add-CheckResult 'WARN' 'Android ADB' "Found at $adbFallback (not on PATH)" "setx PATH `"%PATH%;$resolvedSdk\platform-tools`""
}
else {
    Add-CheckResult 'WARN' 'Android ADB' 'adb not found (required for physical device / emulator deploy)' 'Install Android SDK Platform-Tools via Android Studio'
}

# 6. naga-cli
$nagaCmd = Get-Command naga -ErrorAction SilentlyContinue
if ($nagaCmd) {
    $nagaVer = (& naga --version 2>$null) -join ' '
    Add-CheckResult 'PASS' 'naga-cli' "$nagaVer ($($nagaCmd.Source))"
}
else {
    Add-CheckResult 'FAIL' 'naga-cli' 'naga CLI not found (required to validate WGSL shaders offline)' 'cargo install naga-cli'
}

# 7. Python & ruff
$pythonCmd = Get-Command python -ErrorAction SilentlyContinue
if (-not $pythonCmd) { $pythonCmd = Get-Command py -ErrorAction SilentlyContinue }
if ($pythonCmd) {
    $pyVer = (& $pythonCmd.Source --version 2>&1) -join ' '
    if ($pyVer -match 'Python was not found') {
        Add-CheckResult 'WARN' 'Python' 'Windows Store python.exe stub detected without Python installed' 'winget install Python.Python.3.12'
    }
    else {
        Add-CheckResult 'PASS' 'Python' "$pyVer ($($pythonCmd.Source))"
    }
}
else {
    Add-CheckResult 'WARN' 'Python' 'python/py not found on PATH (Krita bundles its own Python, host Python helps run ruff/tests)' 'winget install Python.Python.3.12'
}

$ruffCmd = Get-Command ruff -ErrorAction SilentlyContinue
if ($ruffCmd) {
    $ruffVer = (& ruff --version 2>$null) -join ' '
    Add-CheckResult 'PASS' 'ruff' "$ruffVer ($($ruffCmd.Source))"
}
else {
    Add-CheckResult 'FAIL' 'ruff' 'ruff Python linter not found' 'winget install astral-sh.ruff'
}

# 8. Node.js & pnpm (PC Option A)
$nodeCmd = Get-Command node -ErrorAction SilentlyContinue
$pnpmCmd = Get-Command pnpm -ErrorAction SilentlyContinue
if ($nodeCmd -and $pnpmCmd) {
    $nodeVer = (& node --version 2>$null) -join ''
    $pnpmVer = (& pnpm --version 2>$null) -join ''
    Add-CheckResult 'PASS' 'Node.js & pnpm (Opt A)' "node $nodeVer | pnpm $pnpmVer"
}
else {
    Add-CheckResult 'WARN' 'Node.js & pnpm (Opt A)' 'node or pnpm missing (only required if PC Option A Tauri v2 is chosen)' 'winget install OpenJS.NodeJS.LTS; npm install -g pnpm'
}

# 9. Krita Windows x64 Installation & pykrita directory
$kritaExeCandidates = @(
    'C:\Program Files\Krita (x64)\bin\krita.exe',
    "$env:LOCALAPPDATA\Programs\Krita\bin\krita.exe"
)
$regKrita = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
    Where-Object { $_.DisplayName -like '*Krita*' } |
    Select-Object -First 1
if ($regKrita -and $regKrita.InstallLocation) {
    $kritaExeCandidates += (Join-Path $regKrita.InstallLocation 'bin\krita.exe')
}
$kritaExe = $kritaExeCandidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if ($kritaExe) {
    $kVerInfo = (Get-Item $kritaExe).VersionInfo.ProductVersion
    $qtHint = if ($kVerInfo -match '^6\.') { 'PyQt6 runtime' } else { 'PyQt5 runtime (supported via qt_compat.py)' }
    Add-CheckResult 'PASS' 'Krita x64' "$kVerInfo [$qtHint] at $kritaExe"
}
else {
    Add-CheckResult 'FAIL' 'Krita x64' 'krita.exe not found in Program Files or LocalAppData' 'winget install KDE.Krita'
}

$pykritaDir = Join-Path $env:APPDATA 'krita\pykrita'
if (Test-Path $pykritaDir) {
    Add-CheckResult 'PASS' 'Krita pykrita Dir' $pykritaDir
}
else {
    Add-CheckResult 'WARN' 'Krita pykrita Dir' "$pykritaDir does not exist yet (created when Krita runs or plugin is linked)" "New-Item -ItemType Directory -Force -Path `"$pykritaDir`""
}

Write-Host ""
Write-Host ("Summary: {0} PASS | {1} WARN | {2} FAIL" -f $script:PassCount, $script:WarnCount, $script:FailCount) -ForegroundColor Cyan

if ($script:FailCount -gt 0 -and -not $SoftExit) {
    exit 1
}
exit 0
