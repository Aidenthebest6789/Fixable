# Build a single branded x64 Inno Setup installer; no Tauri signing key is needed.
[CmdletBinding()]
param([switch]$SkipBuild,[string]$ISCCPath)
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
    $version=(node scripts/version.mjs)
    if ($LASTEXITCODE -ne 0 -or !$version) {throw 'Version files do not agree.'}
    $version="$version".Trim()
    if (!$ISCCPath) {
        $cmd=Get-Command ISCC.exe -ErrorAction SilentlyContinue
        if ($cmd) {$ISCCPath=$cmd.Source}
        else {
            $candidates=@(
                (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
                (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
                (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
            )
            $ISCCPath=$candidates | Where-Object {Test-Path -LiteralPath $_ -PathType Leaf} | Select-Object -First 1
        }
    }
    if (!$ISCCPath -or !(Test-Path -LiteralPath $ISCCPath -PathType Leaf)) {throw 'Inno Setup 6 (6.3 or later) is required. Install with winget install --id JRSoftware.InnoSetup -e.'}
    if (!$SkipBuild) {
        cargo build --locked --release --target x86_64-pc-windows-msvc
        if ($LASTEXITCODE -ne 0) {throw 'Rust release build failed.'}
    }
    $binary=Get-Item -LiteralPath 'src-tauri/target/x86_64-pc-windows-msvc/release/fixable.exe'
    if ($binary.Length -le 0) {throw 'Release binary is empty.'}
    $out=New-Item -ItemType Directory -Path 'release-dist' -Force
    $expected=Join-Path $out.FullName "Fixable-Setup-v$version.exe"
    if (Test-Path -LiteralPath $expected) {throw "Installer already exists: $expected. Use a new version or move the local build output."}
    & $ISCCPath "/DAppVersion=$version" "/O$($out.FullName)" (Join-Path $PSScriptRoot 'installer/Fixable.iss')
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $expected -PathType Leaf)) {throw 'Inno Setup installer build failed.'}
    & (Join-Path $PSScriptRoot 'scripts/package-release.ps1') -Version $version -InstallerPath $expected -OutputDirectory $out.FullName
    Write-Host "Installer and release assets: $($out.FullName)" -ForegroundColor Green
} finally {Pop-Location}
