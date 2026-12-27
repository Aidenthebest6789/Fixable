# Commit and push project changes to the connected Fixable repository.
# Usage: .\update-github.ps1 "Describe your changes" [-Yes]

[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [ValidateNotNullOrEmpty()]
    [string]$Message = "Update Fixable",

    [switch]$Yes
)

$ErrorActionPreference = 'Stop'
$Repo = 'Aidenthebest6789/Fixable'
$ExpectedRemote = "https://github.com/$Repo"

function Invoke-GitChecked {
    param(
        [Parameter(Mandatory)]
        [string[]]$Arguments
    )

    & git @Arguments

    if ($LASTEXITCODE -ne 0) {
        throw "Git failed (exit $LASTEXITCODE). No further steps were run."
    }
}

function Get-GitOutput {
    param(
        [Parameter(Mandatory)]
        [string[]]$Arguments
    )

    $lines = & git @Arguments

    if ($LASTEXITCODE -ne 0) {
        throw "Git failed (exit $LASTEXITCODE)."
    }

    return ($lines -join "`n")
}

Push-Location $PSScriptRoot

try {
    # Validate Git installation.
    if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
        throw 'Git is not installed or is missing from PATH.'
    }

    # Validate commit message.
    if ([string]::IsNullOrWhiteSpace($Message)) {
        throw 'Enter a commit message.'
    }

    $Message = $Message.Trim()

    # Validate project directory.
    $root = Get-GitOutput @(
        'rev-parse',
        '--show-toplevel'
    )

    if (
        [IO.Path]::GetFullPath($root) -ne
        [IO.Path]::GetFullPath($PSScriptRoot)
    ) {
        throw 'Run this script from the Fixable Git project root.'
    }

    # Validate branch.
    $branch = Get-GitOutput @(
        'branch',
        '--show-current'
    )

    if ($branch -ne 'main') {
        throw 'Switch to the main branch before pushing Fixable.'
    }

    # Validate repository URLs.
    $allowed = @(
        $ExpectedRemote,
        "$ExpectedRemote.git",
        "git@github.com:$Repo",
        "git@github.com:$Repo.git",
        "ssh://git@github.com/$Repo.git",
        "ssh://git@github.com/$Repo"
    )

    $fetchUrls = (
        Get-GitOutput @(
            'remote',
            'get-url',
            '--all',
            'origin'
        )
    ) -split "`n"

    $pushUrls = (
        Get-GitOutput @(
            'remote',
            'get-url',
            '--push',
            '--all',
            'origin'
        )
    ) -split "`n"

    foreach ($url in @($fetchUrls) + @($pushUrls)) {
        if ($url.Trim().TrimEnd('/') -notin $allowed) {
            throw "Origin must point to $ExpectedRemote. Connect the correct repository first."
        }
    }

    # Fetch the latest remote changes.
    Write-Host 'Checking remote repository...' -ForegroundColor Cyan

    Invoke-GitChecked @(
        'fetch',
        'origin',
        '--prune'
    )

    # Prevent pushing a behind or diverged branch.
    & git show-ref --verify --quiet refs/remotes/origin/main
    $remoteCheck = $LASTEXITCODE

    if ($remoteCheck -eq 0) {
        & git merge-base --is-ancestor origin/main HEAD
        $ancestorCheck = $LASTEXITCODE

        if ($ancestorCheck -eq 1) {
            throw 'Your branch is behind or has diverged from origin/main. Integrate the remote changes first; this script will not force-push.'
        }
        elseif ($ancestorCheck -ne 0) {
            throw 'Could not compare the local and remote branches.'
        }
    }
    elseif ($remoteCheck -ne 1) {
        throw 'Could not check the remote main branch.'
    }

    # Detect obsolete Cargo.lock from the previous workspace layout.
    $legacy = Get-GitOutput @(
        'ls-files',
        '--',
        'src-tauri/Cargo.lock'
    )

    $status = Get-GitOutput @(
        'status',
        '--short'
    )

    if ($status -or $legacy) {
        Write-Host ''
        Write-Host "Changes to be committed to ${Repo}:" -ForegroundColor Cyan

        if ($status) {
            Write-Host $status
        }

        if ($legacy) {
            Write-Host 'D  src-tauri/Cargo.lock (obsolete; root Cargo.lock is authoritative)' -ForegroundColor Yellow
        }

        # Request confirmation unless -Yes was supplied.
        if (-not $Yes) {
            $answer = Read-Host 'Review these files. Stage all project changes, commit and push? [y/N]'

            if ($answer -notmatch '^(y|yes)$') {
                Write-Host 'Cancelled; nothing staged by this script.' -ForegroundColor Yellow
                return
            }
        }

        # Stage project changes.
        Write-Host ''
        Write-Host 'Staging project changes...' -ForegroundColor Cyan

        Invoke-GitChecked @(
            'add',
            '-A',
            '--',
            '.'
        )

        # Remove the obsolete Cargo.lock from Git tracking.
        # Keep the local copy.
        if ($legacy) {
            Invoke-GitChecked @(
                'rm',
                '--cached',
                '--',
                'src-tauri/Cargo.lock'
            )
        }

        # Inspect staged files for potential credentials.
        $staged = Get-GitOutput @(
            '-c',
            'core.quotePath=false',
            'diff',
            '--cached',
            '--name-only',
            '--diff-filter=ACMR'
        )

        foreach ($path in ($staged -split "`n")) {
            if ([string]::IsNullOrWhiteSpace($path)) {
                continue
            }

            $path = $path.Trim()

            $isSensitiveDirectory = (
                $path -match '(^|/)(\.env(?:\..*)?|\.tauri)(/|$)'
            )

            $isExampleEnvironment = (
                $path -match '(^|/)\.env\.example$'
            )

            $isPrivateKey = (
                $path -match '\.(key|pem|pfx|p12|kdbx)$'
            )

            $isSSHKey = (
                $path -match '(^|/)id_(rsa|ed25519|ecdsa|dsa)$'
            )

            if (
                ($isSensitiveDirectory -and -not $isExampleEnvironment) -or
                $isPrivateKey -or
                $isSSHKey
            ) {
                throw "Potential secret file staged: $path. Unstage it before retrying. Never commit a signing private key or credentials."
            }
        }

        # Check whether there are staged changes.
        & git diff --cached --quiet
        $diffCheck = $LASTEXITCODE

        if ($diffCheck -eq 1) {
            Write-Host 'Creating commit...' -ForegroundColor Cyan

            Invoke-GitChecked @(
                'commit',
                '-m',
                $Message
            )
        }
        elseif ($diffCheck -ne 0) {
            throw 'Could not inspect staged changes.'
        }
        else {
            Write-Host 'No staged changes to commit.' -ForegroundColor Yellow
        }
    }
    else {
        Write-Host 'No new files to commit; checking for local commits to push.' -ForegroundColor Yellow
    }

    # Push only the main branch.
    # No tags, force-pushes or version bumps.
    Write-Host ''
    Write-Host 'Pushing changes to GitHub...' -ForegroundColor Cyan

    Invoke-GitChecked @(
        'push',
        '-u',
        'origin',
        'HEAD:refs/heads/main'
    )

    Write-Host ''
    Write-Host '========================================' -ForegroundColor Green
    Write-Host 'Fixable source updated successfully!' -ForegroundColor Green
    Write-Host '========================================' -ForegroundColor Green
    Write-Host "Repository: $ExpectedRemote"
    Write-Host "Branch: main"
    Write-Host ''
    Write-Host 'For a new app release, use:' -ForegroundColor Cyan
    Write-Host '.\release.ps1 patch -Wait'
}
catch {
    Write-Host ''
    Write-Host '========================================' -ForegroundColor Red
    Write-Host 'Fixable GitHub update failed.' -ForegroundColor Red
    Write-Host '========================================' -ForegroundColor Red
    Write-Host $_.Exception.Message -ForegroundColor Red

    throw
}
finally {
    Pop-Location
}