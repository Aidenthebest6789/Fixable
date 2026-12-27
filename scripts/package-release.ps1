# Generate the manual ZIP, release-note file and legacy-compatible update manifest.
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
    $publicName='Fixable-Setup.exe'
    if (!$InstallerPath) {$InstallerPath=Join-Path $OutputDirectory $publicName}
    $exe=Get-Item -LiteralPath $InstallerPath
    if ($exe.Name -cne $publicName -or $exe.Length -le 0 -or $exe.Length -gt 128MB) {throw 'Invalid installer name or size.'}
    $out=New-Item -Path $OutputDirectory -ItemType Directory -Force
    if ($exe.FullName -ne (Join-Path $out.FullName $publicName)) {throw 'The installer must already be in the release output directory.'}
    $zip=Join-Path $out.FullName "Fixable-v$Version.zip"
    $manifest=Join-Path $out.FullName 'latest.json'
    $noteName='Release note.md'
    $notes=Join-Path $out.FullName $noteName
    $sourceNotes=Get-Item -LiteralPath $noteName
    if ($sourceNotes.PSIsContainer -or $sourceNotes.Length -gt 64KB -or [string]::IsNullOrWhiteSpace([IO.File]::ReadAllText($sourceNotes.FullName))) {
        throw 'Release note.md must contain release notes and be no larger than 64 KiB.'
    }
    if ((Test-Path -LiteralPath $zip) -or (Test-Path -LiteralPath $manifest) -or (Test-Path -LiteralPath $notes)) {throw 'Release assets already exist. Use build-installer.ps1 for a full rebuild.'}
    $sha=(Get-FileHash -LiteralPath $exe.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    # Previously installed clients require the versioned URL. GitHub Actions
    # publishes an identical compatibility copy; the local folder contains only
    # the public EXE. The manifest schema and updater checks remain unchanged.
    $legacyName="Fixable-Setup-v$Version.exe"
    $data=[ordered]@{schema=1;installer_kind='inno-v1';version=$Version;name=$legacyName;url="https://github.com/Aidenthebest6789/Fixable/releases/download/v$Version/$legacyName";size=$exe.Length;sha256=$sha}
    $stage=New-Item -ItemType Directory -Path (Join-Path $out.FullName ('.package-'+[Guid]::NewGuid().ToString('N')))
    try {
        $candidateNotes=Join-Path $stage.FullName $noteName
        Copy-Item -LiteralPath $sourceNotes.FullName -Destination $candidateNotes
        $instructions=Join-Path $stage.FullName 'INSTALL.txt'
        [IO.File]::WriteAllText($instructions,"Fixable v$Version`r`nExtract the ZIP, close Fixable, then run $publicName.`r`nRead Release note.md to see what changed.`r`nIf migrating from a Tauri NSIS installer, uninstall the old version first.`r`nVerify the download source and digital signature when available. Windows may still ask for UAC approval.`r`n",[Text.UTF8Encoding]::new($false))
        $candidateZip=Join-Path $stage.FullName "Fixable-v$Version.zip"
        Compress-Archive -LiteralPath @($exe.FullName,$instructions,$candidateNotes) -DestinationPath $candidateZip -CompressionLevel Optimal
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $archive=[IO.Compression.ZipFile]::OpenRead($candidateZip)
        try {
            foreach ($file in @($exe,(Get-Item -LiteralPath $instructions),(Get-Item -LiteralPath $candidateNotes))) {
                $entry=$archive.GetEntry($file.Name)
                if (!$entry -or $archive.Entries.Count -ne 3 -or $entry.Length -ne $file.Length) {throw 'ZIP asset validation failed.'}
                $stream=$entry.Open()
                try {$hasher=[Security.Cryptography.SHA256]::Create();try {$inside=([BitConverter]::ToString($hasher.ComputeHash($stream))).Replace('-','').ToLowerInvariant()}finally{$hasher.Dispose()}}finally{$stream.Dispose()}
                $expectedHash=(Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
                if ($inside -ne $expectedHash) {throw "ZIP asset checksum mismatch: $($file.Name)"}
            }
        } finally {$archive.Dispose()}
        $candidateManifest=Join-Path $stage.FullName 'latest.json'
        [IO.File]::WriteAllText($candidateManifest,($data|ConvertTo-Json)+"`n",[Text.UTF8Encoding]::new($false))
        Move-Item -LiteralPath $candidateNotes -Destination $notes
        Move-Item -LiteralPath $candidateZip -Destination $zip
        Move-Item -LiteralPath $candidateManifest -Destination $manifest
    } finally {Remove-Item -LiteralPath $stage.FullName -Recurse -Force}
    Write-Host "Created $zip, $notes and $manifest"
} finally {Pop-Location}
