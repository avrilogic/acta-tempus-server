//! The host a request was sent to.
//!
//! In front of a host of `SITE_HOSTS` stand `app.`, the app, and `<slug>.`, the
//! organisations (specs/020).

use http::{HeaderMap, Uri, header};

/// `Host` as sent, with its port.
pub fn authority<'a>(headers: &'a HeaderMap, uri: &'a Uri) -> &'a str {
    headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .or_else(|| uri.authority().map(|a| a.as_str()))
        .unwrap_or_default()
}

/// `Host` without port, lower case; IPv6 without brackets.
pub fn name(headers: &HeaderMap, uri: &Uri) -> String {
    let host = authority(headers, uri);
    let name = match host.strip_prefix('[') {
        Some(ipv6) => ipv6.split(']').next(),
        None => host.split(':').next(),
    };
    name.unwrap_or_default().to_lowercase()
}

/// The one name in front of a site host: `nordlicht` of `nordlicht.<host>`.
pub fn in_front<'a>(name: &'a str, site_hosts: &[String]) -> Option<&'a str> {
    if site_hosts.iter().any(|site| site == name) {
        return None;
    }
    let (first, rest) = name.split_once('.')?;
    (!first.is_empty() && site_hosts.iter().any(|site| site == rest)).then_some(first)
}

/// Whether a call came to the app at `app.<host>`, with the organisations beside
/// it at `<slug>.<host>`.
pub fn is_app_host(headers: &HeaderMap, site_hosts: &[String]) -> bool {
    in_front(&name(headers, &Uri::default()), site_hosts) == Some("app")
}
