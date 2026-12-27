# Executed only by the dedicated tagged SignPath workflow. All paths are fixed.
[CmdletBinding()]
param([Parameter(Mandatory)][ValidateSet('PrepareApp','PrepareUninstaller','PrepareInstaller','VerifyInstaller')][string]$Phase)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$false
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    if ($env:GITHUB_ACTIONS -ne 'true' -or $env:GITHUB_REPOSITORY -cne 'Aidenthebest6789/Fixable' -or $env:GITHUB_REF_TYPE -ne 'tag') {throw 'SignPath build must run in the official tagged GitHub workflow.'}
    $config=Get-Content -LiteralPath security/signpath-config.json -Raw | ConvertFrom-Json
    $version=(node scripts/version.mjs).Trim()
    if ($LASTEXITCODE -ne 0 -or $version -notmatch '^\d+\.\d+\.\d+$' -or $env:GITHUB_REF_NAME -cne "v$version") {throw 'Version/tag mismatch.'}
    $root=(Get-Location).Path
    $work=Join-Path $root 'release-dist/signpath-build'
    $exe=Join-Path $root 'src-tauri/target/x86_64-pc-windows-msvc/release/fixable.exe'
    $cache=Join-Path $work 'uninstaller-cache'
    $output=Join-Path $work 'unsigned-installer'
    $iscc=Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
    function Assert-Pe([string]$Path,[bool]$Signed) {
        $file=Get-Item -LiteralPath $Path
        if ($file.PSIsContainer -or $file.Length -lt 1024 -or $file.Length -gt 128MB) {throw "Invalid binary: $Path"}
        if ($file.VersionInfo.ProductName -cne 'Fixable' -or $file.VersionInfo.ProductVersion -cne $version) {throw "Product metadata mismatch in $Path (name='$($file.VersionInfo.ProductName)', version='$($file.VersionInfo.ProductVersion)')."}
        $sig=Get-AuthenticodeSignature -LiteralPath $file.FullName
        if ($Signed) {
            if ($sig.Status -ne 'Valid' -or !$sig.SignerCertificate -or $sig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false) -cne $config.publisher -or !$sig.TimeStamperCertificate) {throw "Missing valid timestamped SignPath publisher signature: $Path"}
        } elseif ($sig.Status -ne 'NotSigned') {throw "Expected unsigned build output: $Path"}
    }
    function New-Directory([string]$Path) {
        if (Test-Path -LiteralPath $Path) {throw "Unexpected pre-existing signing directory: $Path"}
        New-Item -Path $Path -ItemType Directory | Out-Null
    }
    function Compile-Inno {
        & $iscc "/DAppVersion=$version" "/DSignPathUninstallerDir=$cache" "/O$output" '/FFixable-Setup' (Join-Path $root 'installer/Fixable.iss')
    }
    switch ($Phase) {
        'PrepareApp' {
            if (!(Test-Path -LiteralPath $iscc -PathType Leaf)) {throw 'Inno Setup not found.'}
            if (Test-Path -LiteralPath $work) {throw 'Unexpected stale signing build directory.'}
            New-Item -ItemType Directory -Path $work -Force | Out-Null
            cargo build --locked --release --target x86_64-pc-windows-msvc
            if ($LASTEXITCODE -ne 0) {throw 'Release build failed.'}
            node scripts/collect-licenses.mjs (Split-Path -Parent $iscc)
            if ($LASTEXITCODE -ne 0) {throw 'License collection failed.'}
            Assert-Pe $exe $false
            New-Directory (Join-Path $work 'unsigned-app')
            Copy-Item -LiteralPath $exe -Destination (Join-Path $work 'unsigned-app/fixable.exe')
        }
        'PrepareUninstaller' {
            $app=Join-Path $work 'signed-app/fixable.exe'
            Assert-Pe $app $true
            Copy-Item -LiteralPath $app -Destination $exe -Force
            New-Directory $cache
            New-Directory $output
            # Inno writes a uniquely named uninstaller, then stops until it is signed.
            # No SignTool is installed and no signing credential is passed to ISCC.
            Compile-Inno | Out-Host
            $firstExit=$LASTEXITCODE
            $candidate=@(Get-ChildItem -LiteralPath $cache -File | Where-Object {$_.Extension -in @('.e32','.e64','.exe')})
            if ($firstExit -eq 0 -or $candidate.Count -ne 1 -or (Test-Path -LiteralPath (Join-Path $output 'Fixable-Setup.exe'))) {throw 'Inno did not stop with exactly one unsigned uninstaller. Inspect compiler output; do not sign an unexpected file.'}
            New-Directory (Join-Path $work 'unsigned-uninstaller')
            $unsignedUninstaller=Join-Path $work 'unsigned-uninstaller/Fixable-Uninstaller.exe'
            Copy-Item -LiteralPath $candidate[0].FullName -Destination $unsignedUninstaller
            Assert-Pe $unsignedUninstaller $false
        }
        'PrepareInstaller' {
            Assert-Pe $exe $true
            $candidate=@(Get-ChildItem -LiteralPath $cache -File | Where-Object {$_.Extension -in @('.e32','.e64','.exe')})
            if ($candidate.Count -ne 1) {throw 'Uninstaller cache changed.'}
            $uninstaller=Join-Path $work 'signed-uninstaller/Fixable-Uninstaller.exe'
            Assert-Pe $uninstaller $true
            Copy-Item -LiteralPath $uninstaller -Destination $candidate[0].FullName -Force
            # A second compile embeds the signed uninstaller and signed application.
            Compile-Inno | Out-Host
            if ($LASTEXITCODE -ne 0) {throw 'Inno signed-uninstaller compilation failed.'}
            $after=@(Get-ChildItem -LiteralPath $cache -File | Where-Object {$_.Extension -in @('.e32','.e64','.exe')})
            if ($after.Count -ne 1 -or (Get-FileHash -LiteralPath $after[0].FullName).Hash -cne (Get-FileHash -LiteralPath $uninstaller).Hash) {throw 'Inno did not reuse the approved signed uninstaller.'}
            Assert-Pe (Join-Path $output 'Fixable-Setup.exe') $false
            $installerFiles=@(Get-ChildItem -LiteralPath $output -File)
            if ($installerFiles.Count -ne 1) {throw 'Unexpected installer output.'}
        }
        'VerifyInstaller' {
            Assert-Pe $exe $true
            Assert-Pe (Join-Path $work 'signed-uninstaller/Fixable-Uninstaller.exe') $true
            Assert-Pe (Join-Path $work 'signed-installer/Fixable-Setup.exe') $true
        }
    }
} finally {Pop-Location}
