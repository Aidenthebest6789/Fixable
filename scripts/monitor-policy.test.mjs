import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import ts from "typescript";
const source=readFileSync(new URL("../src/monitor-policy.ts",import.meta.url),"utf8");
const {outputText}=ts.transpileModule(source,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022}});
const {ConnectivityTracker,linkUtilization,appendHistory,sustained}=await import("data:text/javascript;base64,"+Buffer.from(outputText).toString("base64"));
test("only sustained explicit offline hints lock navigation",()=>{
 const c=new ConnectivityTracker();
 assert.equal(c.update("offline",1000),false);
 assert.equal(c.update("offline",4000),false);
 assert.equal(c.update("local",7000),false);
 assert.equal(c.update("offline",10000),false);
 assert.equal(c.update("offline",13000),false);
 assert.equal(c.update("offline",16000),true);
 assert.equal(c.update("online",19000),false);
 assert.equal(c.update("limited",22000),false);
 assert.equal(c.update("unknown",25000),false);
});
test("a gap or resume cannot turn an old offline hint into a lock",()=>{
 const c=new ConnectivityTracker();c.update("offline",1000);c.update("offline",4000);
 assert.equal(c.update("offline",20000),false);
});
test("network percent uses only matched physical interface link rates",()=>{
 const adapters=[{name:"Wi-Fi",description:"Intel",rx_speed:100000000,tx_speed:100000000}];
 assert.equal(linkUtilization([{name:"wi-fi",rx:6250000,tx:1250000}],adapters),50);
 assert.equal(linkUtilization([{name:"Other",rx:10,tx:10}],adapters),null);
 assert.equal(linkUtilization([{name:"Wi-Fi",rx:10,tx:10},{name:"VPN",rx:10,tx:10}],adapters),null);
 assert.equal(linkUtilization([{name:"Wi-Fi",rx:0,tx:0}],adapters),0);
});
test("history remains bounded and alerts require sustained measurements",()=>{
 const points=[];for(let i=0;i<2000;i++)appendHistory(points,{time:i*1000});
 assert.equal(points.length,900);
 assert.equal(points[0].time,1100000);
 const m=new Map();assert.equal(sustained(m,"cpu",95,90,0),false);
 assert.equal(sustained(m,"cpu",95,90,29000),false);
 assert.equal(sustained(m,"cpu",95,90,30000),true);
 assert.equal(sustained(m,"cpu",null,90,33000),false);
 assert.equal(sustained(m,"cpu",95,90,35000),false);
});

const healthSource=readFileSync(new URL("../src/health-policy.ts",import.meta.url),"utf8");
const healthOut=ts.transpileModule(healthSource,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022}}).outputText;
const {hottest,sensorKind,driveStatus,mergeDriveRows}=await import("data:text/javascript;base64,"+Buffer.from(healthOut).toString("base64"));
test("ACPI zones are not CPU die sensors; GPU hotspot is not core temperature",()=>{
 const sensors=[
 {name:"CPU Package",identifier:"/intelcpu/0/temperature/0",value:56,source:"LibreHardwareMonitor"},
 {name:"CPU Thermal Zone",identifier:"acpi-zone",value:94,source:"Windows"},
 {name:"GPU main sensor",identifier:"/gpu/wddm/000",value:49,source:"Windows graphics driver"},
 {name:"GPU Hot Spot",identifier:"/gpu-amd/0/temperature/1",value:90,source:"LibreHardwareMonitor"}
 ];
 assert.equal(sensorKind(sensors[1]),"zone");
 assert.equal(hottest(sensors,"cpu").value,56);
 assert.equal(hottest(sensors,"gpu").value,49);
 assert.equal(hottest([sensors[1]],"cpu"),null);
 assert.equal(hottest([sensors[3]],"gpu"),null);
});
test("SMART status is evidence, not a fabricated health percentage",()=>{
 assert.equal(driveStatus({index:0,name:"SSD",health:"Healthy"}).label,"Healthy (Windows status)");
 assert.equal(driveStatus({index:0,name:"SSD",critical_warning:0}).label,"No active SMART critical warning");
 assert.equal(driveStatus({index:0,name:"SSD",critical_warning:4}).warning,true);
 assert.equal(driveStatus({index:0,name:"SSD",critical_warning:0,health:"Warning"}).warning,true);
 assert.equal(driveStatus({index:0,name:"SSD",wear:100}).warning,true);
 assert.match(driveStatus({index:0,name:"SSD"}).label,/not reported/);
});
test("matches disk number and rejects mismatched serials, preserving warnings",()=>{
 let [d]=mergeDriveRows({managed:[{index:0,name:"Disk",serial:"A",smart:true}],native:[{index:0,name:"NVMe",serial:"A",smart:false,temperature:39,wear:0}]});
 assert.equal(d.smart,true);assert.equal(d.temperature,39);assert.equal(d.wear,0);
 [d]=mergeDriveRows({managed:[{index:0,name:"Disk",serial:"A",health:"Healthy"}],native:[{index:0,name:"Other",serial:"B",critical_warning:4}]});
 assert.equal(d.identity_mismatch,true);assert.equal(d.health,undefined);assert.equal(driveStatus(d).warning,true);
});
