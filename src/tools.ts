import { $,invoke,esc,error,toast,confirmAction,record,Page } from "./ui";
type Tool={id:string;name:string;command:string;description:string;changes?:boolean;input?:string;placeholder?:string;defaultValue?:string};
const groups:{title:string;tools:Tool[]}[]=[
 {title:"System File Checker",tools:[
  {id:"sfc_scan",name:"Scan and repair Windows files",command:"sfc /scannow",description:"Verify protected system files and repair issues when possible.",changes:true},
  {id:"sfc_verify",name:"Verify Windows files",command:"sfc /verifyonly",description:"Check protected system files without repair."},
  {id:"sfc_file_scan",name:"Repair a specific system file",command:"sfc /scanfile=<path>",description:"Check and repair one existing Windows file.",changes:true,input:"Windows system file path",placeholder:"C:\\Windows\\System32\\kernel32.dll"},
  {id:"sfc_file_verify",name:"Verify a specific system file",command:"sfc /verifyfile=<path>",description:"Check one file, without repair.",input:"Windows system file path",placeholder:"C:\\Windows\\System32\\kernel32.dll"},
  {id:"sfc_results",name:"Extract SFC report",command:'findstr /c:"[SR]" %windir%\\Logs\\CBS\\CBS.log',description:"Capture matching CBS log lines; export to Desktop\\sfc_results.txt after review."}
 ]},
 {title:"Windows image (DISM)",tools:[
  {id:"dism_check",name:"Quick image health check",command:"DISM /Online /Cleanup-Image /CheckHealth",description:"Check whether corruption has already been detected."},
  {id:"dism_scan",name:"Deep image scan",command:"DISM /Online /Cleanup-Image /ScanHealth",description:"Analyze the Windows component store."},
  {id:"dism_restore",name:"Repair Windows image",command:"DISM /Online /Cleanup-Image /RestoreHealth",description:"Repair the image with configured sources, possibly Windows Update.",changes:true},
  {id:"dism_source",name:"Repair using a local source",command:"DISM /Online /Cleanup-Image /RestoreHealth /Source:<path> /LimitAccess",description:"Use a trusted matching mounted Windows image or local SxS folder; do not contact Windows Update.",changes:true,input:"Mounted Windows / sources\\sxs directory",placeholder:"C:\\mount\\windows"},
  {id:"dism_analyze",name:"Analyze component store size",command:"DISM /Online /Cleanup-Image /AnalyzeComponentStore",description:"Review component-store disk usage; does not remove files."},
  {id:"dism_drivers",name:"List third-party drivers",command:"DISM /Online /Get-Drivers /Format:Table",description:"Inspect installed driver packages."}
 ]},
 {title:"Disk checks and recovery",tools:[
  {id:"disk_scan",name:"Online NTFS scan",command:"chkdsk <drive> /scan",description:"Run an online NTFS file-system scan.",input:"Drive letter",defaultValue:"C:"},
  {id:"disk_check",name:"Read-only disk check",command:"chkdsk <drive>",description:"Report file-system status without a requested repair.",input:"Drive letter",defaultValue:"C:"},
  {id:"disk_repair",name:"Repair disk errors and check sectors",command:"chkdsk <drive> /f /r",description:"May take hours. Fixable refuses automatic dismount or restart scheduling; locked disks need a separate recovery step. Back up important data first.",changes:true,input:"Drive letter",defaultValue:"C:"},
  {id:"recovery_info",name:"Windows Recovery status",command:"reagentc /info",description:"Show WinRE configuration and status."},
  {id:"recovery_enable",name:"Enable Windows Recovery",command:"reagentc /enable",description:"Attempt to enable WinRE using the existing recovery image.",changes:true}
 ]},
 {title:"Network, drivers and power",tools:[
  {id:"dns_flush",name:"Flush DNS cache",command:"ipconfig /flushdns",description:"Clear the Windows DNS resolver cache.",changes:true},
  {id:"network_info",name:"Network configuration",command:"ipconfig /all",description:"Display local adapter configuration. Output may include IP and MAC addresses."},
  {id:"network_routes",name:"Network routes",command:"route print",description:"Show the current routing table."},
  {id:"power_sleep",name:"Available sleep states",command:"powercfg /a",description:"List supported power-saving states."},
  {id:"power_requests",name:"Power requests",command:"powercfg /requests",description:"Show programs or drivers preventing sleep."},
  {id:"driver_query",name:"Driver inventory",command:"driverquery /fo table",description:"List installed device drivers."}
 ]}
];
type Repair={running:boolean;id:string;command:string;stdout:string|null;stderr:string|null;exit:number|null;error:string|null;revision:number;elapsed:number};
export const toolsPage:Page={title:"System repair",icon:"✚",description:"Windows diagnostics and trusted repair commands",render(host){
 host.innerHTML=`<div class="stack"><section class="card stack"><div class="spread"><h2>Integrated command output</h2><span id="repair-status" class="badge" role="status">Ready</span></div><p id="command-line" class="command muted">Choose a command below.</p><pre id="out" class="output" tabindex="0">No command has been run.</pre><div class="row"><button id="copy-output">Copy output</button><button id="export-sfc" disabled>Export SFC results</button><small>Commands run without a separate console; repair operations are not force-cancelled.</small></div></section>
 <section class="card stack"><h2>Windows shortcuts</h2><div class="row">${[["update","Windows Update"],["security","Windows Security"],["network","Network status"],["troubleshoot","Troubleshooting"],["storage","Storage settings"],["recovery","Recovery"]].map(([id,name])=>`<button data-shortcut="${id}">${name}</button>`).join("")}</div></section>
 ${groups.map(g=>`<section class="card stack"><h2>${esc(g.title)}</h2>${g.tools.map(t=>`<div class="list-row stack"><div class="spread"><div class="grow"><h3>${esc(t.name)}</h3><div class="command muted">${esc(t.command)}</div><p class="muted">${esc(t.description)}</p></div><button class="run-tool ${t.changes?"":"primary"}" data-tool="${t.id}">${t.changes?"Review & run":"Run"}</button></div>${t.input?`<label class="field">${esc(t.input)}<input id="arg-${t.id}" placeholder="${esc(t.placeholder||"")}" value="${esc(t.defaultValue||"")}"></label>`:""}</div>`).join("")}</section>`).join("")}
 <section class="card stack"><h2>Offline boot repair (WinRE)</h2><p class="notice">These commands belong in Windows Recovery Environment, not an elevated normal desktop. They can change boot records or boot configuration, and are not automatically executed by Fixable.</p><div class="stack">${[["bootrec /fixmbr","Repair legacy MBR boot code."],["bootrec /fixboot","Write a new boot sector where appropriate."],["bootrec /scanos","Find Windows installations not in the BCD."],["bootrec /rebuildbcd","Rebuild boot configuration entries."]].map(([c,d])=>`<div><div class="command">${esc(c)}</div><small>${esc(d)}</small></div>`).join("")}</div><p class="muted">Use Windows Startup Repair first. Recovery commands depend on BIOS/UEFI configuration; prepare your backup and BitLocker recovery key before repairing startup.</p><div><button data-shortcut="recovery">Open Recovery settings</button></div></section></div>`;
 let active=true,timer=0,revision:number|undefined,stdout="",stderr="",lastId="",wasRunning=false,busy=false;
 const controls=(running:boolean)=>{for(const b of host.querySelectorAll<HTMLButtonElement>(".run-tool"))b.disabled=running;$<HTMLButtonElement>("export-sfc").disabled=running||lastId!=="sfc_results"};
 async function poll(){if(!active||busy)return;busy=true;try{const r=await invoke<Repair>("repair_status",{revision:revision??null});if(!active)return;revision=r.revision;lastId=r.id;if(r.stdout!==null)stdout=r.stdout;if(r.stderr!==null)stderr=r.stderr;
  if(r.command)$("command-line").textContent=r.command;
  if(r.id){const out=$("out");const text=stdout+(stderr?"\n\n[stderr]\n"+stderr:"")+(r.error?"\n\n[Fixable] "+r.error:"");if(out.textContent!==text){const bottom=out.scrollHeight-out.scrollTop-out.clientHeight<35;out.textContent=text||"Waiting for command output…";if(bottom)out.scrollTop=out.scrollHeight}$("repair-status").textContent=r.running?`Running · ${r.elapsed}s`:r.error?"Command error":`Finished · exit ${r.exit??"unknown"}`}
  if(!r.running&&r.id&&sessionStorage.getItem("fixable-last-repair")!==String(r.revision)){record("System repair",r.command+" · "+(r.error||"exit "+String(r.exit)));sessionStorage.setItem("fixable-last-repair",String(r.revision));if(wasRunning)toast("Command finished. Review its actual output.");}
  wasRunning=r.running;controls(r.running);if(r.running)timer=window.setTimeout(poll,900);
 }catch(e){if(active){$("repair-status").textContent=error(e);controls(false)}}finally{busy=false}}
 for(const b of host.querySelectorAll<HTMLButtonElement>("[data-shortcut]"))b.onclick=()=>void invoke("open_tool",{id:b.dataset.shortcut}).catch(e=>toast(error(e)));
 for(const b of host.querySelectorAll<HTMLButtonElement>(".run-tool"))b.onclick=async()=>{const t=groups.flatMap(g=>g.tools).find(x=>x.id===b.dataset.tool)!;const input=t.input?$<HTMLInputElement>("arg-"+t.id).value:"";if(t.input&&!input.trim()){toast("Enter the requested path or drive letter.");return}
  if(t.changes&&!await confirmAction("Run Windows maintenance?",`${t.command.replace("<path>",input).replace("<drive>",input)}\n\n${t.description}\nDo not interrupt repair commands or power off while running.`))return;
  controls(true);try{await invoke("repair_start",{id:t.id,input,confirmed:!!t.changes});record("System repair started",t.name);revision=undefined;stdout="";stderr="";wasRunning=true;$("out").textContent="Starting…";clearTimeout(timer);void poll()}catch(e){toast(error(e));controls(false);void poll()}
 };
 $("copy-output").onclick=async()=>{try{await navigator.clipboard.writeText($("command-line").textContent+"\n\n"+$("out").textContent);toast("Output copied")}catch(e){toast("Copy not available. Select the output and press Ctrl+C.")}};
 $("export-sfc").onclick=async()=>{if(!await confirmAction("Save SFC report?","Create sfc_results.txt on your Desktop. An existing file is never overwritten."))return;try{const path=await invoke<string>("export_sfc_results",{confirmed:true});toast("Saved: "+path);record("SFC report","Exported to Desktop")}catch(e){toast(error(e))}};
 void poll();return()=>{active=false;clearTimeout(timer)}
}};
