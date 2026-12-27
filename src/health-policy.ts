// Accuracy rules shared by the UI and tests. A storage provider's "Healthy"
// is not equivalent to a SMART endurance measurement.
export type Sensor={name:string;identifier:string;value:number;source:string};
export type SensorKind="cpu"|"gpu"|"zone"|"other";
export function sensorKind(s:Sensor):SensorKind{
 const id=s.identifier.toLowerCase(),name=s.name.toLowerCase();
 if(id==="acpi-zone")return "zone";
 if(/^\/(intelcpu|amdcpu|cpu)(\/|$)/.test(id)&&/package|core|tctl|tdie|die|ccd|junction|cpu/.test(name))return "cpu";
 if(/^\/gpu(?:[\/-]|$)/.test(id))return "gpu";
 return "other";
}
export function validTemp(v:unknown):v is number{return typeof v==="number"&&Number.isFinite(v)&&v>0&&v<150}
export function hottest(sensors:Sensor[],kind:SensorKind):Sensor|null{
 const matches=sensors.filter(s=>sensorKind(s)===kind&&validTemp(s.value));
 // A GPU hotspot may be much warmer than its core. Prefer the main/core
 // measurement for the headline, leaving hotspot values in the sensor list.
 const preferred=kind==="gpu"?matches.filter(s=>!/hot.?spot|junction|memory|vrm/i.test(s.name)):matches;
 const values=preferred.length?preferred:kind==="gpu"?[]:matches;
 return values.reduce<Sensor|null>((best,s)=>!best||s.value>best.value?s:best,null);
}
export type DiskReading={
 index:number;name:string;serial?:string|null;size?:number|null;media?:string|null;bus?:string|null;
 health?:string|null;health_source?:string|null;smart?:boolean|null;smart_source?:string|null;
 critical_warning?:number|null;temperature?:number|null;temperature_source?:string|null;wear?:number|null;
 spare?:number|null;spare_threshold?:number|null;media_errors?:string|null;power_on_hours?:string|null;read_errors?:string|null;write_errors?:string|null;
 access_denied?:boolean;query_error?:boolean;identity_mismatch?:boolean;
};
export type DriveScan={native:DiskReading[];managed:DiskReading[]};
const serial=(v:string|null|undefined)=>(v||"").trim().toUpperCase();
export function mergeDriveRows(scan:DriveScan|null):DiskReading[]{
 if(!scan)return [];
 const map=new Map<number,DiskReading>();
 for(const d of scan.managed??[]){if(Number.isInteger(d.index)&&d.index>=0)map.set(d.index,{...d})}
 for(const d of scan.native??[]){
  if(!Number.isInteger(d.index)||d.index<0)continue;
  const m=map.get(d.index);
  if(!m){map.set(d.index,{...d});continue}
  if(serial(m.serial)&&serial(d.serial)&&serial(m.serial)!==serial(d.serial)){
   // A drive can be replaced while providers are querying. Never attach a
   // known different serial number's health data to the managed drive.
   map.set(d.index,{...d,identity_mismatch:true});continue;
  }
  const row={...m};
  for(const [k,v] of Object.entries(d))if(v!==null&&v!==undefined&&v!=="Unknown"&&k!=="name"){Object.assign(row,{[k]:v})}
  // Never discard a reported failure because another provider says no failure.
  if(m.smart===true){row.smart=true;row.smart_source=m.smart_source}
  if(!m.name)row.name=d.name;
  map.set(d.index,row);
 }
 return [...map.values()].sort((a,b)=>a.index-b.index);
}
export function driveStatus(d:DiskReading):{label:string;warning:boolean;source:string}{
 if(typeof d.critical_warning==="number"&&d.critical_warning>0)return {label:"SMART critical warning (0x"+d.critical_warning.toString(16)+")",warning:true,source:d.smart_source||"NVMe"};
 if(d.smart===true)return {label:"SMART predicts failure",warning:true,source:d.smart_source||"SMART"};
 if(d.health&&/unhealthy|warning|degraded/i.test(d.health))return {label:d.health,warning:true,source:d.health_source||"Windows"};
 if(typeof d.wear==="number"&&d.wear>=100)return {label:"Estimated endurance used ≥100%",warning:true,source:d.smart_source||"Drive reliability counters"};
 if(typeof d.critical_warning==="number"&&d.critical_warning===0)return {label:"No active SMART critical warning",warning:false,source:d.smart_source||"NVMe"};
 if(d.smart===false)return {label:"No SMART failure predicted",warning:false,source:d.smart_source||"SMART"};
 if(d.health&&/^healthy$/i.test(d.health))return {label:"Healthy (Windows status)",warning:false,source:d.health_source||"Windows"};
 return {label:d.access_denied?"Access restricted — try administrator check":"Health not reported by this drive/driver",warning:false,source:"No verified health reading"};
}
