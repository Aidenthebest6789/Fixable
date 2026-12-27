# Launch normal UI and Cargo tests without requesting administrator privileges.
$ErrorActionPreference = 'Stop'
if ($args.Count -lt 1) { throw 'Cargo did not supply an executable.' }
$exe = (Resolve-Path -LiteralPath $args[0]).Path
$appArgs = @($args | Select-Object -Skip 1)
& $exe @appArgs
exit $LASTEXITCODE
