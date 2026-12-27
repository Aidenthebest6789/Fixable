# Windows PowerShell 5.1. One JSON line per provider so a slow provider cannot
# erase an earlier successful measurement. These are read-only queries.
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false)
function Write-Result($provider,$status,$rows) {
  $result=[ordered]@{provider=$provider;status=$status;sensors=@($rows)}
  [Console]::WriteLine(($result | ConvertTo-Json -Depth 5 -Compress))
}
function Read-Wmi($namespace,$class,$filter) {
  # LHM/OHM publish classic WMI objects. Try local DCOM first, then CIM
  # when the first API cannot query the provider.
  $params=@{Namespace=$namespace;ErrorAction='Stop'}
  if($filter){$params.Filter=$filter}
  try { Get-WmiObject -Class $class @params }
  catch {
    if((Failure-Status $_) -in @('not exposed','access denied')){throw}
    Get-CimInstance -ClassName $class @params -OperationTimeoutSec 2
  }
}
function Failure-Status($e) {
  $code=$e.Exception.HResult
  $detail=[string]$e.Exception.ErrorCode
  $status=[string]$e.Exception.StatusCode
  if($code -in @(-2147217405,-2147024891) -or $detail -eq 'AccessDenied' -or $status -eq 'AccessDenied' -or $e.CategoryInfo.Category -eq 'PermissionDenied'){return 'access denied'}
  if($code -in @(-2147217394,-2147217392) -or $detail -in @('InvalidNamespace','InvalidClass') -or $status -in @('InvalidNamespace','InvalidClass') -or $e.CategoryInfo.Category -eq 'ObjectNotFound'){return 'not exposed'}
  return 'query failed'
}
# A separate record lets Fixable know whether the optional local REST fallback
# can be tried, even if an unrelated WMI provider subsequently stalls.
$lhmRunning=[bool](Get-Process -Name LibreHardwareMonitor -ErrorAction SilentlyContinue)
[Console]::WriteLine((@{provider='LibreHardwareMonitor process';status=($(if($lhmRunning){'running'}else{'not running'}));sensors=@()} | ConvertTo-Json -Compress))
foreach($provider in @('LibreHardwareMonitor','OpenHardwareMonitor')){
  try {
    $rows=@(Read-Wmi ('root\'+$provider) 'Sensor' "SensorType='Temperature'" |
      Where-Object {$null -ne $_.Value -and $_.Value -gt 0 -and $_.Value -lt 150 -and $_.Identifier} |
      Select-Object -First 128 | ForEach-Object {
        [ordered]@{name=[string]$_.Name;identifier=[string]$_.Identifier;value=[double]$_.Value;source=$provider}
      })
    Write-Result $provider $(if($rows.Count){'reading'}else{'no temperature readings'}) $rows
  } catch { Write-Result $provider (Failure-Status $_) @() }
}
# ACPI zones are platform thermal zones, never CPU package or core readings.
$zones=@()
try {
  $zones=@(Read-Wmi 'root\wmi' 'MSAcpi_ThermalZoneTemperature' $null |
    Where-Object {$_.Active -ne $false -and $_.CurrentTemperature -gt 0} |
    Select-Object -First 24 | ForEach-Object {
      $c=([double]$_.CurrentTemperature/10.0)-273.15
      if($c -gt 0 -and $c -lt 150){[ordered]@{name=[string]$_.InstanceName;identifier='acpi-zone';value=[math]::Round($c,1);source='Windows ACPI thermal zone'}}
    })
  Write-Result 'Windows ACPI' $(if($zones.Count){'reading'}else{'no temperature readings'}) $zones
 } catch { Write-Result 'Windows ACPI' (Failure-Status $_) @() }
# Windows performance counters can expose platform temperatures even when
# root\wmi is restricted. Temperature is Kelvin (not tenths of Kelvin).
if(!$zones.Count){
  try {
    $zones=@(Read-Wmi 'root\cimv2' 'Win32_PerfFormattedData_Counters_ThermalZoneInformation' $null |
      Where-Object {$_.Name -ne '_Total' -and $_.Temperature -gt 0} |
      Select-Object -First 24 | ForEach-Object {
        $c=[double]$_.Temperature-273.15
        if($c -gt 0 -and $c -lt 150){[ordered]@{name=[string]$_.Name;identifier='acpi-zone';value=[math]::Round($c,1);source='Windows thermal zone counter'}}
      })
    Write-Result 'Windows thermal zone counter' $(if($zones.Count){'reading'}else{'no temperature readings'}) $zones
  } catch { Write-Result 'Windows thermal zone counter' (Failure-Status $_) @() }
}

# Compatibility fallback for installed drivers without usable NVML symbols.
# Run only after native NVML fails; earlier sensor records are already flushed.
if($probeNvidia){
  try {
    $rows=@()
    $nv=Join-Path ([Environment]::SystemDirectory) 'nvidia-smi.exe'
    if(!(Test-Path -LiteralPath $nv -PathType Leaf)){
      $nv=Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'NVIDIA Corporation\NVSMI\nvidia-smi.exe'
    }
    if(Test-Path -LiteralPath $nv -PathType Leaf){
      foreach($line in @(& $nv --query-gpu=index,temperature.gpu --format=csv,noheader,nounits 2>$null | Select-Object -First 32)){
        if($line -match '^\s*([0-9]+)\s*,\s*([0-9]+)\s*$' -and [int]$Matches[2] -gt 0 -and [int]$Matches[2] -lt 150){
          $rows+=@([ordered]@{name='GPU '+$Matches[1]+' core';identifier='/gpu/nvidia/'+$Matches[1];value=[int]$Matches[2];source='NVIDIA driver tool'})
        }
      }
      Write-Result 'NVIDIA driver tool' $(if($rows.Count){'reading'}else{'no temperature readings'}) $rows
    }
  } catch { Write-Result 'NVIDIA driver tool' 'query failed' @() }
}
