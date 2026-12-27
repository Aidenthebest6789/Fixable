# Fixes the release workflow to expect one installer (Fixable-Setup.exe), then releases.
param(
    [string]$Repo = 'C:\Users\aiden\Fixable',
    [switch]$NoPush   # edit and check only
)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $Repo

function Assert-Ok($what) { if ($LASTEXITCODE -ne 0) { throw "$what failed." } }

# --- Safety checks (nothing is changed yet) ---
$branch = git branch --show-current
Assert-Ok 'git branch'
if ($branch -ne 'main') { throw "You are on '$branch'. Switch to main first." }
if (git status --porcelain --untracked-files=no) { throw 'You have uncommitted changes. Commit or stash them first.' }

$hits = @(git grep -n -F 'Fixable-Setup-' -- . ':(exclude).github/workflows' ':(exclude)build-installer.ps1' ':(exclude)*.md')
if ($hits.Count) {
    $hits | Write-Host
    throw 'Other code still uses the versioned installer name. Nothing was changed. Send these lines to Claude.'
}

$tmp = Join-Path $env:TEMP ('fixable-check-' + [Guid]::NewGuid().ToString('N'))
gh run download 52042672460 --dir $tmp
Assert-Ok 'Downloading the failed build'
$json = Get-ChildItem -LiteralPath $tmp -Recurse -File -Filter latest.json | Select-Object -First 1
if (!$json) { throw 'latest.json was not in the download.' }
$m = Get-Content -LiteralPath $json.FullName -Raw | ConvertFrom-Json
if ($m.name -cne 'Fixable-Setup.exe' -or !$m.url.EndsWith('/Fixable-Setup.exe')) {
    throw "latest.json names '$($m.name)', not Fixable-Setup.exe. Nothing was changed. Send this to Claude."
}

# --- Edit the workflow ---
$found = @(Get-ChildItem -LiteralPath '.github\workflows' -File |
    Where-Object { Select-String -LiteralPath $_.FullName -SimpleMatch 'Expected four release assets' -Quiet })
if ($found.Count -ne 1) { throw 'Could not find the one workflow to fix.' }
$path = $found[0].FullName
$text = [IO.File]::ReadAllText($path)

function Edit-Once($pattern, $replacement) {
    $count = [regex]::Matches($script:text, $pattern).Count
    if ($count -ne 1) { throw "Expected one match for: $pattern (found $count). Nothing was saved." }
    $script:text = [regex]::Replace($script:text, $pattern, $replacement)
}

Edit-Once '[ \t]*release-dist/Fixable-Setup-v\*\.exe\r?\n' ''
Edit-Once '"Fixable-Setup-\$tag\.exe",' ''
Edit-Once 'Expected four release assets' 'Expected three release assets'
Edit-Once '"release/Fixable-Setup-\$tag\.exe"' "'release/Fixable-Setup.exe'"
Edit-Once "(?s)[ \t]*# Both names must refer.*?'Public installer alias mismatch' \}\r?\n" ''

[IO.File]::WriteAllText($path, $text)
git --no-pager diff --stat
Write-Host 'Workflow fixed.' -ForegroundColor Green
if ($NoPush) { return }

# --- Commit, push, release ---
git add -- $path
Assert-Ok 'git add'
git commit -m 'Match release workflow to single installer filename'
Assert-Ok 'git commit'
git push
Assert-Ok 'git push'
& .\update.ps1 -SkipSource -Type patch
Assert-Ok 'Release'