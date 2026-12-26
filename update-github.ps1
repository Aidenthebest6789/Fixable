# Commit and push project changes to the connected Fixable repository.
# Usage: .\update-github.ps1 "Describe your changes" [-Yes]
[CmdletBinding()]
param(
    [Parameter(Position=0)]
    [ValidateNotNullOrEmpty()]
    [string]$Message = "Update Fixable",
    [switch]$Yes
)
$ErrorActionPreference = 'Stop'
$Repo = 'Aidenthebest6789/Fixable'
$ExpectedRemote = "https://github.com/$Repo"
function Git-Checked {
    param([string[]]$Arguments)
    & git @Arguments
    if ($LASTEXITCODE -ne 0) { throw "Git failed (exit $LASTEXITCODE). No further steps were run." }
}
function Git-Read {
    param([string[]]$Arguments)
    $lines = & git @Arguments
    if ($LASTEXITCODE -ne 0) { throw "Git failed (exit $LASTEXITCODE)." }
    return ($lines -join "`n")
}

Push-Location $PSScriptRoot
try {
    if ([string]::IsNullOrWhiteSpace($Message)) { throw 'Enter a commit message.' }
    $root = Git-Read @('rev-parse','--show-toplevel')
    if ([IO.Path]::GetFullPath($root) -ne [IO.Path]::GetFullPath($PSScriptRoot)) { throw 'Run this script from the Fixable Git project root.' }
    $branch = Git-Read @('branch','--show-current')
    if ($branch -ne 'main') { throw 'Switch to the main branch before pushing Fixable.' }
    $allowed = @($ExpectedRemote,"$ExpectedRemote.git","git@github.com:$Repo","git@github.com:$Repo.git","ssh://git@github.com/$Repo.git")
    $fetchUrls = (Git-Read @('remote','get-url','--all','origin')) -split "`n"
    $pushUrls = (Git-Read @('remote','get-url','--push','--all','origin')) -split "`n"
    foreach ($url in @($fetchUrls) + @($pushUrls)) {
        if ($url.Trim().TrimEnd('/') -notin $allowed) { throw "Origin must point to $ExpectedRemote. Connect the correct repository first." }
    }

    Git-Checked @('fetch','origin','--prune')
    & git show-ref --verify --quiet refs/remotes/origin/main
    if ($LASTEXITCODE -eq 0) {
        & git merge-base --is-ancestor origin/main HEAD
        if ($LASTEXITCODE -ne 0) { throw 'Your branch is behind or has diverged from origin/main. Integrate the remote changes first; this script will not force-push.' }
    } elseif ($LASTEXITCODE -ne 1) { throw 'Could not check the remote main branch.' }

    # A first migration from the old standalone Cargo project can leave a tracked
    # src-tauri/Cargo.lock. Stop staging it now that the root workspace owns the lock.
    $legacy = Git-Read @('ls-files','--','src-tauri/Cargo.lock')
    $status = Git-Read @('status','--short')
    if ($status -or $legacy) {
        Write-Host "Changes to be committed to $Repo :" -ForegroundColor Cyan
        if ($status) { Write-Host $status }
        if ($legacy) { Write-Host 'D  src-tauri/Cargo.lock (obsolete; root Cargo.lock is now authoritative)' }
        if (!$Yes) {
            $answer = Read-Host 'Review these files. Stage all project changes, commit and push? [y/N]'
            if ($answer -notmatch '^(y|yes)$') { Write-Host 'Cancelled; nothing staged by this script.'; return }
        }
        if ($legacy) {
            # Keep the existing local copy; only untrack it in Git. It is ignored by Cargo.
            Git-Checked @('rm','--cached','--','src-tauri/Cargo.lock')
        }
        Git-Checked @('add','-A','--','.')
        $staged = Git-Read @('diff','--cached','--name-only','--diff-filter=ACMR')
        foreach ($path in ($staged -split "`n")) {
            # Basic secret-file guard. Users still need to inspect their diff, especially
            # credentials embedded in otherwise ordinary source files.
            if ($path -match '(^|/)(\.env(?:\..*)?|\.tauri)(/|$)' -and $path -notmatch '(^|/)\.env\.example$' -or
                $path -match '\.(key|pem|pfx|p12|kdbx)$' -or $path -match '(^|/)id_(rsa|ed25519|ecdsa)$') {
                throw "Potential secret file staged: $path. Unstage it before retrying. Never commit a signing private key or credentials."
            }
        }
        & git diff --cached --quiet
        if ($LASTEXITCODE -eq 1) { Git-Checked @('commit','-m',$Message) }
        elseif ($LASTEXITCODE -ne 0) { throw 'Could not inspect staged changes.' }
    } else { Write-Host 'No new files to commit; checking for local commits to push.' }

    # Explicit refspec, no tags, no force. No release/version bump is triggered.
    Git-Checked @('push','-u','origin','HEAD:refs/heads/main')
    Write-Host "Source updated: $ExpectedRemote" -ForegroundColor Green
    Write-Host 'For a new app release use .\release.ps1 patch -Wait.'
} finally { Pop-Location }
