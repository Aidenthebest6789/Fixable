import { logoUrl, $,invoke,esc,bytes,bar,pct,error,Page } from "./ui";
interface Drive{name:string;total:number;free:number;read_rate:number;write_rate:number}
interface Snapshot{cpu:number;memory_used:number;memory_total:number;rx:number;tx:number;disks:Drive[];os:string;fresh:boolean}
export const dashboard:Page={title:"Dashboard",icon:"▦",description:"Your PC at a glance",render(host){
  host.innerHTML=`<div class="stack"><section class="card hero"><div><div class="eyebrow">SYSTEM OVERVIEW</div><h2>Keep your PC running smoothly.</h2><p class="muted" id="os">Connecting to Windows…</p></div><img src="${logoUrl}" alt=""></section><div class="spread"><h2>Live performance</h2><span class="badge" id="monitor-status">Waiting for data</span></div><div class="grid" id="metrics"><div class="card empty">Reading CPU…</div><div class="card empty">Reading memory…</div><div class="card empty">Reading storage…</div><div class="card empty">Reading network…</div></div><section class="card"><h2>Health suggestions</h2><div id="suggestions" class="empty">Waiting for measurements.</div></section><p class="muted">Monitoring refreshes every 3 seconds and pauses when minimized or on another page.</p></div>`;
  let active=true,timer=0,busy=false,first=true;
  async function sample(){if(!active||busy)return;busy=true;try{
    if(document.hidden||await window.__TAURI__?.window.getCurrentWindow().isMinimized()){if(active)$("monitor-status").textContent="Paused";return}
    const s=await invoke<Snapshot>("dashboard");if(!active)return;
    const fresh=!first&&s.fresh;
    const ram=s.memory_total?s.memory_used/s.memory_total*100:0;
    $("os").textContent=s.os;
    $("monitor-status").textContent=!fresh?"Sampling":"Live · 3 sec";
    $("metrics").innerHTML=`<section class="card"><div class="spread"><h3>CPU usage</h3><span class="muted">Processor</span></div><div class="value">${!fresh?"Sampling…":Math.round(pct(s.cpu))+"%"}</div>${!fresh?"":bar(s.cpu)}<small>Current utilization</small></section>
      <section class="card"><h3>Memory</h3><div class="value">${Math.round(ram)}%</div>${bar(ram)}<small>${bytes(s.memory_used)} of ${bytes(s.memory_total)} used</small></section>
      <section class="card"><h3>Storage capacity</h3>${s.disks.length?s.disks.map(d=>`<div class="list-row"><div class="spread"><strong>${esc(d.name)}</strong><small>${bytes(d.free)} free</small></div>${bar(d.total?(d.total-d.free)/d.total*100:0)}<small>${bytes(d.total)} total${fresh?" · Read "+bytes(d.read_rate)+"/s · Write "+bytes(d.write_rate)+"/s":""}</small></div>`).join(""):"<p class='muted'>No volumes reported.</p>"}</section>
      <section class="card"><h3>Network activity</h3><div class="value">${!fresh?"Sampling…":bytes(s.rx)+"/s"}</div><small>Download</small><div class="value" style="font-size:25px">${!fresh?"—":bytes(s.tx)+"/s"}</div><small>Upload · aggregate interfaces</small></section>`;
    const suggestions:string[]=[];
    if(ram>=85)suggestions.push("Memory usage is high. Review running apps before closing anything.");
    if(fresh&&s.cpu>=85)suggestions.push("CPU usage is high at this moment. Review resource-intensive processes if it persists.");
    for(const d of s.disks)if(d.total&&d.free/d.total<.1)suggestions.push(`${d.name} has less than 10% free space. Review cleanup and large files.`);
    $("suggestions").className="stack";$("suggestions").innerHTML=suggestions.length?suggestions.map(x=>`<div class="notice">${esc(x)}</div>`).join(""):"<p class='muted'>No resource-pressure suggestions from the current measurements. This is not a full hardware or malware check.</p>";
    first=false;
  }catch(e){if(active)$("monitor-status").textContent=error(e)}finally{busy=false;if(active)timer=window.setTimeout(sample,3000)}}
  void sample();return()=>{active=false;clearTimeout(timer)}
}};
