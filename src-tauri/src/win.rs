//! Hand-written Win32 declarations.
//!
//! Why not the `windows` crate: its generated signatures change between releases, and
//! here every foreign call is short enough to review against the official docs.
//! Only documented, user-mode APIs are used. Nothing here opens another process for
//! memory access or code injection.
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms, dead_code)]

use std::ffi::c_void;

pub type HANDLE = *mut c_void;
pub type BOOL = i32;

#[repr(C)]
pub struct DATA_BLOB {
    pub cbData: u32,
    pub pbData: *mut u8,
}

#[repr(C)]
pub struct PROCESSENTRY32W {
    pub dwSize: u32,
    pub cntUsage: u32,
    pub th32ProcessID: u32,
    pub th32DefaultHeapID: usize,
    pub th32ModuleID: u32,
    pub cntThreads: u32,
    pub th32ParentProcessID: u32,
    pub pcPriClassBase: i32,
    pub dwFlags: u32,
    pub szExeFile: [u16; 260],
}

#[repr(C)]
pub struct MEMORYSTATUSEX {
    pub dwLength: u32,
    pub dwMemoryLoad: u32,
    pub ullTotalPhys: u64,
    pub ullAvailPhys: u64,
    pub ullTotalPageFile: u64,
    pub ullAvailPageFile: u64,
    pub ullTotalVirtual: u64,
    pub ullAvailVirtual: u64,
    pub ullAvailExtendedVirtual: u64,
}

pub const ERROR_ACCESS_DENIED: u32 = 5;
pub const ERROR_INVALID_HANDLE: u32 = 6;
pub const ERROR_ALREADY_EXISTS: u32 = 183;
pub const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
pub const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
pub const PROCESS_TERMINATE: u32 = 0x0001;
pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
pub const STILL_ACTIVE: u32 = 259;
pub const SW_SHOWNORMAL: i32 = 1;
pub const RRF_RT_REG_SZ: u32 = 0x0000_0002;
// Predefined HKEYs are sign-extended 32-bit values on x64.
pub const HKEY_CLASSES_ROOT: isize = 0x8000_0000u32 as i32 as isize;
pub const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;

pub fn invalid_handle_value() -> HANDLE {
    -1isize as HANDLE
}

#[link(name = "kernel32")]
extern "system" {
    pub fn CreateMutexW(attrs: *const c_void, initial_owner: BOOL, name: *const u16) -> HANDLE;
    pub fn CloseHandle(h: HANDLE) -> BOOL;
    pub fn GetLastError() -> u32;
    pub fn LocalFree(mem: *mut c_void) -> *mut c_void;
    pub fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> HANDLE;
    pub fn Process32FirstW(snapshot: HANDLE, entry: *mut PROCESSENTRY32W) -> BOOL;
    pub fn Process32NextW(snapshot: HANDLE, entry: *mut PROCESSENTRY32W) -> BOOL;
    pub fn OpenProcess(access: u32, inherit: BOOL, pid: u32) -> HANDLE;
    pub fn GetExitCodeProcess(process: HANDLE, code: *mut u32) -> BOOL;
    pub fn TerminateProcess(process: HANDLE, code: u32) -> BOOL;
    pub fn GlobalMemoryStatusEx(buffer: *mut MEMORYSTATUSEX) -> BOOL;
}

#[link(name = "crypt32")]
extern "system" {
    pub fn CryptProtectData(
        data_in: *const DATA_BLOB,
        description: *const u16,
        entropy: *const DATA_BLOB,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        data_out: *mut DATA_BLOB,
    ) -> BOOL;
    pub fn CryptUnprotectData(
        data_in: *const DATA_BLOB,
        description: *mut *mut u16,
        entropy: *const DATA_BLOB,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        data_out: *mut DATA_BLOB,
    ) -> BOOL;
}

#[link(name = "shell32")]
extern "system" {
    pub fn ShellExecuteW(
        hwnd: *mut c_void,
        operation: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
    ) -> *mut c_void;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegGetValueW(
        hkey: isize,
        sub_key: *const u16,
        value: *const u16,
        flags: u32,
        value_type: *mut u32,
        data: *mut c_void,
        data_len: *mut u32,
    ) -> i32;
}

/// NUL-terminated UTF-16 for Win32 `W` functions.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Owned kernel handle, closed on drop.
pub struct OwnedHandle(pub HANDLE);

// Kernel handles are process-wide values, safe to move and share between threads.
unsafe impl Send for OwnedHandle {}
unsafe impl Sync for OwnedHandle {}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != invalid_handle_value() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

/// Reads a REG_SZ value; `value = None` reads the key's default value.
pub fn reg_read_string(root: isize, sub_key: &str, value: Option<&str>) -> Option<String> {
    let sub = wide(sub_key);
    let val = value.map(wide);
    let val_ptr = val.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
    let mut len: u32 = 0;
    let status = unsafe {
        RegGetValueW(root, sub.as_ptr(), val_ptr, RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut len)
    };
    if status != 0 || len == 0 {
        return None;
    }
    let mut buf: Vec<u16> = vec![0; (len as usize).div_ceil(2) + 1];
    let mut len2: u32 = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            sub.as_ptr(),
            val_ptr,
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut len2,
        )
    };
    if status != 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// `ShellExecuteW("open", target)`. Returns false when Windows reports failure (<= 32).
pub fn shell_open(target: &[u16]) -> bool {
    let op = wide("open");
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    (r as usize) > 32
}
