//! The session cookie, with the attributes of today's.

use http::{HeaderMap, HeaderValue, header};

use crate::config::Config;
use crate::session::SESSION_COOKIE;

/// The value of a cookie of the request.
pub fn get<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

/// `Set-Cookie` that keeps the session until `expires_at`.
pub fn keep_session(config: &Config, token: &str, expires_at: i64) -> Option<HeaderValue> {
    let max_age = (expires_at - crate::now_ms()).max(0) / 1000;
    set(config, SESSION_COOKIE, token, max_age)
}

/// `Set-Cookie` that ends it.
pub fn end_session(config: &Config) -> Option<HeaderValue> {
    set(config, SESSION_COOKIE, "", 0)
}

/// `Set-Cookie` of any other name; an empty `value` with 0 seconds ends it.
pub fn set(config: &Config, name: &str, value: &str, max_age: i64) -> Option<HeaderValue> {
    // Over plain http a browser drops a cookie with `Secure`: the sign-in
    // succeeds and the next request is anonymous again.
    let secure = if config.cookie_secure { "; Secure" } else { "" };
    let cookie = format!("{name}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax{secure}");
    HeaderValue::from_str(&cookie).ok()
}
