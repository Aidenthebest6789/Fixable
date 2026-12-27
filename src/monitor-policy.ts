// Pure monitoring rules can be tested without WebView or Windows.
export class ConnectivityTracker {
  private misses=0;private previous=0;
  offline=false;
  update(hint:string,now:number){
    if(hint==="offline"){this.misses=now-this.previous<9000?this.misses+1:1}
    else{this.misses=0;this.offline=false}
    this.previous=now;
    if(this.misses>=3)this.offline=true;
    return this.offline;
  }
}
export function linkUtilization(interfaces:{name:string;rx:number;tx:number}[],adapters:{name:string;description:string;rx_speed:number;tx_speed:number}[]):number|null{
  if(!interfaces.length||!adapters.length)return null;
  let max=0,matched=0;
  for(const n of interfaces){
    const a=adapters.find(x=>[x.name,x.description].some(v=>v?.toLowerCase()===n.name.toLowerCase()));
    if(!a){if(n.rx+n.tx>0)return null;continue}
    if(!Number.isFinite(a.rx_speed)||!Number.isFinite(a.tx_speed)||a.rx_speed<=0||a.tx_speed<=0)return null;
    matched++;max=Math.max(max,n.rx*8/a.rx_speed*100,n.tx*8/a.tx_speed*100);
  }
  return matched&&Number.isFinite(max)?Math.min(100,Math.max(0,max)):null;
}
export function appendHistory<T extends {time:number}>(points:T[],point:T){
  points.push(point);
  while(points.length>900||points[0]?.time<point.time-15*60*1000)points.shift();
}
export function sustained(since:Map<string,number>,key:string,value:number|null,threshold:number,now:number):boolean{
  if(value===null||!Number.isFinite(value)||value<threshold){since.delete(key);return false;}
  const start=since.get(key)??now;since.set(key,start);return now-start>=30_000;
}
