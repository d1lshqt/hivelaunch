//! Account vault: `%APPDATA%\Hivelaunch\vault.json`.
//! Profile fields are plain JSON; each cookie is a DPAPI blob (hex). The UI only ever
//! receives `AccountView`, which has no cookie field at all.

use crate::secrets::{dpapi_protect, dpapi_unprotect, from_hex, to_hex, Secret};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAccount {
    pub user_id: u64,
    pub name: String,
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    pub cookie_mask: String,
    pub cookie_dpapi: String,
    pub added_at_ms: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct VaultFile {
    version: u32,
    accounts: Vec<StoredAccount>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub user_id: u64,
    pub name: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub cookie_mask: String,
}

impl From<&StoredAccount> for AccountView {
    fn from(a: &StoredAccount) -> Self {
        AccountView {
            user_id: a.user_id,
            name: a.name.clone(),
            display_name: a.display_name.clone(),
            avatar_url: a.avatar_url.clone(),
            cookie_mask: a.cookie_mask.clone(),
        }
    }
}

pub struct AccountsStore {
    path: PathBuf,
    file: VaultFile,
}

impl AccountsStore {
    /// Loads the vault. A file that cannot be parsed is moved aside (never deleted) and
    /// an empty vault is used, so a bad write cannot lock the user out of the app.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        let mut warning = None;
        let file = match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<VaultFile>(&text) {
                Ok(f) => f,
                Err(e) => {
                    let backup = path.with_extension(format!("broken-{}.json", crate::journal::now_ms()));
                    let _ = std::fs::rename(path, &backup);
                    warning = Some(format!("Хранилище повреждено ({}), копия: {}", e, backup.display()));
                    VaultFile { version: VERSION, accounts: vec![] }
                }
            },
            Err(_) => VaultFile { version: VERSION, accounts: vec![] },
        };
        (AccountsStore { path: path.to_path_buf(), file }, warning)
    }

    pub fn list(&self) -> Vec<AccountView> {
        self.file.accounts.iter().map(AccountView::from).collect()
    }

    pub fn get(&self, user_id: u64) -> Option<&StoredAccount> {
        self.file.accounts.iter().find(|a| a.user_id == user_id)
    }

    /// Encrypts the cookie with DPAPI and inserts or replaces the account.
    pub fn upsert(
        &mut self,
        user_id: u64,
        name: String,
        display_name: String,
        avatar_url: Option<String>,
        cookie: &Secret,
    ) -> Result<AccountView, String> {
        let blob = dpapi_protect(cookie.expose().as_bytes())?;
        let acc = StoredAccount {
            user_id,
            name,
            display_name,
            avatar_url,
            cookie_mask: crate::secrets::mask_cookie(cookie.expose()),
            cookie_dpapi: to_hex(&blob),
            added_at_ms: crate::journal::now_ms(),
        };
        let view = AccountView::from(&acc);
        match self.file.accounts.iter_mut().find(|a| a.user_id == user_id) {
            Some(existing) => *existing = acc,
            None => self.file.accounts.push(acc),
        }
        self.save()?;
        Ok(view)
    }

    pub fn set_avatar(&mut self, user_id: u64, url: Option<String>) -> Result<(), String> {
        if let Some(a) = self.file.accounts.iter_mut().find(|a| a.user_id == user_id) {
            a.avatar_url = url;
        }
        self.save()
    }

    pub fn remove(&mut self, user_id: u64) -> Result<(), String> {
        self.file.accounts.retain(|a| a.user_id != user_id);
        self.save()
    }

    pub fn cookie(&self, user_id: u64) -> Result<Secret, String> {
        let acc = self.get(user_id).ok_or("Аккаунт не найден")?;
        let blob = from_hex(&acc.cookie_dpapi).ok_or("Хранилище повреждено: неверная запись cookie")?;
        dpapi_unprotect(&blob)
    }

    /// Write to a temp file, then rename: a crash mid-write never leaves a half vault.
    fn save(&mut self) -> Result<(), String> {
        self.file.version = VERSION;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("Не удалось создать папку данных: {}", e))?;
        }
        let text = serde_json::to_string_pretty(&self.file).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("Не удалось записать хранилище: {}", e))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| format!("Не удалось сохранить хранилище: {}", e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("hivelaunch-test-{}-{}", tag, std::process::id())).join("vault.json")
    }

    #[test]
    fn missing_file_gives_empty_vault() {
        let (s, w) = AccountsStore::load(&tmp_path("missing"));
        assert!(s.list().is_empty());
        assert!(w.is_none());
    }

    #[test]
    fn broken_file_is_moved_aside() {
        let p = tmp_path("broken");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "{ not json").unwrap();
        let (s, w) = AccountsStore::load(&p);
        assert!(s.list().is_empty());
        assert!(w.is_some());
        assert!(!p.exists());
    }

    #[cfg(windows)]
    #[test]
    fn vault_file_never_contains_plain_cookie_and_roundtrips() {
        let p = tmp_path("roundtrip");
        let _ = std::fs::remove_file(&p);
        let cookie = format!("_|WARNING:-DO-NOT-SHARE-THIS.--Sharing|_{}", "ZQ9".repeat(80));
        {
            let (mut s, _) = AccountsStore::load(&p);
            let v = s.upsert(42, "bee".into(), "Бзз".into(), None, &Secret::new(cookie.clone())).unwrap();
            let json = serde_json::to_string(&v).unwrap();
            assert!(!json.contains("ZQ9ZQ9"), "view must not carry the cookie");
        }
        let raw = std::fs::read_to_string(&p).unwrap();
        assert!(!raw.contains("ZQ9ZQ9"), "vault must not store the cookie in plain text");
        let (s, _) = AccountsStore::load(&p);
        assert_eq!(s.cookie(42).unwrap().expose(), cookie);
        assert_eq!(s.list()[0].display_name, "Бзз");
    }
}
