#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;


/// Single-instance guard built on a named Windows mutex.
mod single_instance {
    use std::{ffi::c_void, fmt, io, ptr, ptr::NonNull};

    /// Must match `AppMutexName` in `installer\Fixable.iss`.
    const MUTEX_NAME: &str = "Global\\Fixable-Application-82BD7EA3-A1C8-4D6A-8816-39F2FCB20DCE";

    const ERROR_ACCESS_DENIED: u32 = 5;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const MB_ICONWARNING: u32 = 0x30;
    const MB_SETFOREGROUND: u32 = 0x0001_0000;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            attributes: *const c_void,
            initial_owner: i32,
            name: *const u16,
        ) -> *mut c_void;
        fn GetLastError() -> u32;
        fn SetLastError(error: u32);
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            window: *mut c_void,
            text: *const u16,
            caption: *const u16,
            kind: u32,
        ) -> i32;
    }

    /// Holds the mutex handle for as long as the app runs.
    #[must_use = "dropping the guard releases the single-instance lock"]
    pub struct Guard(NonNull<c_void>);

    impl Drop for Guard {
        fn drop(&mut self) {
            // SAFETY: the handle came from CreateMutexW and is closed only here.
            unsafe {
                CloseHandle(self.0.as_ptr());
            }
        }
    }

    pub enum Error {
        AlreadyRunning,
        Os(u32),
    }

    impl fmt::Display for Error {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Self::AlreadyRunning => f.write_str(
                    "Fixable is already running. Close the existing instance before opening another.",
                ),
                Self::Os(code) => write!(
                    f,
                    "Fixable could not start.\n\n{}",
                    io::Error::from_raw_os_error(*code as i32)
                ),
            }
        }
    }

    pub fn acquire() -> Result<Guard, Error> {
        let name = wide(MUTEX_NAME);

        // SAFETY: `name` is NUL-terminated and outlives the call. The last error
        // is read immediately, before any other API call can overwrite it.
        let (handle, code) = unsafe {
            SetLastError(0);
            let handle = CreateMutexW(ptr::null(), 0, name.as_ptr());
            (handle, GetLastError())
        };

        match NonNull::new(handle).map(Guard) {
            // Dropping the guard here closes the duplicate handle.
            Some(_) if code == ERROR_ALREADY_EXISTS => Err(Error::AlreadyRunning),
            Some(guard) => Ok(guard),
            // The mutex exists but belongs to an account we cannot open it from.
            None if code == ERROR_ACCESS_DENIED => Err(Error::AlreadyRunning),
            None => Err(Error::Os(code)),
        }
    }

    pub fn show_error(error: &impl fmt::Display) {
        let text = wide(&error.to_string());
        let caption = wide("Fixable");

        // SAFETY: both strings are NUL-terminated and outlive the call.
        unsafe {
            MessageBoxW(
                ptr::null_mut(),
                text.as_ptr(),
                caption.as_ptr(),
                MB_ICONWARNING | MB_SETFOREGROUND,
            );
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
}

fn main() -> ExitCode {
    // Normal UI never requests elevation. Only fixed headless helpers may run elevated.
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len()==1 && args[0]=="--fixable-disk-probe" {
        return if fixable_lib::run_disk_probe().is_ok(){ExitCode::SUCCESS}else{ExitCode::FAILURE};
    }
    if matches!(args.first().and_then(|a|a.to_str()),Some("--fixable-repair-helper"|"--fixable-update-helper"|"--fixable-drive-health-helper")) {
        return match fixable_lib::run_helper(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                // Repair errors normally travel through its pipe; startup/update errors remain visible.
                single_instance::show_error(&error);
                ExitCode::FAILURE
            }
        };
    }
    match fixable_lib::ui_is_elevated() {
        Ok(false)=>{},
        Ok(true)=>{single_instance::show_error(&"Open Fixable normally from Start (not Run as administrator). Only the repair, drive health check and update helpers need elevation.");return ExitCode::FAILURE;},
        Err(e)=>{single_instance::show_error(&e);return ExitCode::FAILURE;}
    }
    let _guard = match single_instance::acquire() {
        Ok(guard) => guard,
        Err(error) => {
            single_instance::show_error(&error);
            return ExitCode::FAILURE;
        }
    };

    fixable_lib::run();
    ExitCode::SUCCESS
}