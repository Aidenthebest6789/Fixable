import { invoke, bytes } from "./ui";
import { applyTheme } from "./settings";
import type { Fast,IO,Extra } from "./monitor";
export function startOverlay(){
 document.documentElement.classList.add("overlay-mode");applyTheme();
 document.body.innerHTML='<div class="mini-overlay"><div class="spread"><strong>Fixable · Performance</strong><button id="close-overlay" title="Close overlay">×</button></div><div id="overlay-metrics" class="overlay-metrics"><span>Sampling…</span></div></div>';
 document.querySelector<HTMLButtonElement>("#close-overlay")!.onclick=()=>void invoke("set_overlay",{enabled:false}).catch(()=>{});
 let busy=false;async function read(){
 if(busy)return;busy=true;
 try{const [f,io,e]=await Promise.all([invoke<Fast|null>("dashboard",{reset:false}),invoke<IO|null>("dashboard_io"),invoke<Extra>("performance_extra")]);
 const ram=f?.memory&&f.memory.total?f.memory.used/f.memory.total*100:null;
 const vals=[["CPU",f?.cpu],["RAM",ram],["GPU",e.gpu],["Disk",e.disk]] as const;
 const target=document.getElementById("overlay-metrics")!;
 target.innerHTML=vals.map(([label,v])=>'<span><small>'+label+'</small><strong>'+(v==null?"—":Math.round(v)+"%")+'</strong></span>').join("")+'<span><small>Network ↓ / ↑</small><strong>'+(io?.io_fresh?bytes(io.rx)+"/s · "+bytes(io.tx)+"/s":"—")+'</strong></span>';
 }catch{}finally{busy=false;window.setTimeout(read,1000)}
 }void read();
}
