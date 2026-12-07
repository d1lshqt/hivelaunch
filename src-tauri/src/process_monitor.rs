//! Process list, liveness and free RAM through documented Win32 calls only
//! (Toolhelp snapshot, OpenProcess with QUERY_LIMITED_INFORMATION / TERMINATE).
//! No module enumeration, no memory reads, no command-line reads of other processes.

pub const PLAYER_EXE: &str = "RobloxPlayerBeta.exe";

#[cfg(windows)]
pub fn pids_by_name(exe: &str) -> Vec<u32> {
    use crate::win::*;
    let mut out = Vec::new();
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap.is_null() || snap == invalid_handle_value() {
        return out;
    }
    let _guard = OwnedHandle(snap);
    let mut e: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut ok = unsafe { Process32FirstW(snap, &mut e) };
    while ok != 0 {
        let end = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
        let name = String::from_utf16_lossy(&e.szExeFile[..end]);
        if name.eq_ignore_ascii_case(exe) {
            out.push(e.th32ProcessID);
        }
        ok = unsafe { Process32NextW(snap, &mut e) };
    }
    out
}

#[cfg(windows)]
pub fn is_alive(pid: u32) -> bool {
    use crate::win::*;
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        // Access denied means the process exists but is protected; anything else means gone.
        return unsafe { GetLastError() } == ERROR_ACCESS_DENIED;
    }
    let h = OwnedHandle(h);
    let mut code: u32 = 0;
    let ok = unsafe { GetExitCodeProcess(h.0, &mut code) };
    ok != 0 && code == STILL_ACTIVE
}

#[cfg(windows)]
pub fn terminate(pid: u32) -> Result<(), String> {
    use crate::win::*;
    let h = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
    if h.is_null() {
        return Err(format!("Нет доступа к процессу {} (код {}). Закройте окно Roblox вручную.", pid, unsafe { GetLastError() }));
    }
    let h = OwnedHandle(h);
    if unsafe { TerminateProcess(h.0, 0) } == 0 {
        return Err(format!("Windows не завершил процесс {} (код {})", pid, unsafe { GetLastError() }));
    }
    Ok(())
}

/// (available, total) physical memory in bytes.
#[cfg(windows)]
pub fn memory() -> Option<(u64, u64)> {
    use crate::win::*;
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return None;
    }
    Some((m.ullAvailPhys, m.ullTotalPhys))
}

#[cfg(not(windows))]
pub fn pids_by_name(_exe: &str) -> Vec<u32> {
    Vec::new()
}
#[cfg(not(windows))]
pub fn is_alive(_pid: u32) -> bool {
    false
}
#[cfg(not(windows))]
pub fn terminate(_pid: u32) -> Result<(), String> {
    Err("Только в Windows".into())
}
#[cfg(not(windows))]
pub fn memory() -> Option<(u64, u64)> {
    None
}

/// The new client PID after a launch: present now, absent in the snapshot taken before,
/// and not already bound to another account. Lowest PID wins if several appear, which
/// cannot happen with the strictly sequential queue but keeps the result deterministic.
pub fn pick_new_pid(before: &[u32], now: &[u32], bound: &[u32]) -> Option<u32> {
    now.iter().copied().filter(|p| !before.contains(p) && !bound.contains(p)).min()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_only_unseen_unbound_pid() {
        assert_eq!(pick_new_pid(&[10, 20], &[10, 20, 30], &[]), Some(30));
        assert_eq!(pick_new_pid(&[10], &[10, 30], &[30]), None);
        assert_eq!(pick_new_pid(&[], &[50, 40], &[]), Some(40));
        assert_eq!(pick_new_pid(&[1], &[1], &[]), None);
    }

    #[cfg(windows)]
    #[test]
    fn current_process_is_visible_and_alive() {
        let me = std::process::id();
        assert!(is_alive(me));
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy().to_string();
        assert!(pids_by_name(&name).contains(&me));
        assert!(memory().map(|(a, t)| a > 0 && t >= a).unwrap_or(false));
    }
}
