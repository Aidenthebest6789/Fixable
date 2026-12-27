# Rebuild the current synced project version, using one public installer filename.
[CmdletBinding()]
param([switch]$SkipBuild,[string]$ISCCPath)
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
$stage=$null
$retainStage=$false
try {
    $version=(node scripts/version.mjs)
    if ($LASTEXITCODE -ne 0 -or !$version) {throw 'Version files do not agree.'}
    $version="$version".Trim()
    Write-Host "Building Fixable v$version as Fixable-Setup.exe" -ForegroundColor Cyan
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
    } else {
        Write-Warning 'SkipBuild reuses the existing binary. Normal rebuilds compile the current version.'
    }
    $binary=Get-Item -LiteralPath 'src-tauri/target/x86_64-pc-windows-msvc/release/fixable.exe'
    if ($binary.Length -le 0) {throw 'Release binary is empty.'}
    $out=New-Item -ItemType Directory -Path 'release-dist' -Force
    # Compile/package away from existing output; a failed build cannot replace it.
    $stage=New-Item -ItemType Directory -Path (Join-Path $out.FullName ('.build-'+[Guid]::NewGuid().ToString('N')))
    $expected=Join-Path $stage.FullName 'Fixable-Setup.exe'
    & $ISCCPath "/DAppVersion=$version" "/O$($stage.FullName)" (Join-Path $PSScriptRoot 'installer/Fixable.iss')
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $expected -PathType Leaf)) {throw 'Inno Setup installer build failed.'}
    & (Join-Path $PSScriptRoot 'scripts/package-release.ps1') -Version $version -InstallerPath $expected -OutputDirectory $stage.FullName
    $names=@('Fixable-Setup.exe',"Fixable-v$version.zip",'Release note.md','latest.json')
    foreach ($name in $names) {
        $file=Get-Item -LiteralPath (Join-Path $stage.FullName $name)
        if ($file.PSIsContainer -or $file.Length -le 0) {throw "Build output missing or empty: $name"}
    }
    # Replace only known generated release assets after the new build succeeds.
    # Retire obsolete version-suffixed EXEs/ZIPs while leaving unrelated files alone.
    $backup=New-Item -ItemType Directory -Path (Join-Path $stage.FullName 'previous-output')
    $old=@(Get-ChildItem -LiteralPath $out.FullName -File | Where-Object {
        $_.Name -match '^Fixable-Setup(?:-v[0-9]+\.[0-9]+\.[0-9]+)?\.exe$' -or
        $_.Name -match '^Fixable-v[0-9]+\.[0-9]+\.[0-9]+\.zip$' -or
        $_.Name -in @('latest.json','Release note.md')
    })
    $movedOld=@()
    $movedNew=@()
    try {
        foreach ($file in $old) {
            Move-Item -LiteralPath $file.FullName -Destination $backup.FullName
            $movedOld+= $file.Name
        }
        foreach ($name in $names) {
            Move-Item -LiteralPath (Join-Path $stage.FullName $name) -Destination (Join-Path $out.FullName $name)
            $movedNew+= $name
        }
    } catch {
        $failure=$_
        try {
            foreach ($name in $movedNew) {Remove-Item -LiteralPath (Join-Path $out.FullName $name) -Force}
            foreach ($name in $movedOld) {Move-Item -LiteralPath (Join-Path $backup.FullName $name) -Destination $out.FullName}
        } catch {
            $retainStage=$true
            throw "Could not replace the release assets or fully restore previous output. Close any open installer and recover the previous files from $($backup.FullName)."
        }
        throw $failure
    }
    Write-Host "Installer and release assets: $($out.FullName)" -ForegroundColor Green
} finally {
    if ($stage -and !$retainStage) {Remove-Item -LiteralPath $stage.FullName -Recurse -Force}
    Pop-Location
}
