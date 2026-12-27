# Independently query Windows managed storage. Never correlate by model name or
# assume Win32_DiskDrive.Status=OK is a SMART health result.
$ErrorActionPreference='SilentlyContinue'
$ProgressPreference='SilentlyContinue'
[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false)
function serial($value) { if($null -eq $value){return ''}; return ([string]$value).Trim().ToUpperInvariant() }
function healthLabel($v){
 if($null -eq $v){return $null}
 switch([string]$v){ '0' {return 'Healthy'} '1' {return 'Warning'} '2' {return 'Unhealthy'} 'Healthy' {return 'Healthy'} 'Warning' {return 'Warning'} 'Unhealthy' {return 'Unhealthy'} 'Degraded' {return 'Degraded'} default {return $null} }
}
function goodNumber($v,$max){ return ($null -ne $v -and [double]$v -ge 0 -and [double]$v -le $max) }
$devices=@(Get-CimInstance -ClassName Win32_DiskDrive -OperationTimeoutSec 3 -ErrorAction SilentlyContinue | Select-Object -First 32)
$managed=@(Get-Disk -ErrorAction SilentlyContinue | Select-Object -First 32)
$physical=@(Get-PhysicalDisk -ErrorAction SilentlyContinue | Select-Object -First 32)
$prediction=@(Get-CimInstance -Namespace root/wmi -ClassName MSStorageDriver_FailurePredictStatus -OperationTimeoutSec 3 -ErrorAction SilentlyContinue)
$rows=@()
foreach($d in $devices) {
 if($null -eq $d.Index){continue}
 $index=[int]$d.Index
 $sn=serial $d.SerialNumber
 $m=@($managed | Where-Object {$null -ne $_.Number -and [int]$_.Number -eq $index})
 if($m.Count -ne 1){$m=$null}else{$m=$m[0]}
 # DeviceId is not guaranteed to be a disk number for Storage Spaces.
 $p=@()
 if($sn -ne '' -and @($devices | Where-Object {(serial $_.SerialNumber) -ceq $sn}).Count -eq 1){
   $p=@($physical | Where-Object {(serial $_.SerialNumber) -ceq $sn})
 }
 if($p.Count -ne 1){$p=$null}else{$p=$p[0]}
 $health=$null;$source=$null
 if($null -ne $m){$health=healthLabel $m.HealthStatus;if($health){$source='Windows disk health'}}
 if($null -ne $p){$ph=healthLabel $p.HealthStatus;if($ph -and (!$health -or $ph -ne 'Healthy')){$health=$ph;$source='Windows physical disk health'}}
 $match=@()
 if($d.PNPDeviceID){$id=[string]$d.PNPDeviceID;$match=@($prediction | Where-Object {$_.Active -ne $false -and ($_.InstanceName -ieq $id -or $_.InstanceName -imatch ('^'+[regex]::Escape($id)+'_[0-9]+$'))})}
 $smart=$null
 if($match.Count -eq 1 -and $null -ne $match[0].PredictFailure){$smart=[bool]$match[0].PredictFailure}
 $r=$null
 try {
    if($null -ne $p){$r=Get-StorageReliabilityCounter -PhysicalDisk $p -ErrorAction Stop | Select-Object -First 1}
    elseif($null -ne $m){$r=Get-StorageReliabilityCounter -Disk $m -ErrorAction Stop | Select-Object -First 1}
 } catch {}
 $rows+=@([ordered]@{
    index=$index; name=[string]$d.Model; serial=$sn; size=$d.Size; media=if($null -ne $p){[string]$p.MediaType}else{$null}; bus=if($null -ne $m){[string]$m.BusType}else{$null};
    health=$health;health_source=$source;smart=$smart;smart_source=if($null -ne $smart){'Windows SMART prediction'}else{$null};
    temperature=if($null -ne $r -and (goodNumber $r.Temperature 150) -and $r.Temperature -gt 0){[double]$r.Temperature}else{$null};
    wear=if($null -ne $r -and (goodNumber $r.Wear 255)){[double]$r.Wear}else{$null};
    read_errors=if($null -ne $r -and $null -ne $r.ReadErrorsUncorrected){[string]$r.ReadErrorsUncorrected}else{$null};
    write_errors=if($null -ne $r -and $null -ne $r.WriteErrorsUncorrected){[string]$r.WriteErrorsUncorrected}else{$null};
    power_on_hours=if($null -ne $r -and $null -ne $r.PowerOnHours){[string]$r.PowerOnHours}else{$null}
 })
}
# Managed disk inventory is a fallback when Win32_DiskDrive is unavailable.
foreach($m in $managed){
 if($null -eq $m.Number -or @($rows|Where-Object {$_.index -eq [int]$m.Number}).Count){continue}
 $health=healthLabel $m.HealthStatus
 $rows+=@([ordered]@{index=[int]$m.Number;name=[string]$m.FriendlyName;serial=(serial $m.SerialNumber);size=$m.Size;bus=[string]$m.BusType;health=$health;health_source=if($health){'Windows disk health'}else{$null}})
}
[ordered]@{disks=@($rows)}|ConvertTo-Json -Depth 5 -Compress