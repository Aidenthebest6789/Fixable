# Run only AFTER SignPath Foundation accepts the project and configures production signing.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][guid]$OrganizationId,
    [Parameter(Mandatory)][ValidatePattern('^[A-Za-z0-9_-]+$')][string]$ProjectSlug,
    [ValidatePattern('^[A-Za-z0-9_-]+$')][string]$SigningPolicySlug='release-signing',
    [ValidatePattern('^[0-9a-fA-F]{40}$')][string]$ActionCommit,
    [ValidateNotNullOrEmpty()][string]$Publisher='SignPath Foundation',
    [switch]$SaveLocalReadToken
)
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
    if ($OrganizationId -eq [guid]::Empty) {throw 'Use the real SignPath organization ID.'}
    $status=node scripts/release-signature.mjs --status
    if ($LASTEXITCODE -ne 0 -or $status -cne 'signed') {throw 'Configure your independent RSA updater key first. See docs/SIGNPATH-SETUP.md.'}
    $keyPath=if ($env:FIXABLE_SIGNING_KEY_FILE) {$env:FIXABLE_SIGNING_KEY_FILE} else {Join-Path $env:USERPROFILE '.fixable-signing\fixable-release-private.pem'}
    node scripts/release-signature.mjs --check-key $keyPath
    if ($LASTEXITCODE -ne 0) {throw 'Local private update key does not match.'}
    $remote=git remote get-url origin
    if ($LASTEXITCODE -ne 0 -or $remote -notin @('https://github.com/Aidenthebest6789/Fixable','https://github.com/Aidenthebest6789/Fixable.git','git@github.com:Aidenthebest6789/Fixable.git','git@github.com:Aidenthebest6789/Fixable')) {throw 'Wrong repository.'}
    gh auth status --hostname github.com
    if ($LASTEXITCODE -ne 0) {throw 'Authenticate GitHub CLI first.'}
    if (!$ActionCommit) {
        $ActionCommit=gh api repos/SignPath/github-action-submit-signing-request/commits/v3 --jq .sha
        if ($LASTEXITCODE -ne 0 -or $ActionCommit -notmatch '^[0-9a-fA-F]{40}$') {throw 'Could not resolve the official SignPath v3 action to a commit.'}
    }
    $ActionCommit=$ActionCommit.ToLowerInvariant()
    Write-Host "Review the exact action source: https://github.com/SignPath/github-action-submit-signing-request/tree/$ActionCommit"
    Write-Host 'This activates production signing, assumes SignPath has accepted MIT-licensed Fixable, and adds the required attribution. It does not upload secrets or authorize any signing request.'
    if ((Read-Host 'After approval, review the action and confirm the published team roles, type ACTIVATE') -cne 'ACTIVATE') {throw 'Activation cancelled.'}
    $template=Get-Content -LiteralPath .github/signpath-windows.template.yml -Raw
    if ([regex]::Matches($template,'__SIGNPATH_ACTION_SHA__').Count -ne 3) {throw 'Signing workflow template incomplete.'}
    $workflow=$template.Replace('__SIGNPATH_ACTION_SHA__',$ActionCommit)
    $config=[ordered]@{organizationId=$OrganizationId.ToString();projectSlug=$ProjectSlug;policySlug=$SigningPolicySlug;publisher=$Publisher;actionCommit=$ActionCommit}
    $policyPath=Join-Path $PSScriptRoot 'CODE-SIGNING-POLICY.md'
    $policy=[IO.File]::ReadAllText($policyPath)
    $credit='Free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).'
    $policy=$policy.Replace('SignPath Foundation application pending. Fixable does not claim to be accepted or signed by SignPath until the service is approved and activated.','Fixable is configured to use the SignPath Foundation production signing service for approved releases.').Replace('<!-- SIGNPATH-CREDIT -->',$credit).Replace('Upon approved production activation, SignPath attribution will be displayed here.','')
    $utf8=[Text.UTF8Encoding]::new($false)
    [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'security/signpath-config.json'),($config|ConvertTo-Json)+"`n",$utf8)
    [IO.File]::WriteAllText((Join-Path $PSScriptRoot '.github/workflows/signpath-windows.yml'),$workflow,$utf8)
    [IO.File]::WriteAllText($policyPath,$policy,$utf8)
    if ($SaveLocalReadToken) {
        if ($env:OS -ne 'Windows_NT' -or !$env:LOCALAPPDATA) {throw 'Local DPAPI token storage requires Windows.'}
        $tokenDir=Join-Path $env:LOCALAPPDATA 'Fixable\SignPath'
        $tokenFile=Join-Path $tokenDir 'read-token.dpapi'
        if (Test-Path -LiteralPath $tokenFile) {Write-Host 'Existing local encrypted read token preserved.'}
        else {
            New-Item -ItemType Directory -Path $tokenDir -Force | Out-Null
            $secret=Read-Host 'Enter your PERSONAL SignPath read-access API token (not the CI submitter token)' -AsSecureString
            try {
                if ($secret.Length -eq 0) {throw 'No token entered.'}
                $encrypted=ConvertFrom-SecureString -SecureString $secret
                [IO.File]::WriteAllText($tokenFile,$encrypted,$utf8)
            } finally {$secret.Dispose()}
            Write-Host 'Saved a Windows DPAPI-encrypted token for this Windows account and PC only.'
        }
    }
    Write-Host 'SignPath configured. Add the CI submitter token to the signpath-release GitHub environment, review changes, and commit both generated files. Never commit API tokens or private keys.' -ForegroundColor Green
} finally {Pop-Location}
