//! Event journal. Every line passes `redact` before it is stored or written to disk,
//! so even a careless call site cannot leak a cookie or a launch ticket.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const RING: usize = 500;
const COOKIE_MARK: &str = "_|WARNING";
const LONG_TOKEN: usize = 48;

struct Journal {
    file: Option<File>,
    ring: VecDeque<String>,
}

static J: OnceLock<Mutex<Journal>> = OnceLock::new();

fn journal() -> &'static Mutex<Journal> {
    J.get_or_init(|| Mutex::new(Journal { file: None, ring: VecDeque::new() }))
}

/// Opens `<dir>/hivelaunch.log` (append). Rotates to `.old` once it passes 2 MB.
pub fn init(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join("hivelaunch.log");
    if std::fs::metadata(&path).map(|m| m.len() > 2_000_000).unwrap_or(false) {
        let _ = std::fs::rename(&path, dir.join("hivelaunch.old.log"));
    }
    let file = OpenOptions::new().create(true).append(true).open(&path).ok();
    if let Ok(mut j) = journal().lock() {
        j.file = file;
    }
}

pub fn info(msg: impl AsRef<str>) {
    write("INFO", msg.as_ref());
}
pub fn warn(msg: impl AsRef<str>) {
    write("WARN", msg.as_ref());
}
pub fn error(msg: impl AsRef<str>) {
    write("ERROR", msg.as_ref());
}

fn write(level: &str, msg: &str) {
    let line = format!("{} {:5} {}", timestamp_utc(now_ms()), level, redact(msg));
    if let Ok(mut j) = journal().lock() {
        if let Some(f) = j.file.as_mut() {
            let _ = writeln!(f, "{}", line);
        }
        if j.ring.len() >= RING {
            j.ring.pop_front();
        }
        j.ring.push_back(line);
    }
}

pub fn recent() -> Vec<String> {
    journal().lock().map(|j| j.ring.iter().cloned().collect()).unwrap_or_default()
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Removes cookies and anything that looks like a token.
/// 1) everything from `_|WARNING` to the next separator; 2) any run of >= 48 token chars
/// (tickets, CSRF tokens, encoded launch URLs). Ordinary ids and words are shorter.
pub fn redact(input: &str) -> String {
    let mut s = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(COOKIE_MARK) {
        s.push_str(&rest[..pos]);
        s.push_str("[cookie]");
        let after = &rest[pos..];
        let end = after.find(|c: char| c.is_whitespace() || c == ';' || c == '"' || c == '\'').unwrap_or(after.len());
        rest = &after[end..];
    }
    s.push_str(rest);

    let is_tok = |c: char| c.is_ascii_alphanumeric() || "+/=_-.%:|".contains(c);
    let mut out = String::with_capacity(s.len());
    let mut run = String::new();
    for c in s.chars() {
        if is_tok(c) {
            run.push(c);
        } else {
            flush(&mut out, &mut run);
            out.push(c);
        }
    }
    flush(&mut out, &mut run);
    out
}

fn flush(out: &mut String, run: &mut String) {
    if run.chars().count() >= LONG_TOKEN {
        out.push_str(&format!("[hidden:{}]", run.chars().count()));
    } else {
        out.push_str(run);
    }
    run.clear();
}

/// `YYYY-MM-DD HH:MM:SSZ` without a date crate (Howard Hinnant's civil_from_days).
pub fn timestamp_utc(ms: u64) -> String {
    let secs = ms / 1000;
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}Z", y, m, d, tod / 3600, (tod / 60) % 60, tod % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_is_removed() {
        let c = format!("_|WARNING:-DO-NOT-SHARE-THIS.--Sharing|_{}", "AB12".repeat(80));
        let r = redact(&format!("Cookie: .ROBLOSECURITY={}; path=/", c));
        assert!(!r.contains("AB12AB12"), "{}", r);
        assert!(r.contains("[cookie]"));
        assert!(r.ends_with("; path=/"));
    }

    #[test]
    fn long_tokens_are_hidden_short_words_kept() {
        let ticket = "9F".repeat(200);
        let r = redact(&format!("ticket {} for user 123456 place 920587237", ticket));
        assert!(!r.contains(&ticket));
        assert!(r.contains("user 123456 place 920587237"));
        let uri = "roblox-player:1+launchmode:play+gameinfo:".to_string() + &"x".repeat(300);
        assert!(!redact(&uri).contains(&"x".repeat(60)));
    }

    #[test]
    fn russian_text_survives() {
        assert_eq!(redact("Запуск аккаунта «Бзз»"), "Запуск аккаунта «Бзз»");
    }

    #[test]
    fn timestamp_known_values() {
        assert_eq!(timestamp_utc(0), "1970-01-01 00:00:00Z");
        assert_eq!(timestamp_utc(1_796_667_000_000), "2026-12-07 18:10:00Z");
        assert_eq!(timestamp_utc(951_782_400_000), "2000-02-29 00:00:00Z");
    }
}
