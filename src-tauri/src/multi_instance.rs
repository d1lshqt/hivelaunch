//! Multi-instance guard.
//!
//! Roblox lets only one client run while its named single-instance object exists in
//! another owner's hands. Creating that named object *before* any client starts makes
//! each new client believe it is not the first one, so it does not close the others.
//! The launcher only creates objects in its own process; it never touches handles inside
//! Roblox. If Roblox changes the mechanism, swap `RobloxGuard` for another
//! `InstanceGuard` implementation or change the names (see ADR-0002).

use serde::Serialize;

/// Current client checks `ROBLOX_singletonEvent`; older builds used `ROBLOX_singletonMutex`.
pub const DEFAULT_NAMES: &[&str] = &["ROBLOX_singletonEvent", "ROBLOX_singletonMutex"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum NameState {
    /// We created the object and hold it. This is the working state.
    Held,
    /// The object already existed (Roblox or another launcher made it first).
    AlreadyExisted,
    /// The name is taken by an object of another type (for example Roblox's own event).
    Busy { code: u32 },
    /// Not running on Windows.
    Unsupported,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NameReport {
    pub name: String,
    pub state: NameState,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuardReport {
    /// True when every name is `Held`: new clients will not close each other.
    pub ready: bool,
    pub names: Vec<NameReport>,
}

pub trait InstanceGuard: Send + Sync {
    /// Creates the objects that are not held yet. Safe to call again ("Retry").
    fn acquire(&mut self) -> GuardReport;
    fn report(&self) -> GuardReport;
}

pub struct RobloxGuard {
    names: Vec<String>,
    states: Vec<NameState>,
    #[cfg(windows)]
    handles: Vec<Option<crate::win::OwnedHandle>>,
}

impl RobloxGuard {
    pub fn new(names: &[&str]) -> Self {
        RobloxGuard {
            names: names.iter().map(|s| s.to_string()).collect(),
            states: names.iter().map(|_| NameState::Unsupported).collect(),
            #[cfg(windows)]
            handles: names.iter().map(|_| None).collect(),
        }
    }
}

impl InstanceGuard for RobloxGuard {
    fn acquire(&mut self) -> GuardReport {
        for i in 0..self.names.len() {
            if self.states[i] == NameState::Held {
                continue;
            }
            #[cfg(windows)]
            {
                // Drop a handle to an object someone else created, so it can disappear
                // once they exit and we can create our own on this try.
                self.handles[i] = None;
                match create_named_mutex(&self.names[i]) {
                    Ok((h, false)) => {
                        self.states[i] = NameState::Held;
                        self.handles[i] = Some(h);
                    }
                    Ok((h, true)) => {
                        self.states[i] = NameState::AlreadyExisted;
                        self.handles[i] = Some(h);
                    }
                    Err(code) => {
                        self.states[i] = NameState::Busy { code };
                    }
                }
            }
            #[cfg(not(windows))]
            {
                self.states[i] = NameState::Unsupported;
            }
        }
        self.report()
    }

    fn report(&self) -> GuardReport {
        let names: Vec<NameReport> = self
            .names
            .iter()
            .zip(self.states.iter())
            .map(|(n, s)| NameReport { name: n.clone(), state: s.clone() })
            .collect();
        let ready = !names.is_empty() && names.iter().all(|n| n.state == NameState::Held);
        GuardReport { ready, names }
    }
}

/// Creates (or opens) a named mutex. Returns the handle and whether the name already existed.
/// `Err(code)` when the name belongs to an object of another type or access is denied.
#[cfg(windows)]
pub fn create_named_mutex(name: &str) -> Result<(crate::win::OwnedHandle, bool), u32> {
    use crate::win::{wide, CreateMutexW, GetLastError, OwnedHandle, ERROR_ALREADY_EXISTS};
    let w = wide(name);
    // Initial owner TRUE mirrors the launchers known to work (Roblox Account Manager, Bloxstrap).
    let h = unsafe { CreateMutexW(std::ptr::null(), 1, w.as_ptr()) };
    let err = unsafe { GetLastError() };
    if h.is_null() {
        return Err(err);
    }
    Ok((OwnedHandle(h), err == ERROR_ALREADY_EXISTS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_guard_is_not_ready() {
        let g = RobloxGuard::new(&[]);
        assert!(!g.report().ready);
    }

    #[cfg(windows)]
    fn unique(tag: &str) -> String {
        format!("Hivelaunch_test_{}_{}", tag, std::process::id())
    }

    #[cfg(windows)]
    #[test]
    fn second_create_sees_existing_and_name_frees_after_drop() {
        let name = unique("mutex");
        let (first, existed) = create_named_mutex(&name).expect("create");
        assert!(!existed);
        let (second, existed2) = create_named_mutex(&name).expect("open");
        assert!(existed2, "a second create must report ERROR_ALREADY_EXISTS");
        drop(second);
        drop(first);
        let (_third, existed3) = create_named_mutex(&name).expect("recreate");
        assert!(!existed3, "the name must be free once all handles are closed");
    }

    #[cfg(windows)]
    #[test]
    fn guard_is_ready_when_all_names_are_held_and_retry_is_idempotent() {
        let a = unique("a");
        let b = unique("b");
        let mut g = RobloxGuard::new(&[a.as_str(), b.as_str()]);
        assert!(g.acquire().ready);
        assert!(g.acquire().ready);
    }

    #[cfg(windows)]
    #[test]
    fn guard_reports_existing_name_as_not_ready() {
        let a = unique("taken");
        let (_other, _) = create_named_mutex(&a).expect("pre-create");
        let mut g = RobloxGuard::new(&[a.as_str()]);
        let r = g.acquire();
        assert!(!r.ready);
        assert_eq!(r.names[0].state, NameState::AlreadyExisted);
    }
}
