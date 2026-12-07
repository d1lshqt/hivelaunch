//! Launch bookkeeping and opening the `roblox-player:` URI.
//! The launch itself is delegated to whatever Windows registered for `roblox-player`
//! (the official client or Bloxstrap/Fishstrap/Froststrap). Hivelaunch only reads that
//! registration, it never changes it.

use crate::secrets::Secret;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub const DEFAULT_MAX_INSTANCES: usize = 6;
pub const LOW_RAM_WARN_MB: u64 = 1500;
pub const LOW_RAM_BLOCK_MB: u64 = 600;
/// First launch after a Roblox update downloads the client, which can take a while.
pub const PID_WAIT_SECS: u64 = 120;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub user_id: u64,
    pub name: String,
    pub pid: u32,
    pub started_at_ms: u64,
}

#[derive(Default)]
pub struct LaunchState {
    pub launching: HashSet<u64>,
    pub running: HashMap<u64, Instance>,
    pub last_launch_ms: u64,
}

impl LaunchState {
    /// Reserves accounts for a launch. Refuses an account that is already running or
    /// queued (one account must never run twice) and enforces the instance limit.
    pub fn reserve(&mut self, ids: &[u64], max: usize) -> Result<(), String> {
        for id in ids {
            if self.running.contains_key(id) || self.launching.contains(id) {
                return Err(format!(
                    "Аккаунт {} уже запущен или стоит в очереди. Один аккаунт нельзя запустить дважды.",
                    id
                ));
            }
        }
        let total = self.running.len() + self.launching.len() + ids.len();
        if total > max {
            return Err(format!(
                "Лимит экземпляров: {}. Сейчас запущено {}, в очереди {}.",
                max,
                self.running.len(),
                self.launching.len()
            ));
        }
        self.launching.extend(ids.iter().copied());
        Ok(())
    }

    pub fn bound_pids(&self) -> Vec<u32> {
        self.running.values().map(|i| i.pid).collect()
    }

    /// Drops instances whose process has exited and returns them.
    pub fn prune(&mut self, alive: impl Fn(u32) -> bool) -> Vec<Instance> {
        let dead: Vec<u64> = self.running.iter().filter(|(_, i)| !alive(i.pid)).map(|(k, _)| *k).collect();
        dead.iter().filter_map(|k| self.running.remove(k)).collect()
    }
}

/// Removes duplicates, keeps the user's order.
pub fn dedupe(ids: &[u64]) -> Vec<u64> {
    let mut seen = HashSet::new();
    ids.iter().copied().filter(|id| seen.insert(*id)).collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HandlerInfo {
    pub found: bool,
    pub kind: String,
    pub command: Option<String>,
}

pub fn classify_handler(command: &str) -> &'static str {
    let c = command.to_ascii_lowercase();
    if c.contains("froststrap") {
        "Froststrap"
    } else if c.contains("fishstrap") {
        "Fishstrap"
    } else if c.contains("bloxstrap") {
        "Bloxstrap"
    } else if c.contains("robloxplayerbeta") || c.contains("robloxplayerlauncher") {
        "Roblox"
    } else {
        "Другой"
    }
}

#[cfg(windows)]
pub fn detect_handler() -> HandlerInfo {
    use crate::win::{reg_read_string, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER};
    let cmd = reg_read_string(HKEY_CURRENT_USER, r"Software\Classes\roblox-player\shell\open\command", None)
        .or_else(|| reg_read_string(HKEY_CLASSES_ROOT, r"roblox-player\shell\open\command", None))
        .filter(|s| !s.trim().is_empty());
    match cmd {
        Some(c) => HandlerInfo { found: true, kind: classify_handler(&c).to_string(), command: Some(c) },
        None => HandlerInfo { found: false, kind: "нет".into(), command: None },
    }
}

#[cfg(not(windows))]
pub fn detect_handler() -> HandlerInfo {
    HandlerInfo { found: false, kind: "нет".into(), command: None }
}

/// Hands the URI to Windows, which starts the registered client.
#[cfg(windows)]
pub fn open_uri(uri: &Secret) -> Result<(), String> {
    use zeroize::Zeroize;
    let mut w = crate::win::wide(uri.expose());
    let ok = crate::win::shell_open(&w);
    w.zeroize();
    if ok {
        Ok(())
    } else {
        Err("Windows не смог открыть ссылку roblox-player. Переустановите Roblox или Bloxstrap.".into())
    }
}

#[cfg(not(windows))]
pub fn open_uri(_uri: &Secret) -> Result<(), String> {
    Err("Запуск доступен только в Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(user_id: u64, pid: u32) -> Instance {
        Instance { user_id, name: format!("u{}", user_id), pid, started_at_ms: 0 }
    }

    #[test]
    fn same_account_cannot_be_reserved_twice() {
        let mut s = LaunchState::default();
        s.reserve(&[1, 2], 6).unwrap();
        assert!(s.reserve(&[2], 6).is_err(), "queued account");
        s.launching.remove(&1);
        s.running.insert(1, inst(1, 100));
        assert!(s.reserve(&[1], 6).is_err(), "running account");
        assert!(s.reserve(&[3], 6).is_ok());
    }

    #[test]
    fn instance_limit_counts_running_and_queued() {
        let mut s = LaunchState::default();
        s.running.insert(1, inst(1, 100));
        s.reserve(&[2], 3).unwrap();
        assert!(s.reserve(&[3, 4], 3).is_err());
        assert!(s.reserve(&[3], 3).is_ok());
    }

    #[test]
    fn prune_removes_dead_only() {
        let mut s = LaunchState::default();
        s.running.insert(1, inst(1, 100));
        s.running.insert(2, inst(2, 200));
        let gone = s.prune(|pid| pid == 200);
        assert_eq!(gone.len(), 1);
        assert_eq!(gone[0].user_id, 1);
        assert!(s.running.contains_key(&2));
        assert_eq!(s.bound_pids(), vec![200]);
    }

    #[test]
    fn dedupe_keeps_order() {
        assert_eq!(dedupe(&[3, 1, 3, 2, 1]), vec![3, 1, 2]);
    }

    #[test]
    fn handler_classification() {
        assert_eq!(classify_handler(r#""C:\Users\a\AppData\Local\Bloxstrap\Bloxstrap.exe" -player "%1""#), "Bloxstrap");
        assert_eq!(classify_handler(r#""C:\...\Versions\version-abc\RobloxPlayerBeta.exe" %1"#), "Roblox");
        assert_eq!(classify_handler("Fishstrap.exe"), "Fishstrap");
        assert_eq!(classify_handler("x.exe"), "Другой");
    }
}
