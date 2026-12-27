// Optional driver telemetry and already-running hardware monitor. No bundled
// DLLs, driver installation, elevation, control/interface writes or network proxy.
use serde_json::{json,Value};
use std::{ffi::c_void,io::Read,os::windows::ffi::OsStrExt,path::PathBuf,ptr,time::Duration};

#[link(name="kernel32")]
extern "system" {
    fn LoadLibraryExW(name:*const u16,file:*mut c_void,flags:u32)->*mut c_void;
    fn GetProcAddress(module:*mut c_void,name:*const u8)->*mut c_void;
    fn FreeLibrary(module:*mut c_void)->i32;
}

struct Module(*mut c_void);
impl Drop for Module {fn drop(&mut self){unsafe{FreeLibrary(self.0);}}}
impl Module {
    fn load(path:PathBuf)->Option<Self>{
        if !path.is_absolute()||!path.is_file(){return None;}
        let name:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
        // Restrict dependencies to the DLL's protected directory and System32.
        let dll=unsafe{LoadLibraryExW(name.as_ptr(),ptr::null_mut(),0x00000100|0x00000800)};
        if dll.is_null(){None}else{Some(Self(dll))}
    }
    fn symbol(&self,name:&[u8])->Option<*mut c_void>{
        let p=unsafe{GetProcAddress(self.0,name.as_ptr())};
        if p.is_null(){None}else{Some(p)}
    }
}
fn nvml_module()->Option<Module>{
    if let Ok(dir)=crate::windows::system_dir(){
        if let Some(m)=Module::load(dir.join("nvml.dll")){return Some(m);}
    }
    // Legacy NVIDIA driver installations. Use the machine registry, not PATH
    // or a caller-supplied ProgramFiles environment variable.
    use winreg::{enums::{HKEY_LOCAL_MACHINE,KEY_READ,KEY_WOW64_64KEY},RegKey};
    let root=RegKey::predef(HKEY_LOCAL_MACHINE);
    let key=root.open_subkey_with_flags(r"SOFTWARE\Microsoft\Windows\CurrentVersion",KEY_READ|KEY_WOW64_64KEY).ok()?;
    let dir:String=key.get_value("ProgramFilesDir").ok()?;
    Module::load(PathBuf::from(dir).join(r"NVIDIA Corporation\NVSMI\nvml.dll"))
}
type NvInit=unsafe extern "C" fn()->i32;
type NvCount=unsafe extern "C" fn(*mut u32)->i32;
type NvHandle=unsafe extern "C" fn(u32,*mut *mut c_void)->i32;
type NvTemp=unsafe extern "C" fn(*mut c_void,u32,*mut u32)->i32;
struct NvSession(NvInit);
impl Drop for NvSession {fn drop(&mut self){unsafe{(self.0)();}}}

pub(super) fn nvidia()->(Vec<Value>,&'static str){
    let Some(m)=nvml_module() else{return (vec![],"driver API not exposed");};
    // Symbols have the published NVIDIA NVML C ABI. All are resolved before
    // initialization; shutdown runs before the library is unloaded.
    macro_rules! get {($name:literal,$ty:ty)=>{{
        let Some(p)=m.symbol(concat!($name,"\0").as_bytes()) else{return (vec![],"driver API unavailable");};
        unsafe{std::mem::transmute::<*mut c_void,$ty>(p)}
    }};}
    let init=get!("nvmlInit_v2",NvInit);
    let shutdown=get!("nvmlShutdown",NvInit);
    let count=get!("nvmlDeviceGetCount_v2",NvCount);
    let handle=get!("nvmlDeviceGetHandleByIndex_v2",NvHandle);
    let temp=get!("nvmlDeviceGetTemperature",NvTemp);
    if unsafe{init()}!=0{return (vec![],"driver initialization failed");}
    let _session=NvSession(shutdown);
    let mut n=0;
    if unsafe{count(&mut n)}!=0{return (vec![],"device enumeration failed");}
    let mut rows=Vec::new();
    for i in 0..n.min(32){
        let mut device=ptr::null_mut();let mut value=0;
        if unsafe{handle(i,&mut device)}==0 && !device.is_null() &&
            unsafe{temp(device,0,&mut value)}==0 && (1..150).contains(&value) {
            rows.push(json!({"name":format!("GPU {} core",i),"identifier":format!("/gpu/nvidia/{}",i),"value":value,"source":"NVIDIA NVML"}));
        }
    }
    let status=if rows.is_empty(){"no temperature readings"}else{"reading"};
    (rows,status)
}

fn formatted_celsius(v:&Value)->Option<f64>{
    let c=if let Some(n)=v.as_f64(){n}else{
        let s=v.as_str()?.trim();
        if let Some(n)=s.strip_suffix("°C"){n.trim().replace(',',".").parse::<f64>().ok()?}
        else if let Some(n)=s.strip_suffix("°F"){(n.trim().replace(',',".").parse::<f64>().ok()?-32.0)*5.0/9.0}
        else{return None;}
    };
    (c.is_finite()&&c>0.0&&c<150.0).then_some(c)
}
fn read_tree(root:&Value)->Vec<Value>{
    // Limit decoding work and accept only the documented temperature leaf
    // schema: never infer a sensor from a label such as "CPU" alone.
    let mut pending=vec![root];let mut rows=Vec::new();let mut visited=0;
    while let Some(node)=pending.pop(){
        visited+=1;if visited>4096||rows.len()>=128{break;}
        if node.get("Type").and_then(Value::as_str)==Some("Temperature"){
            let id=node.get("SensorId").and_then(Value::as_str).unwrap_or("");
            let name=node.get("Text").and_then(Value::as_str).unwrap_or("");
            if id.starts_with('/')&&id.contains("/temperature/")&&id.len()<=240&&name.len()<=200&&!name.is_empty(){
                let reading=node.get("RawValue").and_then(formatted_celsius).or_else(||node.get("Value").and_then(formatted_celsius));
                if let Some(c)=reading{rows.push(json!({"name":name,"identifier":id,"value":c,"source":"LibreHardwareMonitor local API"}));}
            }
        }
        if let Some(children)=node.get("Children").and_then(Value::as_array){
            pending.extend(children.iter().take(512));
        }
    }
    rows
}
pub(super) fn local_monitor()->(Vec<Value>,&'static str){
    // Only if LHM is already running and a CPU or GPU reading is unavailable.
    // The optional server must already be enabled by the user. No remote
    // host, proxy, redirect, credentials, command endpoint or POST is used.
    let Ok(client)=reqwest::blocking::Client::builder()
        .no_proxy().redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2)).build() else{return (vec![],"local API unavailable");};
    let Ok(response)=client.get("http://127.0.0.1:8085/data.json").send() else{return (vec![],"local API not available");};
    if !response.status().is_success(){return (vec![],"local API not available");}
    const LIMIT:u64=1024*1024;
    let mut bytes=Vec::new();
    if response.take(LIMIT+1).read_to_end(&mut bytes).is_err()||bytes.len() as u64>LIMIT{return (vec![],"local API response rejected");}
    let Ok(root)=serde_json::from_slice::<Value>(&bytes) else{return (vec![],"local API response rejected");};
    let rows=read_tree(&root);
    let status=if rows.is_empty(){"no temperature readings"}else{"reading"};
    (rows,status)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn local_monitor_accepts_only_real_temperature_leaves(){
        let root=json!({"Children":[
            {"Type":"Temperature","SensorId":"/amdcpu/0/temperature/2","Text":"Core (Tctl/Tdie)","RawValue":"46,9 °C"},
            {"Type":"Temperature","SensorId":"/nvidiagpu/0/temperature/0","Text":"GPU Core","Value":"122 °F"},
            {"Type":"Load","SensorId":"/intelcpu/0/load/0","Text":"CPU","Value":"99 °C"},
            {"Type":"Temperature","SensorId":"/intelcpu/0/temperature/3","Text":"CPU Core","Value":"—"},
            {"Type":"Temperature","SensorId":"/intelcpu/0/temperature/4","Text":"CPU Core","Value":"200 °C"}
        ]});
        let rows=read_tree(&root);assert_eq!(rows.len(),2);
        assert_eq!(rows[0]["value"],50.0);
        assert_eq!(rows[1]["value"],46.9);
    }
}
