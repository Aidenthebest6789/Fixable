#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use std::ffi::c_void;
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attributes: *const c_void, initial_owner: i32, name: *const u16)
        -> *mut c_void;
    fn GetLastError() -> u32;
    fn SetLastError(error: u32);
    fn CloseHandle(handle: *mut c_void) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(window: *mut c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
}
struct Instance(*mut c_void);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn instance() -> Option<Instance> {
    let name = wide("Global\\Fixable-Application-82BD7EA3-A1C8-4D6A-8816-39F2FCB20DCE");
    unsafe {
        SetLastError(0);
    }
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    let error = unsafe { GetLastError() };
    if handle.is_null() || error == 183 {
        if !handle.is_null() {
            unsafe {
                CloseHandle(handle);
            }
        }
        let text=wide("Fixable is already running or could not obtain its instance lock. Close the existing instance before opening another.");
        let caption = wide("Fixable");
        unsafe {
            MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x30);
        }
        None
    } else {
        Some(Instance(handle))
    }
}
fn main() {
    let Some(_instance) = instance() else {
        return;
    };
    fixable_lib::run();
}
