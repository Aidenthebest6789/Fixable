# Run from your Fixable clone. Examples:
#   .\release.ps1 current -Wait    # first version
#   .\release.ps1 patch -Wait      # bump patch version and publish
#   .\release.ps1 0.2.0 -Wait      # explicit stable version
#   .\release.ps1 minor -DryRun    # validate and preview only
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [ValidatePattern('^(current|patch|minor|major|(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*))$')]
    [string]$Version = "patch",
    [switch]$Wait,
    [switch]$DryRun,
    [switch]$Resume
)
$ErrorActionPreference = "Stop"
$Repo = "Aidenthebest6789/Fixable"
$ExpectedRemote = "https://github.com/$Repo"
$VersionFiles = @('package.json', 'package-lock.json', 'src-tauri/Cargo.toml', 'Cargo.lock', 'src-tauri/tauri.conf.json')

function Invoke-Checked {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program $($Arguments[0]) failed (exit $LASTEXITCODE). Publication stopped." }
}
function Read-Checked {
    param([string]$Program, [string[]]$Arguments)
    $lines = & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program $($Arguments[0]) failed (exit $LASTEXITCODE)." }
    return ($lines -join "`n")
}
# Replaces one version string in place, keeping the file's formatting and UTF-8 text.
function Set-FileVersion {
    param([string]$Path, [string]$Pattern, [string]$NewVersion)
    $absolute = Join-Path (Get-Location).Path $Path
    $text = [IO.File]::ReadAllText($absolute)
    $rx = [regex]::new($Pattern)
    if (!$rx.IsMatch($text)) { throw "No version field found in $Path." }
    $text = $rx.Replace($text, ('${1}' + $NewVersion + '${2}'), 1)
    [IO.File]::WriteAllText($absolute, $text, [Text.UTF8Encoding]::new($false))
}
# GitHub Actions works from the tagged commit, not this machine's working
# directory. A required file can exist locally yet be omitted from Git (for
# example by a global ignore rule), so existence checks alone are insufficient.
function Assert-CommittedReleaseFile {
    param([string]$Path)
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "Required release file missing: $Path. Extract the complete source patch before publishing."
    }
    $tracked = Read-Checked 'git' @('ls-tree', '--full-tree', '--name-only', 'HEAD', '--', $Path)
    if ($tracked -cne $Path) {
        throw "Required release file is not committed in HEAD: $Path. Stage this reviewed public file explicitly (git add -f -- $Path), commit and push, then retry. No release tag was created."
    }
}

function Read-Versions {
    return (Read-Checked 'node' @('scripts/version.mjs')).Trim()
}

$mutating = $false
$pushAttempted = $false
$pushed = $false
$tagged = $false

Push-Location $PSScriptRoot
try {
    $tools = @('git', 'node', 'npm.cmd', 'cargo', 'gh')
    foreach ($tool in $tools) {
        if (!(Get-Command $tool -ErrorAction SilentlyContinue)) { throw "Required tool not found: $tool" }
    }

    $root = Read-Checked 'git' @('rev-parse', '--show-toplevel')
    if ([IO.Path]::GetFullPath($root) -ne [IO.Path]::GetFullPath($PSScriptRoot)) { throw 'Place this script in the root of your Fixable Git repository.' }
    if ((Read-Checked 'git' @('branch', '--show-current')) -ne 'main') { throw 'Switch to main before publishing a release.' }

    # Check every fetch and push URL to avoid publishing to a different repository.
    $allowed = @($ExpectedRemote, "$ExpectedRemote.git", "git@github.com:$Repo", "git@github.com:$Repo.git", "ssh://git@github.com/$Repo.git")
    foreach ($urlArgs in @(@('remote', 'get-url', '--all', 'origin'), @('remote', 'get-url', '--push', '--all', 'origin'))) {
        foreach ($url in ((Read-Checked 'git' $urlArgs) -split "`n")) {
            if ($url.TrimEnd('/') -notin $allowed) { throw "Unexpected origin: $url. Expected $ExpectedRemote.git" }
        }
    }

    if ($Resume) {
        if ($DryRun) { throw 'Resume and DryRun cannot be combined.' }
        if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw 'Resume requires an explicit existing version, e.g. 0.2.0.' }
        $resumeTag = "v$Version"
        Invoke-Checked 'git' @('fetch','origin','--tags')
        $resumeCommit = Read-Checked 'git' @('rev-parse',"$resumeTag^{commit}")
        $remote = Read-Checked 'git' @('ls-remote','--tags','origin',"refs/tags/$resumeTag^{}")
        if (!$remote -or ($remote -split '\s+')[0] -cne $resumeCommit) { throw 'Remote annotated tag does not match.' }
        $worktree = Join-Path ([IO.Path]::GetTempPath()) ('fixable-resume-'+[guid]::NewGuid().ToString('N'))
        Invoke-Checked 'git' @('worktree','add','--detach',$worktree,$resumeCommit)
        try {
            Push-Location $worktree
            try {
                $mode = (Read-Checked 'node' @('scripts/release-signature.mjs','--status')).Trim()
                $sp = Test-Path -LiteralPath 'security/signpath-config.json' -PathType Leaf
                $wf = if ($sp) {'signpath-windows.yml'} else {'windows.yml'}
                $runs = Read-Checked 'gh' @('run','list','--repo',$Repo,'--workflow',$wf,'--event','push','--commit',$resumeCommit,'--limit','100','--json','databaseId,headBranch,headSha') | ConvertFrom-Json
                $run = $runs | Where-Object {$_.headBranch -ceq $resumeTag -and $_.headSha -ceq $resumeCommit} | Select-Object -First 1
                if (!$run) {throw 'No matching tagged workflow run found.'}
                Invoke-Checked 'gh' @('run','watch',"$($run.databaseId)",'--repo',$Repo,'--exit-status')
                if ($sp) { & .\scripts\finish-signpath-release.ps1 -Tag $resumeTag -RunId $run.databaseId }
                elseif ($mode -eq 'signed') { throw 'Local signed mode requires the original verified release-dist assets. Use publish-signed-release.ps1 from the original tagged checkout.' }
                $published = Read-Checked 'gh' @('api',"repos/$Repo/releases/tags/$resumeTag") | ConvertFrom-Json
                if ($published.draft -or $published.prerelease -or !$published.immutable) {throw 'Release is not public, stable and immutable.'}
                Write-Host "Published: $($published.html_url)" -ForegroundColor Green
            } finally { Pop-Location }
        } finally {
            Write-Host "Resume checkout retained for inspection: $worktree"
        }
        return
    }

    if (Read-Checked 'git' @('status', '--porcelain')) { throw 'Commit your intended changes first.' }
    # These files are read by the release tests even before SignPath activation.
    # Reject an incomplete checkout before building, bumping versions or tagging.
    $requiredReleaseFiles = @(
        '.github/signpath-windows.template.yml',
        '.github/workflows/windows.yml',
        'release.ps1',
        'scripts/stage-release.mjs',
        'scripts/stage-release.test.mjs',
        'scripts/release-signature.mjs',
        'scripts/release-signature.test.mjs',
        'scripts/repair-terminal.test.mjs',
        'scripts/monitor-policy.test.mjs',
        'scripts/signpath-integration.test.mjs',
        'scripts/finish-signpath-release.ps1',
        'scripts/signpath-build.ps1',
        'setup-signpath.ps1',
        'security/signpath/app.xml',
        'security/signpath/uninstaller.xml',
        'security/signpath/installer.xml',
        'installer/Fixable.iss',
        'src-tauri/tauri.conf.json'
    )
    foreach ($path in $requiredReleaseFiles) { Assert-CommittedReleaseFile $path }

    # Check that the publishing workflow and staging script were installed together.
    # This catches a partially extracted patch before creating a new version or tag.
    $workflow = Get-Content -LiteralPath '.github/workflows/windows.yml' -Raw
    if ($workflow -notmatch 'Stage exact verified release assets' -or
        $workflow -notmatch 'release-dist/release-upload/' -or
        $workflow -notmatch 'Expected five release assets' -or
        !(Test-Path -LiteralPath 'scripts/stage-release.mjs' -PathType Leaf) -or
        !(Test-Path -LiteralPath 'scripts/stage-release.test.mjs' -PathType Leaf)) {
        throw 'The release pipeline is incomplete. Extract the whole hotfix into the repository root, including .github/workflows/windows.yml, and commit it before releasing.'
    }
    Invoke-Checked 'node' @('--test', 'scripts/stage-release.test.mjs', 'scripts/release-signature.test.mjs', 'scripts/repair-terminal.test.mjs', 'scripts/monitor-policy.test.mjs', 'scripts/signpath-integration.test.mjs')
    $signing = Read-Checked 'node' @('scripts/release-signature.mjs','--status')
    $signed = $signing.Trim() -eq 'signed'
    $signPathEnabled = Test-Path -LiteralPath 'security/signpath-config.json' -PathType Leaf
    $signPathWorkflow = Test-Path -LiteralPath '.github/workflows/signpath-windows.yml' -PathType Leaf
    if ($signPathEnabled -ne $signPathWorkflow) {throw 'Incomplete SignPath setup. Run setup-signpath.ps1 before publishing.'}
    if ($signPathEnabled -and !$signed) {throw 'SignPath mode requires the existing pinned local update-signing key.'}
    if ($signPathEnabled) {
        Assert-CommittedReleaseFile 'security/signpath-config.json'
        Assert-CommittedReleaseFile '.github/workflows/signpath-windows.yml'
        $c=Get-Content -LiteralPath 'security/signpath-config.json' -Raw | ConvertFrom-Json
        if ($c.actionCommit -notmatch '^[0-9a-f]{40}$' -or !$c.publisher -or !$c.projectSlug -or !$c.policySlug -or [guid]$c.organizationId -eq [guid]::Empty) {throw 'Invalid SignPath config. No tag created.'}
        $template=Get-Content -LiteralPath '.github/signpath-windows.template.yml' -Raw
        $active=Get-Content -LiteralPath '.github/workflows/signpath-windows.yml' -Raw
        if ($active.Replace("`r`n","`n").Trim() -cne $template.Replace('__SIGNPATH_ACTION_SHA__',$c.actionCommit).Replace("`r`n","`n").Trim()) {throw 'SignPath workflow differs from the reviewed template/action pin. Review and rerun setup-signpath.ps1.'}
    }
    $workflowName = if ($signPathEnabled) {'signpath-windows.yml'} else {'windows.yml'}
    if ($signed) {
        if (!$Wait -and !$DryRun) {throw 'Signed releases require -Wait (update.ps1 already uses it).'}
        $keyPath = if ($env:FIXABLE_SIGNING_KEY_FILE) {$env:FIXABLE_SIGNING_KEY_FILE} else {Join-Path $env:USERPROFILE '.fixable-signing\fixable-release-private.pem'}
        if (!(Test-Path -LiteralPath $keyPath -PathType Leaf)) {throw 'Pinned publisher key requires your local private key. No release was created.'}
        Invoke-Checked 'node' @('scripts/release-signature.mjs','--check-key',$keyPath)
    }
    Invoke-Checked 'gh' @('auth', 'status', '--hostname', 'github.com')
    $visibility = Read-Checked 'gh' @('repo','view',$Repo,'--json','visibility','--jq','.visibility')
    if ($visibility.Trim() -ne 'PUBLIC') {throw 'Fixable needs a public repository for its unauthenticated update checks.'}
    try {
        $immutability = (Read-Checked 'gh' @('api','-H','X-GitHub-Api-Version: 2026-03-10',"repos/$Repo/immutable-releases")) | ConvertFrom-Json
        if (!$immutability.enabled) { throw 'Release immutability is not enabled.' }
    } catch {
        throw "Enable release immutability in https://github.com/$Repo/settings (General > Releases). No signing key is required. No new tag was created."
    }

    Invoke-Checked 'git' @('fetch', 'origin', '--tags')
    & git merge-base --is-ancestor origin/main HEAD
    if ($LASTEXITCODE -ne 0) { throw 'main is behind origin/main, or origin/main does not exist. Integrate remote changes or push the initial commit first.' }

    $notesFile = Get-Item -LiteralPath 'Release note.md'
    if ($notesFile.PSIsContainer -or $notesFile.Length -gt 64KB -or [string]::IsNullOrWhiteSpace([IO.File]::ReadAllText($notesFile.FullName))) {
        throw 'Fill in Release note.md before publishing (maximum 64 KiB).'
    }
    $old = Read-Versions
    $v = [version]$old
    $next = switch ($Version) {
        'current' { $old }
        'patch' { "$($v.Major).$($v.Minor).$($v.Build+1)" }
        'minor' { "$($v.Major).$($v.Minor+1).0" }
        'major' { "$($v.Major+1).0.0" }
        default { $Version }
    }
    if ($Version -ne 'current' -and [version]$next -le $v) { throw "New version must be greater than $old." }
    $tag = "v$next"
    & git show-ref --verify --quiet "refs/tags/$tag"
    if ($LASTEXITCODE -eq 0) { throw "Tag $tag already exists. Inspect the failed workflow and any existing release. Do not move an existing release tag." }
    if ($LASTEXITCODE -ne 1) { throw 'Could not check existing tags.' }

    if ($DryRun) {
        Write-Host "Dry run: would release $old -> $next as $tag. No files, commits or tags were created." -ForegroundColor Cyan
        return
    }

    $start = Read-Checked 'git' @('rev-parse', 'HEAD')
    $mutating = $true

    if ($next -ne $old) {
        Invoke-Checked 'npm.cmd' @('version', $next, '--no-git-tag-version', '--ignore-scripts')
        Set-FileVersion 'src-tauri/tauri.conf.json' ('("version"\s*:\s*")' + [regex]::Escape($old) + '(")') $next
        Set-FileVersion 'src-tauri/Cargo.toml' '(?m)^(version[ \t]*=[ \t]*")[^"]+(")' $next
        Invoke-Checked 'cargo' @('update', '--workspace', '--manifest-path', 'src-tauri/Cargo.toml')
        if ((Read-Versions) -ne $next) { throw 'Version update did not complete.' }
    }

    # Check before committing; the workflow performs the full tests and build.
    Invoke-Checked 'npm.cmd' @('run', 'check')
    if ($signed -and !$signPathEnabled) {
        # Build/sign from the developer's trusted local source, never CI-supplied bytes.
        # Private key is not uploaded or exposed in a workflow secret.
        & .\build-installer.ps1
        Invoke-Checked 'node' @('scripts/stage-release.mjs')
        Invoke-Checked 'node' @('scripts/release-signature.mjs','--sign-local','release-dist/release-upload',$keyPath)
    }

    if ($next -ne $old) {
        Invoke-Checked 'git' (@('add', '--') + $VersionFiles)
        Invoke-Checked 'git' @('commit', '-m', "Release $tag")
    }
    Invoke-Checked 'git' @('tag', '-a', $tag, '-m', "Fixable $tag")
    $tagged = $true
    $commit = Read-Checked 'git' @('rev-parse', 'HEAD')

    # Atomic push: main and the tag reach GitHub together, or neither does.
    $pushAttempted = $true
    Invoke-Checked 'git' @('push', '--atomic', 'origin', 'HEAD:refs/heads/main', "refs/tags/$tag")
    $pushed = $true

    if ($signPathEnabled) {Write-Host "Queued $tag. Review and approve each SignPath request; this PC then verifies the signed files and publishes the update." -ForegroundColor Green}
    elseif ($signed) {Write-Host "Queued $tag. CI validates; this computer publishes the locally built, signed release after tests pass." -ForegroundColor Green} else {Write-Host "Queued $tag. GitHub Actions will test, build and publish the custom installer." -ForegroundColor Green}
    Write-Host "https://github.com/$Repo/actions"

    if (!$Wait) {
        Write-Host 'The release is not published yet. Monitor Actions until the release job passes.'
        return
    }

    $runId = $null
    for ($i = 0; $i -lt 60 -and !$runId; $i++) {
        $raw = Read-Checked 'gh' @('run', 'list', '--repo', $Repo, '--workflow', $workflowName, '--event', 'push', '--commit', $commit, '--limit', '10', '--json', 'databaseId,headBranch,headSha')
        $runs = $raw | ConvertFrom-Json
        $run = $runs | Where-Object { $_.headBranch -eq $tag -and $_.headSha -eq $commit } | Select-Object -First 1
        if ($run) { $runId = $run.databaseId } else { Start-Sleep -Seconds 3 }
    }
    if (!$runId) { throw "Tag pushed, but the workflow was not found. Check https://github.com/$Repo/actions; do not push another tag to retry." }

    Write-Host "Waiting for $workflowName run $runId for $tag. Signed publication completes locally, not in the legacy Publish job." -ForegroundColor Cyan
    Invoke-Checked 'gh' @('run', 'watch', "$runId", '--repo', $Repo, '--exit-status')
    if ($signPathEnabled) { & .\scripts\finish-signpath-release.ps1 -Tag $tag -RunId $runId -KeyPath $keyPath }
    elseif ($signed) { & .\scripts\publish-signed-release.ps1 -Tag $tag -Repo $Repo }
    $release = Read-Checked 'gh' @('api',"repos/$Repo/releases/tags/$tag") | ConvertFrom-Json
    if ($release.draft -or $release.prerelease -or !$release.immutable) { throw 'Release is not public, stable and immutable. Enable immutability and publish a new version.' }
    $expectedAssets = @("Fixable-$tag.zip", "Fixable-Setup-$tag.exe", "Fixable-Setup.exe", "latest.json", "Release-note.md")
    if ($signing.Trim() -eq 'signed') { $expectedAssets += 'latest.json.sig' }
    foreach ($asset in $expectedAssets) {
        if (@($release.assets | Where-Object { $_.name -ceq $asset -and $_.size -gt 0 -and $_.state -eq 'uploaded' -and $_.digest -match '^sha256:[0-9a-fA-F]{64}$' }).Count -ne 1) { throw "Release is missing a verified asset: $asset." }
    }
    $publicInstaller = $release.assets | Where-Object { $_.name -ceq 'Fixable-Setup.exe' }
    $versionedInstaller = $release.assets | Where-Object { $_.name -ceq "Fixable-Setup-$tag.exe" }
    if ($publicInstaller.size -ne $versionedInstaller.size -or $publicInstaller.digest -ine $versionedInstaller.digest) {
        throw 'Public installer alias does not match the verified versioned installer.'
    }
    Write-Host "Published: $($release.html_url)" -ForegroundColor Green
    Write-Host "Latest installer: https://github.com/$Repo/releases/latest/download/Fixable-Setup.exe"
    Write-Host "Custom Fixable clients can download and install $tag from Software updates."
}
catch {
    if ($pushed) { Write-Warning "Release $tag did not finish. Do not bump again. For SignPath, retry with .\release.ps1 $next -Resume after resolving the reported error." }
    throw
}
finally {
    # Undo local changes if nothing reached GitHub.
    if ($mutating -and !$pushed) {
        $safe = $true
        if ($pushAttempted) {
            $remoteTag = & git ls-remote --tags origin "refs/tags/$tag"
            $safe = ($LASTEXITCODE -eq 0) -and !$remoteTag
        }
        if ($safe) {
            if ($tagged) { & git tag -d $tag }
            & git reset --soft $start
            & git restore --source=HEAD --staged --worktree -- $VersionFiles
            Write-Warning 'Release failed. Local version changes were rolled back.'
        }
        else {
            Write-Warning "Could not confirm the push failed. Check GitHub for $tag before retrying."
        }
    }
    Pop-Location
}