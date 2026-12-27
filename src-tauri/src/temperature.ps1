# Read only. Sensor names and provider identity are retained. No ACPI zone is
# presented as a CPU die temperature.
$ErrorActionPreference = 'SilentlyContinue'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$rows = @()
foreach ($provider in @('LibreHardwareMonitor', 'OpenHardwareMonitor')) {
  $ns = 'root/' + $provider
  $rows += @(Get-CimInstance -Namespace $ns -ClassName Sensor -OperationTimeoutSec 2 -ErrorAction SilentlyContinue |
    Where-Object { $_.SensorType -eq 'Temperature' -and $null -ne $_.Value -and $_.Value -gt 0 -and $_.Value -lt 150 } |
    Select-Object -First 128 | ForEach-Object {
      [ordered]@{name = [string]$_.Name; identifier = [string]$_.Identifier; value = [double]$_.Value; source = $provider }
    })
}
$zones = @(Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature -OperationTimeoutSec 2 -ErrorAction SilentlyContinue |
  Where-Object { $_.Active -ne $false -and $_.CurrentTemperature -gt 0 } | Select-Object -First 24 | ForEach-Object {
    $c = ([double]$_.CurrentTemperature / 10.0) - 273.15
    if ($c -gt -20 -and $c -lt 150) { [ordered]@{name = [string]$_.InstanceName; identifier = 'acpi-zone'; value = [math]::Round($c, 1); source = 'Windows ACPI thermal zone' } }
  })
$rows += @($zones)
# NVIDIA's driver tool is only used from fixed system-wide locations, never PATH.
try {
  $nv = Join-Path ([Environment]::SystemDirectory) 'nvidia-smi.exe'
  if (!(Test-Path -LiteralPath $nv -PathType Leaf)) { $nv = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'NVIDIA Corporation\NVSMI\nvidia-smi.exe' }
  if (Test-Path -LiteralPath $nv -PathType Leaf) {
    foreach ($line in @(& $nv --query-gpu=index, temperature.gpu --format=csv, noheader, nounits 2>$null)) {
      if ($line -match '^\s*([0-9]+)\s*,\s*([0-9]+)\s*$' -and [int]$Matches[2] -gt 0 -and [int]$Matches[2] -lt 150) {
        $rows += @([ordered]@{name = 'GPU ' + $Matches[1] + ' core'; identifier = '/gpu/nvidia/' + $Matches[1]; value = [int]$Matches[2]; source = 'NVIDIA driver' })
      }
    }
  }
}
catch {}
[ordered]@{sensors = @($rows) } | ConvertTo-Json -Depth 5 -Compress