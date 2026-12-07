//! Secret values (cookies, launch tickets) and Windows DPAPI.
//!
//! `Secret` has no `Serialize`, `Display` or useful `Debug`, so it cannot reach the UI,
//! a log line or an error message by accident. Memory is wiped on drop.

use std::fmt;
use zeroize::Zeroize;

pub struct Secret(String);

impl Secret {
    pub fn new(value: String) -> Self {
        Secret(value)
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

/// Extra DPAPI entropy: another app running as the same user cannot decrypt the vault
/// with a plain CryptUnprotectData call. Not a key, only a domain separator.
const ENTROPY: &[u8] = b"Hivelaunch/vault/v1";

#[cfg(windows)]
pub fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    use crate::win::*;
    let input = DATA_BLOB { cbData: plain.len() as u32, pbData: plain.as_ptr() as *mut u8 };
    let entropy = DATA_BLOB { cbData: ENTROPY.len() as u32, pbData: ENTROPY.as_ptr() as *mut u8 };
    let mut out = DATA_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            &entropy,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    if ok == 0 || out.pbData.is_null() {
        return Err(format!("DPAPI: шифрование не удалось (код {})", unsafe { GetLastError() }));
    }
    let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
    unsafe {
        LocalFree(out.pbData as *mut std::ffi::c_void);
    }
    Ok(v)
}

#[cfg(windows)]
pub fn dpapi_unprotect(cipher: &[u8]) -> Result<Secret, String> {
    use crate::win::*;
    let input = DATA_BLOB { cbData: cipher.len() as u32, pbData: cipher.as_ptr() as *mut u8 };
    let entropy = DATA_BLOB { cbData: ENTROPY.len() as u32, pbData: ENTROPY.as_ptr() as *mut u8 };
    let mut out = DATA_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            &entropy,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    if ok == 0 || out.pbData.is_null() {
        return Err("Не удалось расшифровать cookie. Хранилище создано под другим пользователем Windows или повреждено: добавьте аккаунт заново.".into());
    }
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
    unsafe {
        // Wipe the plaintext DPAPI buffer before returning it to the heap.
        std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
        LocalFree(out.pbData as *mut std::ffi::c_void);
    }
    match String::from_utf8(bytes) {
        Ok(s) => Ok(Secret::new(s)),
        Err(e) => {
            let mut b = e.into_bytes();
            b.zeroize();
            Err("Хранилище повреждено: cookie не является текстом.".into())
        }
    }
}

#[cfg(not(windows))]
pub fn dpapi_protect(_plain: &[u8]) -> Result<Vec<u8>, String> {
    Err("DPAPI доступен только в Windows".into())
}

#[cfg(not(windows))]
pub fn dpapi_unprotect(_cipher: &[u8]) -> Result<Secret, String> {
    Err("DPAPI доступен только в Windows".into())
}

/// Cleans what the user pasted: accepts the bare value or `.ROBLOSECURITY=value; ...`.
pub fn normalize_cookie(input: &str) -> Option<String> {
    let mut s = input.trim();
    if let Some(pos) = s.find(".ROBLOSECURITY=") {
        s = &s[pos + ".ROBLOSECURITY=".len()..];
    }
    let end = s.find(|c: char| c == ';' || c.is_whitespace() || c == '"').unwrap_or(s.len());
    let v = &s[..end];
    // Real cookies are long and printable ASCII; reject anything else before it hits a header.
    if v.len() < 100 || !v.bytes().all(|b| (0x21..0x7f).contains(&b)) {
        return None;
    }
    Some(v.to_string())
}

/// Shown in the UI instead of the cookie: the public warning prefix plus the last 4 chars.
pub fn mask_cookie(cookie: &str) -> String {
    let tail: String = cookie.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    format!("_|WARNING…{}", tail)
}

pub fn to_hex(bytes: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(H[(b >> 4) as usize] as char);
        s.push(H[(b & 15) as usize] as char);
    }
    s
}

pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let val = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    s.as_bytes().chunks(2).map(|p| Some(val(p[0])? << 4 | val(p[1])?)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_cookie() -> String {
        format!("_|WARNING:-DO-NOT-SHARE-THIS.--Sharing-this-will-allow-someone-to-log-in-as-you-and-to-steal-your-ROBUX-and-items.|_{}", "A1B2".repeat(60))
    }

    #[test]
    fn secret_debug_never_shows_value() {
        let s = Secret::new("top-secret".into());
        assert_eq!(format!("{:?}", s), "Secret(***)");
    }

    #[test]
    fn normalize_accepts_bare_and_header_forms() {
        let c = fake_cookie();
        assert_eq!(normalize_cookie(&c).as_deref(), Some(c.as_str()));
        assert_eq!(normalize_cookie(&format!("  .ROBLOSECURITY={}; path=/", c)).as_deref(), Some(c.as_str()));
        assert_eq!(normalize_cookie("short"), None);
        assert_eq!(normalize_cookie(&format!("{}\u{7f}", c.replace('A', "\u{1}"))), None);
    }

    #[test]
    fn mask_keeps_only_tail() {
        let c = fake_cookie();
        let m = mask_cookie(&c);
        assert!(m.ends_with("A1B2"));
        assert!(m.len() < 20);
    }

    #[test]
    fn hex_roundtrip() {
        let data = vec![0u8, 1, 15, 16, 127, 200, 255];
        assert_eq!(from_hex(&to_hex(&data)).unwrap(), data);
        assert_eq!(from_hex("abc"), None);
        assert_eq!(from_hex("zz"), None);
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_roundtrip() {
        let c = fake_cookie();
        let enc = dpapi_protect(c.as_bytes()).unwrap();
        assert!(!enc.windows(8).any(|w| w == &c.as_bytes()[..8]), "ciphertext must not contain plaintext");
        let dec = dpapi_unprotect(&enc).unwrap();
        assert_eq!(dec.expose(), c);
    }
}
