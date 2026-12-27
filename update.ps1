<#
.SYNOPSIS
    Publishes source changes, then publishes a Fixable update.

.DESCRIPTION
    Step 1 runs update-github.ps1 with your commit message.
    Step 2 runs release.ps1 with the release type and -Wait.
    Step 2 runs only if step 1 succeeds.

.PARAMETER Message
    Commit message passed to update-github.ps1.

.PARAMETER Type
    Release type: patch (default), minor or major.

.PARAMETER SkipSource
    Run only the release step, for example after a release failed
    although the source was already published.

.PARAMETER Force
    Do not ask for confirmation before a major release.

.EXAMPLE
    .\update.ps1 "Fix crash on startup"

.EXAMPLE
    .\update.ps1 "Add dark mode" minor

.EXAMPLE
    .\update.ps1 -SkipSource -Type patch

.EXAMPLE
    .\update.ps1 "Test run" -WhatIf
#>
[CmdletBinding(SupportsShouldProcess = $true, DefaultParameterSetName = "Publish")]
param(
    [Parameter(Mandatory = $true, Position = 0, ParameterSetName = "Publish")]
    [ValidateNotNullOrEmpty()]
    [string]$Message,

    [Parameter(Position = 1)]
    [ValidateSet("patch", "minor", "major")]
    [string]$Type = "patch",

    [Parameter(Mandatory = $true, ParameterSetName = "ReleaseOnly")]
    [switch]$SkipSource,

    [switch]$Force,

    [Parameter(Mandatory = $true, ParameterSetName = "Resume")]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$ResumeVersion
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"
# Exit codes are checked explicitly below (matters on PowerShell 7.3+).
$PSNativeCommandUseErrorActionPreference = $false

# Run child scripts with the same PowerShell edition as this one.
$shellName = if ($PSVersionTable.PSEdition -eq "Core") { "pwsh" } else { "powershell" }
$shell = (Get-Command $shellName -CommandType Application | Select-Object -First 1).Source

$sourceScript = Join-Path $PSScriptRoot "update-github.ps1"
$releaseScript = Join-Path $PSScriptRoot "release.ps1"

function Invoke-Step {
    param(
        [string]$Name,
        [string]$Script,
        [string[]]$Arguments
    )

    Write-Host "`n$Name..." -ForegroundColor Cyan
    $timer = [System.Diagnostics.Stopwatch]::StartNew()

    & $shell -NoProfile -ExecutionPolicy Bypass -File $Script @Arguments

    if ($LASTEXITCODE -ne 0) {
        throw "$Name failed with exit code $LASTEXITCODE."
    }

    Write-Host ("Done in {0:mm\:ss}." -f $timer.Elapsed) -ForegroundColor DarkGray
}

function Assert-Ready {
    # Check everything up front, so nothing is pushed if a later step cannot run.
    $required = @($releaseScript)
    if (-not $SkipSource) { $required += $sourceScript }

    foreach ($path in $required) {
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
            throw "Required script not found: $path"
        }
    }

    if (-not $SkipSource) {
        if ($Message.Trim().Length -eq 0) {
            throw "The commit message cannot be blank."
        }
        if ($Message.StartsWith("-")) {
            throw "The commit message cannot start with '-' (it would be read as a parameter)."
        }
        # Before 7.3, PowerShell garbles double quotes passed to another process.
        if ($PSVersionTable.PSVersion -lt [version]"7.3" -and $Message.Contains('"')) {
            throw "Use single quotes inside the commit message. This PowerShell version cannot pass double quotes safely."
        }
    }

    if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
        throw "Git was not found on PATH."
    }

    $branch = git rev-parse --abbrev-ref HEAD
    if ($LASTEXITCODE -ne 0) {
        throw "Could not read the Git branch in $PSScriptRoot."
    }
    if ($branch -eq "HEAD") {
        throw "Detached HEAD. Check out a branch before publishing."
    }
    if (git diff --name-only --diff-filter=U) {
        throw "There are unresolved merge conflicts."
    }

    return $branch
}

$exitCode = 0
$sourcePublished = $false
Push-Location -LiteralPath $PSScriptRoot

try {
    if ($PSCmdlet.ParameterSetName -eq 'Resume') {
        if ($PSCmdlet.ShouldProcess("Fixable v$ResumeVersion", "Resume existing release")) {
            Invoke-Step -Name "Resuming Fixable release" -Script $releaseScript -Arguments $ResumeVersion, "-Resume"
        }
        return
    }
    $branch = Assert-Ready
    Write-Host "Branch: $branch | Release type: $Type" -ForegroundColor DarkGray

    if ($Type -eq "major" -and -not $Force -and -not $WhatIfPreference) {
        if (-not $PSCmdlet.ShouldContinue("Publish a MAJOR release from '$branch'?", "Confirm major release")) {
            Write-Host "Cancelled. Nothing was published." -ForegroundColor Yellow
            return
        }
    }

    if (-not $SkipSource) {
        if ($PSCmdlet.ShouldProcess("branch '$branch'", "Publish source changes")) {
            Invoke-Step -Name "Publishing source changes" -Script $sourceScript -Arguments $Message
            $sourcePublished = $true
        }
    }

    if ($PSCmdlet.ShouldProcess("Fixable", "Publish $Type release")) {
        Invoke-Step -Name "Publishing Fixable update" -Script $releaseScript -Arguments $Type, "-Wait"
        Write-Host "`nRelease process completed!" -ForegroundColor Green
    }
}
catch {
    $exitCode = 1
    Write-Host "`nERROR: $($_.Exception.Message)" -ForegroundColor Red

    if ($sourcePublished) {
        Write-Host "Source was published, but the release did not finish." -ForegroundColor Yellow
        Write-Host "Check the failed GitHub Actions job and any existing tag or draft first. Do not bump the version again until the cause has been fixed." -ForegroundColor Yellow
        Write-Host "  gh run list --limit 5" -ForegroundColor Yellow
        Write-Host "  gh run view <run-id> --log-failed" -ForegroundColor Yellow
        if (Test-Path -LiteralPath 'security/signpath-config.json') {
            Write-Host 'For an already successful SignPath run, resume the same tag with scripts/finish-signpath-release.ps1 -Tag <tag> -RunId <run-id>.' -ForegroundColor Yellow
        }
    }
}
finally {
    Pop-Location
}

exit $exitCode