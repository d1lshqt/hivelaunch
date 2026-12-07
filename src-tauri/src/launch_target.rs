//! What to join and how to build the `roblox-player:` URI.
//! Pure functions with no I/O, fully unit-tested (the URI format is the riskiest
//! assumption after the mutex; see docs/research/roblox-launch.md).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LaunchTarget {
    Place { place_id: u64 },
    Job { place_id: u64, job_id: String },
    PrivateServer { place_id: u64, link_code: String },
    /// `roblox.com/share?code=...&type=Server`: resolved with the account's cookie at launch.
    ShareLink { code: String },
    FollowUser { user_id: u64 },
}

impl LaunchTarget {
    /// Safe for the journal: private-server and share codes grant access, so they are omitted.
    pub fn describe(&self) -> String {
        match self {
            LaunchTarget::Place { place_id } => format!("place {}", place_id),
            LaunchTarget::Job { place_id, .. } => format!("place {} (конкретный сервер)", place_id),
            LaunchTarget::PrivateServer { place_id, .. } => format!("place {} (приватный сервер)", place_id),
            LaunchTarget::ShareLink { .. } => "ссылка share на приватный сервер".to_string(),
            LaunchTarget::FollowUser { user_id } => format!("за другом {}", user_id),
        }
    }
}

fn is_job_id(s: &str) -> bool {
    s.len() == 36
        && s.chars().enumerate().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
}

/// Link codes go straight into a URL: allow only characters Roblox uses.
fn is_code(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn parse_id(s: &str) -> Option<u64> {
    if s.is_empty() || s.len() > 19 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|&n| n > 0)
}

/// Accepts: a Place ID; `user:<id>`; links to a game, a game with
/// `privateServerLinkCode`, `games/start?placeId=&gameInstanceId=`, `share?code=&type=Server`,
/// or a user profile (join that friend). `job_id` turns a place into a specific server.
pub fn parse_target(input: &str, job_id: Option<&str>) -> Result<LaunchTarget, String> {
    let s = input.trim();
    let job = job_id.map(str::trim).filter(|j| !j.is_empty());
    if let Some(j) = job {
        if !is_job_id(j) {
            return Err("Job ID должен быть в формате xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx".into());
        }
    }
    let with_job = |place_id: u64| -> LaunchTarget {
        match job {
            Some(j) => LaunchTarget::Job { place_id, job_id: j.to_ascii_lowercase() },
            None => LaunchTarget::Place { place_id },
        }
    };
    if s.is_empty() {
        return Err("Укажите Place ID или ссылку на игру".into());
    }
    if let Some(id) = parse_id(s) {
        return Ok(with_job(id));
    }
    if let Some(rest) = s.strip_prefix("user:") {
        return parse_id(rest.trim()).map(|user_id| LaunchTarget::FollowUser { user_id }).ok_or_else(|| "Неверный ID друга".into());
    }

    let with_scheme = if s.contains("://") { s.to_string() } else { format!("https://{}", s) };
    let url = reqwest::Url::parse(&with_scheme).map_err(|_| "Не похоже на Place ID или ссылку Roblox".to_string())?;
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    if !(host == "roblox.com" || host.ends_with(".roblox.com")) {
        return Err("Поддерживаются только ссылки roblox.com".into());
    }
    let q = |key: &str| url.query_pairs().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.to_string());
    let segs: Vec<String> = url.path_segments().map(|it| it.map(|x| x.to_ascii_lowercase()).collect()).unwrap_or_default();
    let seg = |i: usize| segs.get(i).map(String::as_str).unwrap_or("");

    if seg(0) == "share" {
        let code = q("code").filter(|c| is_code(c)).ok_or("В ссылке share нет корректного code")?;
        let ty = q("type").unwrap_or_default();
        if !ty.eq_ignore_ascii_case("server") {
            return Err("Эта ссылка share не ведёт на сервер (нужен type=Server)".into());
        }
        return Ok(LaunchTarget::ShareLink { code });
    }
    if seg(0) == "users" {
        let user_id = parse_id(seg(1)).ok_or("В ссылке на профиль нет ID пользователя")?;
        return Ok(LaunchTarget::FollowUser { user_id });
    }
    if seg(0) == "games" {
        let place_id = if seg(1) == "start" {
            q("placeId").and_then(|p| parse_id(&p))
        } else {
            parse_id(seg(1))
        }
        .ok_or("В ссылке нет Place ID")?;
        if let Some(code) = q("privateServerLinkCode") {
            if !is_code(&code) {
                return Err("Некорректный код приватного сервера".into());
            }
            return Ok(LaunchTarget::PrivateServer { place_id, link_code: code });
        }
        if job.is_none() {
            if let Some(g) = q("gameInstanceId").filter(|g| is_job_id(g)) {
                return Ok(LaunchTarget::Job { place_id, job_id: g.to_ascii_lowercase() });
            }
        }
        return Ok(with_job(place_id));
    }
    Err("Не удалось понять ссылку. Вставьте Place ID, ссылку на игру, приватный сервер или профиль друга".into())
}

/// RFC 3986 percent-encoding: everything except unreserved characters.
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// The PlaceLauncher URL the client calls after it starts. Only place/server/user ids and
/// codes go in here, never secrets.
pub fn place_launcher_url(target: &LaunchTarget, browser_tracker_id: u64, join_attempt_id: &str) -> String {
    let base = "https://www.roblox.com/Game/PlaceLauncher.ashx";
    match target {
        LaunchTarget::Place { place_id } => format!(
            "{base}?request=RequestGame&browserTrackerId={browser_tracker_id}&placeId={place_id}&isPlayTogetherGame=false&joinAttemptId={join_attempt_id}&joinAttemptOrigin=PlayButton"
        ),
        LaunchTarget::Job { place_id, job_id } => format!(
            "{base}?request=RequestGameJob&browserTrackerId={browser_tracker_id}&placeId={place_id}&gameId={job_id}&isPlayTogetherGame=false&joinAttemptId={join_attempt_id}&joinAttemptOrigin=PlayButton"
        ),
        LaunchTarget::PrivateServer { place_id, link_code } => format!(
            "{base}?request=RequestPrivateGame&browserTrackerId={browser_tracker_id}&placeId={place_id}&accessCode=&linkCode={link_code}&joinAttemptId={join_attempt_id}&joinAttemptOrigin=PlayButton"
        ),
        LaunchTarget::FollowUser { user_id } => format!(
            "{base}?request=RequestFollowUser&browserTrackerId={browser_tracker_id}&userId={user_id}&joinAttemptId={join_attempt_id}&joinAttemptOrigin=followUser"
        ),
        // Resolved to PrivateServer before this is called; kept total so the match is exhaustive.
        LaunchTarget::ShareLink { .. } => format!("{base}?request=RequestGame&browserTrackerId={browser_tracker_id}"),
    }
}

/// `roblox-player:` URI as the Roblox website builds it. `ticket` is the one-time auth
/// ticket; pass "[ticket]" to get a version that is safe to log.
pub fn player_uri(ticket: &str, launcher_url: &str, browser_tracker_id: u64, launch_time_ms: u64, locale: &str) -> String {
    format!(
        "roblox-player:1+launchmode:play+gameinfo:{ticket}+launchtime:{launch_time_ms}+placelauncherurl:{}+browsertrackerid:{browser_tracker_id}+robloxLocale:{locale}+gameLocale:{locale}+channel:",
        url_encode(launcher_url)
    )
}

/// Non-cryptographic randomness for ids Roblox only uses for analytics/dedup.
fn random_u64(salt: u64) -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut h = RandomState::new().build_hasher();
    h.write_u64(salt);
    h.write_u64(crate::journal::now_ms());
    h.finish()
}

pub fn new_browser_tracker_id() -> u64 {
    100_000_000_000 + random_u64(1) % 900_000_000_000
}

pub fn new_join_attempt_id() -> String {
    let a = random_u64(2);
    let b = random_u64(3);
    // UUID v4 layout: version nibble 4, variant bits 10.
    let hi = (a & 0xFFFF_FFFF_FFFF_0FFF) | 0x0000_0000_0000_4000;
    let lo = (b & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000;
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        hi >> 32,
        (hi >> 16) & 0xFFFF,
        hi & 0xFFFF,
        lo >> 48,
        lo & 0xFFFF_FFFF_FFFF
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const JOB: &str = "0a1b2c3d-4e5f-6789-abcd-ef0123456789";

    #[test]
    fn place_id_and_job() {
        assert_eq!(parse_target(" 920587237 ", None), Ok(LaunchTarget::Place { place_id: 920587237 }));
        assert_eq!(
            parse_target("920587237", Some(&JOB.to_uppercase())),
            Ok(LaunchTarget::Job { place_id: 920587237, job_id: JOB.into() })
        );
        assert!(parse_target("920587237", Some("nope")).is_err());
        assert!(parse_target("", None).is_err());
        assert!(parse_target("0", None).is_err());
    }

    #[test]
    fn game_links() {
        assert_eq!(
            parse_target("https://www.roblox.com/games/920587237/Adopt-Me", None),
            Ok(LaunchTarget::Place { place_id: 920587237 })
        );
        assert_eq!(
            parse_target("roblox.com/games/920587237/x?privateServerLinkCode=7531_ab-C", None),
            Ok(LaunchTarget::PrivateServer { place_id: 920587237, link_code: "7531_ab-C".into() })
        );
        assert_eq!(
            parse_target(&format!("https://www.roblox.com/games/start?placeId=5&gameInstanceId={}", JOB), None),
            Ok(LaunchTarget::Job { place_id: 5, job_id: JOB.into() })
        );
        assert!(parse_target("https://www.roblox.com/games/1/x?privateServerLinkCode=a%26b", None).is_err());
    }

    #[test]
    fn share_user_and_foreign_links() {
        assert_eq!(
            parse_target("https://www.roblox.com/share?code=abc123DEF&type=Server", None),
            Ok(LaunchTarget::ShareLink { code: "abc123DEF".into() })
        );
        assert!(parse_target("https://www.roblox.com/share?code=abc&type=ExperienceDetails", None).is_err());
        assert_eq!(
            parse_target("https://www.roblox.com/users/156/profile", None),
            Ok(LaunchTarget::FollowUser { user_id: 156 })
        );
        assert_eq!(parse_target("user:156", None), Ok(LaunchTarget::FollowUser { user_id: 156 }));
        assert!(parse_target("https://roblox.com.evil.io/games/1/x", None).is_err());
        assert!(parse_target("https://example.com/games/1", None).is_err());
    }

    #[test]
    fn describe_hides_codes() {
        let d = LaunchTarget::PrivateServer { place_id: 1, link_code: "SECRET77".into() }.describe();
        assert!(!d.contains("SECRET77"));
        assert!(!LaunchTarget::ShareLink { code: "SECRET77".into() }.describe().contains("SECRET77"));
    }

    #[test]
    fn encoding() {
        assert_eq!(url_encode("a b&c=d/ё"), "a%20b%26c%3Dd%2F%D1%91");
        assert_eq!(url_encode("AZaz09-._~"), "AZaz09-._~");
    }

    #[test]
    fn uri_shape() {
        let t = LaunchTarget::Place { place_id: 42 };
        let pl = place_launcher_url(&t, 123456789012, "j-1");
        assert!(pl.starts_with("https://www.roblox.com/Game/PlaceLauncher.ashx?request=RequestGame&"));
        assert!(pl.contains("&placeId=42&"));
        let uri = player_uri("[ticket]", &pl, 123456789012, 1700000000000, "ru_ru");
        assert!(uri.starts_with("roblox-player:1+launchmode:play+gameinfo:[ticket]+launchtime:1700000000000+placelauncherurl:https%3A%2F%2Fwww.roblox.com%2FGame%2FPlaceLauncher.ashx%3Frequest%3DRequestGame%26"));
        assert!(uri.ends_with("+browsertrackerid:123456789012+robloxLocale:ru_ru+gameLocale:ru_ru+channel:"));
        // The encoded launcher URL must not contain '+', which separates URI fields.
        let encoded = url_encode(&pl);
        assert!(!encoded.contains('+'));
    }

    #[test]
    fn job_and_private_and_follow_urls() {
        let j = place_launcher_url(&LaunchTarget::Job { place_id: 1, job_id: JOB.into() }, 1, "x");
        assert!(j.contains("request=RequestGameJob") && j.contains(&format!("gameId={}", JOB)));
        let p = place_launcher_url(&LaunchTarget::PrivateServer { place_id: 1, link_code: "77".into() }, 1, "x");
        assert!(p.contains("request=RequestPrivateGame") && p.contains("&linkCode=77&"));
        let f = place_launcher_url(&LaunchTarget::FollowUser { user_id: 9 }, 1, "x");
        assert!(f.contains("request=RequestFollowUser") && f.contains("userId=9"));
    }

    #[test]
    fn ids_have_expected_shape() {
        let b = new_browser_tracker_id();
        assert!((100_000_000_000..1_000_000_000_000).contains(&b));
        let j = new_join_attempt_id();
        assert!(is_job_id(&j), "{}", j);
        assert_eq!(&j[14..15], "4");
    }
}
