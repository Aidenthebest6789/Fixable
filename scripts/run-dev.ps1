$ErrorActionPreference = "Stop"

# Quote one argument the way Windows programs parse their command line.
function ConvertTo-NativeArgument([string]$Value) {
    if ($Value -and $Value -notmatch '[\s"]') {
        return $Value
    }

    # Double any backslashes that precede a quote, including the closing one.
    $escaped = $Value -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1'
    return '"' + $escaped + '"'
}

try {
    if ($args.Count -lt 1) {
        throw "No executable was provided by Cargo."
    }

    $exe = (Resolve-Path -LiteralPath $args[0]).ProviderPath
    $appArgs = @($args | Select-Object -Skip 1)

    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    $isAdmin = $principal.IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator
    )

    $options = @{
        FilePath         = $exe
        WorkingDirectory = (Get-Location).ProviderPath
        Wait             = $true
        PassThru         = $true
    }

    if ($appArgs.Count -gt 0) {
        $options.ArgumentList = @($appArgs | ForEach-Object { ConvertTo-NativeArgument $_ }) -join ' '
    }

    if ($isAdmin) {
        $options.NoNewWindow = $true
    }
    else {
        $options.Verb = "RunAs"
        Write-Host "Requesting administrator permissions for Fixable..." -ForegroundColor Cyan
    }

    $process = Start-Process @options
    exit $process.ExitCode
}
catch {
    # 1223 = the UAC prompt was cancelled.
    $cause = $_.Exception.GetBaseException()
    $cancelled = $cause.NativeErrorCode -eq 1223 -or $_.Exception.Message -match 'canceled by the user'

    $message = if ($cancelled) {
        "Administrator permission was declined."
    }
    else {
        $_.Exception.Message
    }

    Write-Host "Unable to launch Fixable: $message" -ForegroundColor Red
    exit 1
}