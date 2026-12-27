# Called after the tagged Windows validation job succeeds. Resume the same tag
# manually only after inspecting any existing draft and confirming CI passed.
[CmdletBinding()]
param([Parameter(Mandatory)][ValidatePattern('^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$')][string]$Tag,
[string]$Repo='Aidenthebest6789/Fixable',
[string]$Directory='release-dist/release-upload')
$ErrorActionPreference='Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
$bodyPath=$null
try {
    if ($Repo -cne 'Aidenthebest6789/Fixable') {throw 'Unexpected release repository.'}
    $dir=$Directory
    $ver=node scripts/version.mjs
    if ($LASTEXITCODE -ne 0 -or "v$ver" -cne $Tag) {throw 'Signed release version mismatch.'}
    node scripts/release-signature.mjs --verify $dir
    if ($LASTEXITCODE -ne 0) {throw 'Signature verification failed.'}
    $names=@('Fixable-Setup.exe',"Fixable-Setup-$Tag.exe","Fixable-$Tag.zip",'latest.json','Release-note.md','latest.json.sig')
    $files=@(Get-ChildItem -LiteralPath $dir -File)
    if ($files.Count -ne 6) {throw 'Expected exactly six signed release assets.'}
    foreach ($name in $names) {if (@($files | Where-Object {$_.Name -ceq $name -and $_.Length -gt 0}).Count -ne 1) {throw "Missing $name"}}
    $m=Get-Content -LiteralPath (Join-Path $dir 'latest.json') -Raw | ConvertFrom-Json
    $exe=Get-Item -LiteralPath (Join-Path $dir "Fixable-Setup-$Tag.exe")
    $alias=Get-Item -LiteralPath (Join-Path $dir 'Fixable-Setup.exe')
    $hash=(Get-FileHash -LiteralPath $exe.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($m.schema -ne 1 -or $m.installer_kind -ne 'inno-v1' -or "v$($m.version)" -cne $Tag -or $m.name -cne $exe.Name -or $m.url -cne "https://github.com/$Repo/releases/download/$Tag/$($exe.Name)" -or $m.size -ne $exe.Length -or $m.sha256 -cne $hash -or $alias.Length -ne $exe.Length -or (Get-FileHash -LiteralPath $alias.FullName -Algorithm SHA256).Hash.ToLowerInvariant() -cne $hash) {throw 'Signed manifest/installer mismatch.'}
    $signPathEnabled=Test-Path -LiteralPath security/signpath-config.json -PathType Leaf
    if ($signPathEnabled) {
        $config=Get-Content -LiteralPath security/signpath-config.json -Raw | ConvertFrom-Json
        $sig=Get-AuthenticodeSignature -LiteralPath $alias.FullName
        if ($sig.Status -ne 'Valid' -or !$sig.SignerCertificate -or !$sig.TimeStamperCertificate -or $sig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false) -cne $config.publisher -or $alias.VersionInfo.ProductName -cne 'Fixable' -or $alias.VersionInfo.ProductVersion -cne $ver) {throw 'Configured SignPath publisher signature missing or invalid. Unsigned publication is prohibited.'}
    }
    function TagReleases {
        $rows=@(gh api --paginate "repos/$Repo/releases?per_page=100" --jq ".[]")
        if ($LASTEXITCODE -ne 0) {throw 'Cannot list releases.'}
        $rows | ForEach-Object {$_ | ConvertFrom-Json} | Where-Object {$_.tag_name -ceq $Tag}
    }
    $existing=@(TagReleases)
    if ($existing.Count -gt 1) {throw "Multiple releases exist for $Tag; inspect manually."}
    if ($existing.Count -eq 1 -and !$existing[0].draft) {throw "A public release already exists for $Tag; it will not be overwritten."}
    $releaseBody=[IO.File]::ReadAllText((Join-Path (Resolve-Path -LiteralPath $dir).Path 'Release-note.md')).TrimEnd()
    if ($signPathEnabled) {
        $releaseBody+="`n`n[Code signing policy](https://github.com/$Repo/blob/$Tag/CODE-SIGNING-POLICY.md) · [Privacy policy](https://github.com/$Repo/blob/$Tag/PRIVACY.md)`n"
    }
    $bodyPath=Join-Path ([IO.Path]::GetTempPath()) ('fixable-release-'+[guid]::NewGuid().ToString('N')+'.md')
    [IO.File]::WriteAllText($bodyPath,$releaseBody,[Text.UTF8Encoding]::new($false))
    $arguments=@('release','create',$Tag)+@($files.FullName)+@('--repo',$Repo,'--title',"Fixable $Tag",'--notes-file',$bodyPath,'--verify-tag','--draft')
    if ($existing.Count -eq 0) {
        & gh @arguments
        if ($LASTEXITCODE -ne 0) {throw 'Signed draft upload failed.'}
    } else {
        Write-Host 'Existing draft found. Checking exact notes and asset digests before resuming; no assets will be overwritten.'
    }
    $drafts=@(TagReleases)
    if ($drafts.Count -ne 1 -or !$drafts[0].draft -or @($drafts[0].assets).Count -ne 6) {throw 'Signed draft incomplete.'}
    if (([string]$drafts[0].body).Replace("`r`n","`n").Trim() -cne $releaseBody.Replace("`r`n","`n").Trim()) {throw 'Release body mismatch.'}
    foreach($f in $files){
        $assets=@($drafts[0].assets | Where-Object {$_.name -ceq $f.Name -and $_.state -eq 'uploaded'})
        $digest='sha256:'+(Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        if($assets.Count -ne 1 -or $assets[0].size -ne $f.Length -or $assets[0].digest -cne $digest){throw "Uploaded digest mismatch: $($f.Name)"}
    }
    gh release edit $Tag --repo $Repo --draft=false --latest
    if ($LASTEXITCODE -ne 0) {throw 'Publishing failed. Inspect the signed draft.'}
    $release=gh api "repos/$Repo/releases/tags/$Tag" | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or $release.draft -or $release.prerelease -or !$release.immutable) {throw 'Release is not immutable and public.'}
    Write-Host "Published verified, locally manifest-signed release $Tag" -ForegroundColor Green
} finally {if ($bodyPath) {Remove-Item -LiteralPath $bodyPath -Force -ErrorAction SilentlyContinue}; Pop-Location}
