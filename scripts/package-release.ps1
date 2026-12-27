# Generate a manual ZIP and a custom update manifest from the exact Inno Setup installer.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][ValidatePattern('^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$')][string]$Version,
    [string]$InstallerPath,[string]$OutputDirectory='release-dist'
)
$ErrorActionPreference='Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $current=node scripts/version.mjs
    if ($LASTEXITCODE -ne 0 -or "$current".Trim() -ne $Version) {throw 'Version mismatch.'}
    $name="Fixable-Setup-v$Version.exe"
    if (!$InstallerPath) {$InstallerPath=Join-Path $OutputDirectory $name}
    $exe=Get-Item -LiteralPath $InstallerPath
    if ($exe.Name -cne $name -or $exe.Length -le 0 -or $exe.Length -gt 128MB) {throw 'Invalid installer name or size.'}
    $out=New-Item -Path $OutputDirectory -ItemType Directory -Force
    if ($exe.FullName -ne (Join-Path $out.FullName $name)) {throw 'The installer must already be in the release output directory.'}
    $zip=Join-Path $out.FullName "Fixable-v$Version.zip"
    $manifest=Join-Path $out.FullName 'latest.json'
    # Public download alias. Retain the versioned executable and schema-1
    # manifest unchanged so already-installed Fixable clients can still update.
    $publicName='Fixable-Setup.exe'
    $publicInstaller=Join-Path $out.FullName $publicName
    if ((Test-Path -LiteralPath $zip) -or (Test-Path -LiteralPath $manifest) -or (Test-Path -LiteralPath $publicInstaller)) {throw 'Release assets already exist; move the previous release-dist output before rebuilding.'}
    $sha=(Get-FileHash -LiteralPath $exe.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $data=[ordered]@{schema=1;installer_kind='inno-v1';version=$Version;name=$name;url="https://github.com/Aidenthebest6789/Fixable/releases/download/v$Version/$name";size=$exe.Length;sha256=$sha}
    $stage=New-Item -ItemType Directory -Path (Join-Path $out.FullName ('.package-'+[Guid]::NewGuid().ToString('N')))
    try {
        $candidateInstaller=Join-Path $stage.FullName $publicName
        Copy-Item -LiteralPath $exe.FullName -Destination $candidateInstaller
        $publicHash=(Get-FileHash -LiteralPath $candidateInstaller -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($publicHash -cne $sha -or (Get-Item -LiteralPath $candidateInstaller).Length -ne $exe.Length) {throw 'Public installer alias does not match the versioned installer.'}
        $instructions=Join-Path $stage.FullName 'INSTALL.txt'
        [IO.File]::WriteAllText($instructions,"Fixable v$Version`r`nExtract the ZIP, close Fixable, then run $publicName.`r`nIf migrating from a Tauri NSIS installer, uninstall the old version first.`r`nWindows may show an Unknown Publisher/UAC prompt; verify the download source.`r`n",[Text.UTF8Encoding]::new($false))
        $candidateZip=Join-Path $stage.FullName "Fixable-v$Version.zip"
        Compress-Archive -LiteralPath @($candidateInstaller,$instructions) -DestinationPath $candidateZip -CompressionLevel Optimal
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $archive=[IO.Compression.ZipFile]::OpenRead($candidateZip)
        try {
            $entry=$archive.GetEntry($publicName)
            if (!$entry -or $archive.Entries.Count -ne 2 -or $entry.Length -ne $exe.Length) {throw 'ZIP asset validation failed.'}
            $stream=$entry.Open()
            try {$hasher=[Security.Cryptography.SHA256]::Create();try {$inside=([BitConverter]::ToString($hasher.ComputeHash($stream))).Replace('-','').ToLowerInvariant()}finally{$hasher.Dispose()}}finally{$stream.Dispose()}
            if ($inside -ne $sha) {throw 'ZIP installer checksum mismatch.'}
        } finally {$archive.Dispose()}
        $candidateManifest=Join-Path $stage.FullName 'latest.json'
        [IO.File]::WriteAllText($candidateManifest,($data|ConvertTo-Json)+"`n",[Text.UTF8Encoding]::new($false))
        Move-Item -LiteralPath $candidateInstaller -Destination $publicInstaller
        Move-Item -LiteralPath $candidateZip -Destination $zip
        Move-Item -LiteralPath $candidateManifest -Destination $manifest
    } finally {Remove-Item -LiteralPath $stage.FullName -Recurse -Force}
    Write-Host "Created $publicInstaller, $zip and $manifest"
} finally {Pop-Location}
