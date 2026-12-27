# Complete a successful tagged SignPath build from a trusted local checkout.
# A GitHub artifact is used ONLY for the three request IDs. Download the signed
# installer and inner executable signatures from SignPath directly.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$')][string]$Tag,
    [Parameter(Mandatory)][ValidatePattern('^[0-9]+$')][string]$RunId,
    [string]$KeyPath
)
$ErrorActionPreference='Stop'
$Repo='Aidenthebest6789/Fixable'
Push-Location (Split-Path -Parent $PSScriptRoot)
$stage=$null
$header=$null
$client=$null
$handler=$null
try {
    $config=Get-Content -LiteralPath security/signpath-config.json -Raw | ConvertFrom-Json
    $org=[guid]$config.organizationId
    if ($org -eq [guid]::Empty -or !$config.projectSlug -or !$config.policySlug -or !$config.publisher) {throw 'Incomplete SignPath configuration.'}
    if (!$KeyPath) {$KeyPath=if ($env:FIXABLE_SIGNING_KEY_FILE) {$env:FIXABLE_SIGNING_KEY_FILE} else {Join-Path $env:USERPROFILE '.fixable-signing\fixable-release-private.pem'}}
    node scripts/release-signature.mjs --check-key $KeyPath
    if ($LASTEXITCODE -ne 0) {throw 'The local manifest key is unavailable or mismatched.'}
    $dirty=git status --porcelain
    if ($LASTEXITCODE -ne 0 -or $dirty) {throw 'Use a clean, trusted local checkout of this exact release tag.'}
    $version=(node scripts/version.mjs).Trim()
    if ($LASTEXITCODE -ne 0 -or "v$version" -cne $Tag) {throw 'Local version does not match the release tag.'}
    $commit=(git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $commit -notmatch '^[0-9a-f]{40}$') {throw 'Cannot determine local commit.'}
    $localTag=(git rev-parse "$Tag^{commit}").Trim()
    if ($LASTEXITCODE -ne 0 -or $localTag -cne $commit) {throw 'Local HEAD is not the release commit.'}
    $remoteTag=@(git ls-remote "https://github.com/$Repo.git" "refs/tags/$Tag^{}")
    if ($LASTEXITCODE -ne 0 -or $remoteTag.Count -ne 1 -or ($remoteTag[0] -split '\s+')[0] -cne $commit) {throw 'Remote annotated tag does not match local commit.'}
    $raw=gh run view $RunId --repo $Repo --json headSha,headBranch,conclusion,workflowName,event
    if ($LASTEXITCODE -ne 0) {throw 'Cannot verify GitHub workflow status.'}
    $run=$raw | ConvertFrom-Json
    if ($run.headSha -cne $commit -or $run.headBranch -cne $Tag -or $run.conclusion -cne 'success' -or $run.workflowName -cne 'SignPath Windows production signing' -or $run.event -cne 'push') {throw 'Expected a successful production signing run for this exact tag.'}
    $stage=New-Item -ItemType Directory -Path (Join-Path (Get-Location).Path ("release-dist/signpath-local-"+[guid]::NewGuid().ToString('N'))) -Force
    $receiptDir=Join-Path $stage.FullName 'receipt'
    gh run download $RunId --repo $Repo --name Fixable-SignPath-Receipt --dir $receiptDir
    if ($LASTEXITCODE -ne 0) {throw 'Cannot retrieve SignPath request IDs.'}
    $receiptFile=Get-Item -LiteralPath (Join-Path $receiptDir 'receipt.json')
    if ($receiptFile.Length -gt 4096 -or $receiptFile.Length -lt 10) {throw 'Invalid receipt.'}
    $receipt=Get-Content -LiteralPath $receiptFile.FullName -Raw | ConvertFrom-Json
    $ids=@($receipt.app,$receipt.uninstaller,$receipt.installer)
    foreach ($id in $ids) {if ($id -notmatch '^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$') {throw 'Invalid signing request ID.'}}
    if (@($ids | Select-Object -Unique).Count -ne 3) {throw 'Expected three distinct signing requests.'}
    Write-Host "Verifying SignPath requests for $Tag, commit $commit and GitHub run $RunId."
    # Retrieve the optional DPAPI-encrypted personal token on this Windows PC.
    # Neither the token nor the updater private key is passed to GitHub Actions.
    $tokenFile=Join-Path $env:LOCALAPPDATA 'Fixable\SignPath\read-token.dpapi'
    if (Test-Path -LiteralPath $tokenFile -PathType Leaf) {
        $secure=ConvertTo-SecureString (Get-Content -LiteralPath $tokenFile -Raw)
    } else {
        $secure=Read-Host 'Enter your LOCAL SignPath API token with permission to read these requests' -AsSecureString
    }
    $ptr=[Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
    try {$token=[Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr)} finally {[Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr);$secure.Dispose()}
    if ([string]::IsNullOrWhiteSpace($token)) {throw 'A local SignPath read token is required.'}
    $header=@{Authorization="Bearer $token"}
    Add-Type -AssemblyName System.Net.Http
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $handler=[Net.Http.HttpClientHandler]::new()
    $handler.AllowAutoRedirect=$false
    $client=[Net.Http.HttpClient]::new($handler)
    $client.Timeout=[TimeSpan]::FromMinutes(8)
    $client.DefaultRequestHeaders.Authorization=[Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer',$token)
    $token=$null
    $base="https://app.signpath.io/Api/v1/$org/SigningRequests"
    $package=New-Item -ItemType Directory -Path (Join-Path $stage.FullName 'package')
    function Save-DirectZip([string]$Uri,[string]$Destination) {
        $response=$client.GetAsync($Uri,[Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
        try {
            if ([int]$response.StatusCode -ne 200) {throw "SignPath download failed: HTTP $([int]$response.StatusCode)."}
            if ($response.Content.Headers.ContentLength -gt 150MB) {throw 'SignPath ZIP exceeds size limit.'}
            $stream=$response.Content.ReadAsStreamAsync().GetAwaiter().GetResult()
            try {
                $file=[IO.File]::Open($Destination,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
                try {
                    $buffer=New-Object byte[] 65536
                    $total=0L
                    $watch=[Diagnostics.Stopwatch]::StartNew()
                    $cancel=[Threading.CancellationTokenSource]::new([TimeSpan]::FromMinutes(8))
                    try {
                        while (($count=$stream.ReadAsync($buffer,0,$buffer.Length,$cancel.Token).GetAwaiter().GetResult()) -gt 0) {
                            $total+=$count
                            if ($total -gt 150MB -or $watch.Elapsed.TotalMinutes -gt 8) {throw 'SignPath download exceeded limit.'}
                            $file.Write($buffer,0,$count)
                        }
                    } finally {$cancel.Dispose()}
                } finally {$file.Dispose()}
            } finally {$stream.Dispose()}
        } finally {$response.Dispose()}
    }
    function Verify-Request([string]$Id,[string]$Artifact,[string]$Name,[string]$Destination) {
        $uri="$base/$Id"
        $request=Invoke-RestMethod -Uri $uri -Headers $header -Method Get -TimeoutSec 60 -MaximumRedirection 0
        $repoUrl=([string]$request.origin.repositoryData.url).TrimEnd('/') -replace '\.git$',''
        $buildUrl=([string]$request.origin.buildData.url).TrimEnd('/')
        $expectedBuild="https://github.com/$Repo/actions/runs/$RunId"
        if ($request.status -cne 'Completed' -or !$request.isFinalStatus -or $request.projectSlug -cne $config.projectSlug -or $request.signingPolicySlug -cne $config.policySlug -or $request.artifactConfigurationSlug -cne $Artifact -or $repoUrl -ine "https://github.com/$Repo" -or $request.origin.repositoryData.commitId -cne $commit -or ($buildUrl -ine $expectedBuild -and !$buildUrl.StartsWith("$expectedBuild/",[StringComparison]::OrdinalIgnoreCase)) -or $request.parameters.version -cne $version) {throw "SignPath provenance or approval mismatch for $Artifact."}
        $zipPath=Join-Path $stage.FullName "$Artifact.zip"
        Save-DirectZip "$uri/SignedArtifact" $zipPath
        $zip=[IO.Compression.ZipFile]::OpenRead($zipPath)
        try {
            if ($zip.Entries.Count -ne 1) {throw 'Expected exactly one signed artifact.'}
            $entry=$zip.Entries[0]
            if ($entry.FullName -cne $Name -or $entry.Length -lt 1024 -or $entry.Length -gt 128MB) {throw 'Unexpected signed artifact filename or size.'}
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$Destination,$false)
        } finally {$zip.Dispose()}
        $file=Get-Item -LiteralPath $Destination
        $sig=Get-AuthenticodeSignature -LiteralPath $file.FullName
        if ($sig.Status -ne 'Valid' -or !$sig.SignerCertificate -or $sig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false) -cne $config.publisher -or !$sig.TimeStamperCertificate -or $file.VersionInfo.ProductName -cne 'Fixable' -or $file.VersionInfo.ProductVersion -cne $version) {throw "Signed publisher, timestamp or metadata mismatch for $Name."}
        Write-Host "Verified $Name from approved request $Id"
    }
    Verify-Request $receipt.app 'fixable-app' 'fixable.exe' (Join-Path $stage.FullName 'fixable.exe')
    Verify-Request $receipt.uninstaller 'fixable-uninstaller' 'Fixable-Uninstaller.exe' (Join-Path $stage.FullName 'Fixable-Uninstaller.exe')
    $installer=Join-Path $package.FullName 'Fixable-Setup.exe'
    Verify-Request $receipt.installer 'fixable-installer' 'Fixable-Setup.exe' $installer
    # Human review remains necessary: origin verification does not prove a
    # compromised build produced safe bytes. Never blindly authorize the local key.
    Write-Host "Verified installer for pre-publication VM testing: $installer" -ForegroundColor Cyan
    Write-Host 'Confirm that you personally reviewed this exact source, workflow, approved SignPath request details and signed installer. No private key was sent to GitHub or SignPath.'
    if ((Read-Host "Type $Tag to authorize the local update signature and immutable publication") -cne $Tag) {throw 'Publication declined. Resume this same successful run later.'}
    .\scripts\package-release.ps1 -Version $version -InstallerPath $installer -OutputDirectory $package.FullName
    $upload=Join-Path $stage.FullName 'release-upload'
    node scripts/stage-release.mjs $package.FullName $upload
    if ($LASTEXITCODE -ne 0) {throw 'Staging verified installer failed.'}
    node scripts/release-signature.mjs --sign-local $upload $KeyPath
    if ($LASTEXITCODE -ne 0) {throw 'Local manifest signing failed.'}
    .\scripts\publish-signed-release.ps1 -Tag $Tag -Repo $Repo -Directory $upload
    Write-Host "Signed publication complete. Verified installer: $installer" -ForegroundColor Green
} finally {
    if ($client) {$client.Dispose()} elseif ($handler) {$handler.Dispose()}
    if ($header) {$header.Clear()}
    $token=$null
    if ($stage) {Write-Host "Local verification files: $($stage.FullName) (no credentials stored)."}
    Pop-Location
}
