# Fixed, read-only Windows hardware inventory. No user strings or shell commands are interpolated.
$ErrorActionPreference = 'SilentlyContinue'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
function cim($class,$ns='root/cimv2') {
    @(Get-CimInstance -Namespace $ns -ClassName $class -OperationTimeoutSec 3 -ErrorAction SilentlyContinue)
}
$cpu = @(cim Win32_Processor | ForEach-Object { $_.Name.Trim() })
$gpu = @(cim Win32_VideoController | ForEach-Object { [string]$_.Name })
$ram = @(cim Win32_PhysicalMemory | ForEach-Object { [ordered]@{ capacity=$_.Capacity; type=$_.SMBIOSMemoryType; speed=$_.ConfiguredClockSpeed; rated=$_.Speed } })
$bios = @(cim Win32_BIOS | ForEach-Object { [string]$_.SMBIOSBIOSVersion })
$disks = @(cim Win32_DiskDrive | ForEach-Object { [ordered]@{name=[string]$_.Model;size=$_.Size;media=[string]$_.MediaType} })
$static = @(cim BatteryStaticData 'root/wmi' | Where-Object { $_.DesignedCapacity -gt 0 -and $_.DesignedCapacity -lt 4294967295 })
$full = @(cim BatteryFullChargedCapacity 'root/wmi')
$status = @(cim BatteryStatus 'root/wmi')
$battery = @(cim Win32_Battery | ForEach-Object {[ordered]@{name=[string]$_.Name;charge=$_.EstimatedChargeRemaining;status=$_.BatteryStatus}})
$capacities = @($static | ForEach-Object {
    $b = $_; $f = $full | Where-Object InstanceName -eq $b.InstanceName | Select-Object -First 1
    $t = $status | Where-Object InstanceName -eq $b.InstanceName | Select-Object -First 1
    [ordered]@{design=$b.DesignedCapacity; full=if($f.FullChargedCapacity -gt 0 -and $f.FullChargedCapacity -lt 4294967295){$f.FullChargedCapacity}else{$null}; charging=$t.Charging; online=$t.PowerOnline}
})
$adapters = @(Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object Status -eq 'Up' | ForEach-Object {
    [ordered]@{name=[string]$_.Name;description=[string]$_.InterfaceDescription;speed=$_.LinkSpeed;rx_speed=$_.ReceiveLinkSpeed;tx_speed=$_.TransmitLinkSpeed}
})
# Driver reports the negotiated standard; never guess Wi-Fi generation from a link rate.
$radio = $null
try {
  $netsh = Join-Path ([Environment]::SystemDirectory) 'netsh.exe'
  $lines = & $netsh wlan show interfaces 2>$null
  $match = $lines | Select-String '802\.11(?:be|ax|ac|n|a|b|g)\b' | Select-Object -First 1
  if ($match) {$radio = [regex]::Match([string]$match,'802\.11(?:be|ax|ac|n|a|b|g)\b').Value}
} catch {}
# Recent system warnings are evidence for recommendations, not automatic repairs.
$healthEvents = @(Get-WinEvent -FilterHashtable @{LogName='System';StartTime=(Get-Date).AddHours(-24);Level=2,3;Id=7,20,51,55,98,129,153} -MaxEvents 50 -ErrorAction SilentlyContinue |
  Where-Object { $_.ProviderName -match '^(disk|Ntfs|Microsoft-Windows-Ntfs|storahci|stornvme|Microsoft-Windows-WindowsUpdateClient)$' } |
  Group-Object ProviderName,Id | ForEach-Object { [ordered]@{provider=[string]$_.Group[0].ProviderName;id=$_.Group[0].Id;count=$_.Count} })
[ordered]@{cpu=$cpu;gpu=$gpu;ram=$ram;bios=$bios;disks=$disks;battery=$battery;capacities=$capacities;adapters=$adapters;radio=$radio;health_events=$healthEvents} | ConvertTo-Json -Depth 6 -Compress