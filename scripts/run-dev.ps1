$ErrorActionPreference = "Stop"

if ($args.Count -lt 1) {
    Write-Error "No executable was provided by Cargo."
    exit 1
}

try {
    $exe = (Resolve-Path -LiteralPath $args[0]).Path
    $appArgs = @($args | Select-Object -Skip 1)

    # Run test executables normally without requesting elevation.
    if ([IO.Path]::GetFileName($exe) -ine "fixable.exe") {
        & $exe @appArgs
        exit $LASTEXITCODE
    }

    # Never request interactive elevation in GitHub Actions.
    if ($env:GITHUB_ACTIONS -eq "true") {
        & $exe @appArgs
        exit $LASTEXITCODE
    }

    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)

    $isAdmin = $principal.IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator
    )

    if ($isAdmin) {
        & $exe @appArgs
        exit $LASTEXITCODE
    }

    Write-Host "Requesting administrator permissions for Fixable..." -ForegroundColor Cyan

    $options = @{
        FilePath         = $exe
        Verb             = "RunAs"
        WorkingDirectory = (Get-Location).Path
        Wait             = $true
        PassThru         = $true
    }

    if ($appArgs.Count -gt 0) {
        $options.ArgumentList = $appArgs
    }

    $process = Start-Process @options
    exit $process.ExitCode
}
catch {
    Write-Host "Unable to launch: $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}