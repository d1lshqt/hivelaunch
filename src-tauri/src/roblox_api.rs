//! Official Roblox web endpoints used by the launcher. Only `*.roblox.com` and
//! `*.rbxcdn.com` are reachable: the client refuses other hosts and redirects to them.
//! The cookie header is marked sensitive so `reqwest` never prints it.

use crate::secrets::Secret;
use reqwest::header::{HeaderMap, HeaderValue, COOKIE, REFERER, RETRY_AFTER};
use serde::Serialize;
use std::time::Duration;
use zeroize::Zeroize;

const UA: &str = concat!("Hivelaunch/", env!("CARGO_PKG_VERSION"));

pub fn is_allowed_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "roblox.com" || h.ends_with(".roblox.com") || h.ends_with(".rbxcdn.com")
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(UA)
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let ok = attempt.url().host_str().map(is_allowed_host).unwrap_or(false);
            if ok && attempt.previous().len() < 5 {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .expect("HTTP client")
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ApiError {
    CookieExpired,
    RateLimited { retry_after_secs: u64 },
    Forbidden { detail: String },
    Network { detail: String },
    Http { status: u16 },
    BadResponse { detail: String },
}

impl ApiError {
    pub fn user_message(&self) -> String {
        match self {
            ApiError::CookieExpired => "Cookie устарел или аккаунт вышел из всех сеансов (401). Добавьте аккаунт заново.".into(),
            ApiError::RateLimited { retry_after_secs } => {
                format!("Roblox ограничил частоту запросов (429). Повтор через {} с.", retry_after_secs)
            }
            ApiError::Forbidden { detail } => format!("Roblox отклонил запрос (403): {}", detail),
            ApiError::Network { detail } => format!("Нет связи с Roblox: {}", detail),
            ApiError::Http { status } => format!("Roblox ответил кодом {}. Попробуйте позже.", status),
            ApiError::BadResponse { detail } => format!("Неожиданный ответ Roblox: {}", detail),
        }
    }
}

fn network(e: reqwest::Error) -> ApiError {
    let detail = if e.is_timeout() {
        "время ожидания истекло".to_string()
    } else if e.is_connect() {
        "не удалось подключиться (проверьте интернет)".to_string()
    } else {
        crate::journal::redact(&e.to_string())
    };
    ApiError::Network { detail }
}

/// Maps a non-2xx status. 429 uses Retry-After when present, otherwise 15 s.
pub fn status_error(status: u16, headers: &HeaderMap) -> ApiError {
    match status {
        401 => ApiError::CookieExpired,
        429 => {
            let secs = headers
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(15)
                .clamp(1, 300);
            ApiError::RateLimited { retry_after_secs: secs }
        }
        403 => ApiError::Forbidden { detail: "доступ запрещён".into() },
        s => ApiError::Http { status: s },
    }
}

fn cookie_header(cookie: &Secret) -> Result<HeaderValue, ApiError> {
    let mut raw = format!(".ROBLOSECURITY={}", cookie.expose());
    let v = HeaderValue::from_str(&raw);
    raw.zeroize();
    let mut v = v.map_err(|_| ApiError::BadResponse { detail: "cookie содержит недопустимые символы".into() })?;
    v.set_sensitive(true);
    Ok(v)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserInfo {
    pub id: u64,
    pub name: String,
    pub display_name: String,
}

fn json(text: &str) -> Result<serde_json::Value, ApiError> {
    serde_json::from_str(text).map_err(|_| ApiError::BadResponse { detail: "не JSON".into() })
}

/// GET users.roblox.com/v1/users/authenticated: validates the cookie and returns the profile.
pub async fn authenticated_user(http: &reqwest::Client, cookie: &Secret) -> Result<UserInfo, ApiError> {
    let resp = http
        .get("https://users.roblox.com/v1/users/authenticated")
        .header(COOKIE, cookie_header(cookie)?)
        .send()
        .await
        .map_err(network)?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(status_error(status, resp.headers()));
    }
    let text = resp.text().await.map_err(network)?;
    let v = json(&text)?;
    parse_user(&v)
}

pub fn parse_user(v: &serde_json::Value) -> Result<UserInfo, ApiError> {
    let id = v.get("id").and_then(|x| x.as_u64()).ok_or(ApiError::BadResponse { detail: "нет id пользователя".into() })?;
    let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let display_name = v.get("displayName").and_then(|x| x.as_str()).unwrap_or(name.as_str()).to_string();
    Ok(UserInfo { id, name, display_name })
}

/// Headshot URL from thumbnails.roblox.com. Failure is not an error: the UI shows the mascot.
pub async fn avatar_url(http: &reqwest::Client, user_id: u64) -> Option<String> {
    let url = format!(
        "https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={}&size=150x150&format=Png&isCircular=false",
        user_id
    );
    let resp = http.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let v = json(&resp.text().await.ok()?).ok()?;
    let u = v.get("data")?.get(0)?.get("imageUrl")?.as_str()?.to_string();
    let parsed = reqwest::Url::parse(&u).ok()?;
    if parsed.scheme() == "https" && parsed.host_str().map(is_allowed_host).unwrap_or(false) {
        Some(u)
    } else {
        None
    }
}

/// POST with the CSRF handshake: the first call returns 403 + `x-csrf-token`, the retry
/// carries it. Returns the successful response headers and body.
async fn post_with_csrf(
    http: &reqwest::Client,
    cookie: &Secret,
    url: &str,
    body: Option<String>,
) -> Result<(HeaderMap, String), ApiError> {
    let mut csrf: Option<String> = None;
    for _ in 0..3 {
        let mut req = http
            .post(url)
            .header(COOKIE, cookie_header(cookie)?)
            .header(REFERER, "https://www.roblox.com/")
            .header("RBXAuthenticationNegotiation", "1");
        if let Some(t) = &csrf {
            req = req.header("X-CSRF-TOKEN", t.as_str());
        }
        req = match &body {
            Some(b) => req.header("Content-Type", "application/json").body(b.clone()),
            None => req.body(""),
        };
        let resp = req.send().await.map_err(network)?;
        let status = resp.status().as_u16();
        let headers = resp.headers().clone();
        if status == 403 {
            let token = headers.get("x-csrf-token").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
            match token {
                Some(t) if csrf.as_deref() != Some(t.as_str()) => {
                    csrf = Some(t);
                    continue;
                }
                _ => {
                    let detail = if csrf.is_some() {
                        "токен защиты (CSRF) не принят"
                    } else {
                        "доступ запрещён"
                    };
                    return Err(ApiError::Forbidden { detail: detail.into() });
                }
            }
        }
        if !(200..300).contains(&status) {
            return Err(status_error(status, &headers));
        }
        let text = resp.text().await.map_err(network)?;
        return Ok((headers, text));
    }
    Err(ApiError::Forbidden { detail: "токен защиты (CSRF) не принят".into() })
}

/// One-time authentication ticket for the `roblox-player:` URI (auth.roblox.com).
pub async fn auth_ticket(http: &reqwest::Client, cookie: &Secret) -> Result<Secret, ApiError> {
    let (headers, _) = post_with_csrf(http, cookie, "https://auth.roblox.com/v1/authentication-ticket/", None).await?;
    let ticket = headers
        .get("rbx-authentication-ticket")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty())
        .ok_or(ApiError::BadResponse { detail: "нет заголовка с тикетом".into() })?;
    Ok(Secret::new(ticket.to_string()))
}

/// Resolves a `roblox.com/share?code=...&type=Server` link to (placeId, linkCode).
pub async fn resolve_share_link(http: &reqwest::Client, cookie: &Secret, code: &str) -> Result<(u64, String), ApiError> {
    let body = serde_json::json!({ "linkId": code, "linkType": "Server" }).to_string();
    let (_, text) = post_with_csrf(http, cookie, "https://apis.roblox.com/sharelinks/v1/resolve-link", Some(body)).await?;
    let v = json(&text)?;
    let data = v
        .get("privateServerInviteData")
        .ok_or(ApiError::BadResponse { detail: "ссылка не ведёт на приватный сервер или устарела".into() })?;
    let place = data.get("placeId").and_then(|x| x.as_u64()).ok_or(ApiError::BadResponse { detail: "нет placeId".into() })?;
    let link = data.get("linkCode").and_then(|x| x.as_str()).ok_or(ApiError::BadResponse { detail: "нет linkCode".into() })?;
    Ok((place, link.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_allow_list() {
        assert!(is_allowed_host("auth.roblox.com"));
        assert!(is_allowed_host("tr.rbxcdn.com"));
        assert!(is_allowed_host("ROBLOX.com"));
        assert!(!is_allowed_host("roblox.com.evil.io"));
        assert!(!is_allowed_host("evilroblox.com"));
    }

    #[test]
    fn status_mapping() {
        let mut h = HeaderMap::new();
        assert_eq!(status_error(401, &h), ApiError::CookieExpired);
        assert_eq!(status_error(429, &h), ApiError::RateLimited { retry_after_secs: 15 });
        h.insert(RETRY_AFTER, HeaderValue::from_static("42"));
        assert_eq!(status_error(429, &h), ApiError::RateLimited { retry_after_secs: 42 });
        assert_eq!(status_error(500, &h), ApiError::Http { status: 500 });
    }

    #[test]
    fn user_parsing() {
        let v: serde_json::Value = serde_json::from_str(r#"{"id":1,"name":"bee","displayName":"Бзз"}"#).unwrap();
        let u = parse_user(&v).unwrap();
        assert_eq!((u.id, u.name.as_str(), u.display_name.as_str()), (1, "bee", "Бзз"));
        assert!(parse_user(&serde_json::json!({})).is_err());
    }

    #[test]
    fn cookie_header_is_sensitive() {
        let v = cookie_header(&Secret::new("abc".into())).unwrap();
        assert!(v.is_sensitive());
        assert!(!format!("{:?}", v).contains("abc"));
    }
}
