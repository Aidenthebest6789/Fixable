// Elevate only the real app entry point, not the Cargo test harness.
// No compatibility shims, service, scheduled task, password storage, or UAC bypass.
use std::{
    ffi::{c_void, OsStr},
    io,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStrExt,
    ptr::null_mut,
};

type Handle = *mut c_void;
const TOKEN_QUERY: u32 = 0x0008;
const TOKEN_ELEVATION_CLASS: i32 = 20;
const ERROR_CANCELLED: i32 = 1223;
const SEE_MASK_NOASYNC: u32 = 0x0000_0100;
const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;
const SW_SHOWNORMAL: i32 = 1;
const COINIT_APARTMENTTHREADED: u32 = 0x2;
const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
const RETRY_MARKER: &str = "--fixable-internal-elevation";

pub enum Launch {
    Ready,
    Relaunched,
    Cancelled,
}

// ABI of SHELLEXECUTEINFOW (shellapi.h), with the hIcon/hMonitor union
// represented by one pointer. The struct is zero-initialized before use.
#[repr(C)]
struct ShellExecuteInfoW {
    cb_size: u32,
    mask: u32,
    hwnd: Handle,
    verb: *const u16,
    file: *const u16,
    parameters: *const u16,
    directory: *const u16,
    show: i32,
    instance: Handle,
    id_list: Handle,
    class: *const u16,
    class_key: Handle,
    hot_key: u32,
    icon_or_monitor: Handle,
    process: Handle,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    fn GetTokenInformation(
        token: Handle,
        information_class: i32,
        information: *mut c_void,
        information_length: u32,
        return_length: *mut u32,
    ) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    fn CoUninitialize();
}

fn is_elevated() -> io::Result<bool> {
    let mut token: Handle = null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }

    // TOKEN_ELEVATION contains exactly one DWORD (TokenIsElevated).
    let mut elevated = 0u32;
    let mut returned = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TOKEN_ELEVATION_CLASS,
            (&mut elevated as *mut u32).cast(),
            size_of::<u32>() as u32,
            &mut returned,
        )
    };
    let error = if ok == 0 {
        Some(io::Error::last_os_error())
    } else {
        None
    };
    unsafe { CloseHandle(token) };
    if let Some(error) = error {
        return Err(error);
    }
    if returned != size_of::<u32>() as u32 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Windows returned an invalid elevation status.",
        ));
    }
    Ok(elevated != 0)
}

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}

// ShellExecute takes a Windows command-line string rather than an argv array.
// Quote each argument using the Windows escaping rules, including trailing
// backslashes. Never pass command arguments through cmd.exe or PowerShell.
fn append_quoted(output: &mut Vec<u16>, arg: &OsStr) {
    const BACKSLASH: u16 = b'\\' as u16;
    const QUOTE: u16 = b'"' as u16;
    if !output.is_empty() {
        output.push(b' ' as u16);
    }
    output.push(QUOTE);
    let mut slashes = 0;
    for c in arg.encode_wide() {
        if c == BACKSLASH {
            slashes += 1;
            continue;
        }
        if c == QUOTE {
            output.extend(std::iter::repeat(BACKSLASH).take(slashes * 2 + 1));
        } else {
            output.extend(std::iter::repeat(BACKSLASH).take(slashes));
        }
        slashes = 0;
        output.push(c);
    }
    output.extend(std::iter::repeat(BACKSLASH).take(slashes * 2));
    output.push(QUOTE);
}

pub fn ensure_admin() -> io::Result<Launch> {
    if is_elevated()? {
        return Ok(Launch::Ready);
    }
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    // This marker is NOT an authorization token. It only prevents a second
    // UAC request if Windows unexpectedly started the child unelevated.
    if args.iter().any(|arg| arg.as_os_str() == OsStr::new(RETRY_MARKER)) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Windows did not grant administrator access.",
        ));
    }

    let exe = std::env::current_exe()?;
    let file = wide(exe.as_os_str());
    let dir = exe.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "Fixable installation folder unavailable")
    })?;
    let directory = wide(dir.as_os_str());
    let verb = wide(OsStr::new("runas"));
    let mut params = Vec::new();
    for arg in &args {
        append_quoted(&mut params, arg.as_os_str());
    }
    append_quoted(&mut params, OsStr::new(RETRY_MARKER));
    params.push(0);

    // This short-lived, unelevated launcher uses normal Windows UAC. It
    // never runs the main app or any system command itself.
    let hr = unsafe {
        CoInitializeEx(
            null_mut(),
            COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
        )
    };
    if hr < 0 {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            format!("Windows Shell initialization failed (HRESULT 0x{:08X}).", hr as u32),
        ));
    }
    // SAFETY: C-layout struct contains only integers and raw pointers. Its
    // strings remain alive for the entire synchronous ShellExecuteExW call.
    let mut info: ShellExecuteInfoW = unsafe { zeroed() };
    info.cb_size = size_of::<ShellExecuteInfoW>() as u32;
    info.mask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    info.verb = verb.as_ptr();
    info.file = file.as_ptr();
    info.parameters = params.as_ptr();
    info.directory = directory.as_ptr();
    info.show = SW_SHOWNORMAL;

    let ok = unsafe { ShellExecuteExW(&mut info) };
    let error = if ok == 0 {
        Some(io::Error::last_os_error())
    } else {
        None
    };
    unsafe { CoUninitialize() };

    match error {
        None => Ok(Launch::Relaunched),
        Some(error) if error.raw_os_error() == Some(ERROR_CANCELLED) => Ok(Launch::Cancelled),
        Some(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_windows_arguments_without_shell_interpretation() {
        let mut args = Vec::new();
        for arg in [r"C:\Program Files\Fixable\", "", r#"a"b"#, "name & whoami"] {
            append_quoted(&mut args, OsStr::new(arg));
        }
        let actual = String::from_utf16(&args).unwrap();
        assert_eq!(actual, r#""C:\Program Files\Fixable\\" "" "a\"b" "name & whoami""#);
    }

    #[test]
    fn shared_manifest_does_not_elevate_test_executables() {
        let manifest = include_str!("../manifest.xml");
        assert!(manifest.contains(r#"requestedExecutionLevel level="asInvoker""#));
        assert!(!manifest.contains(r#"level="requireAdministrator""#));
    }

    #[test]
    fn shell_execute_struct_matches_windows_x64_abi() {
        // Fixable's installer targets x86_64-pc-windows-msvc.
        #[cfg(target_pointer_width = "64")]
        assert_eq!(size_of::<ShellExecuteInfoW>(), 112);
        #[cfg(target_pointer_width = "32")]
        assert_eq!(size_of::<ShellExecuteInfoW>(), 60);
    }
}
