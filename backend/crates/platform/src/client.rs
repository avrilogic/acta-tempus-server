//! The caller's address, as adapter-node finds it: the header a trusted proxy
//! sets, else the peer of the connection.

use std::net::SocketAddr;

use connectrpc::RequestContext;
use http::HeaderMap;

use crate::config::Config;

pub fn address(config: &Config, headers: &HeaderMap, peer: Option<SocketAddr>) -> String {
    let named = config.address_header.as_deref().and_then(|name| {
        if name != "x-forwarded-for" {
            return Some(headers.get(name)?.to_str().ok()?.trim().to_owned());
        }
        // The last `xff_depth` entries were written by our own proxies; some of
        // them add a line of their own instead of extending the one there is.
        let lines: Vec<&str> =
            headers.get_all(name).iter().map(|v| v.to_str()).collect::<Result<_, _>>().ok()?;
        let list: Vec<&str> = lines.iter().flat_map(|line| line.split(',')).collect();
        list.len().checked_sub(config.xff_depth).map(|i| list[i].trim().to_owned())
    });
    named.or_else(|| peer.map(|p| p.ip().to_string())).unwrap_or_default()
}

/// The caller's address for a limit per caller; `None` when no header is named
/// for it: everybody behind an unknown proxy would share one.
pub fn known(config: &Config, ctx: &RequestContext) -> Option<String> {
    config.address_header.as_ref()?;
    Some(address(config, ctx.headers(), None)).filter(|address| !address.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Defaults;

    #[test]
    fn the_last_entry_counts_also_on_a_line_of_its_own() {
        let env = |name: &str| match name {
            "DATABASE_URL" => Some("postgres://x".to_owned()),
            "ADDRESS_HEADER" => Some("X-Forwarded-For".to_owned()),
            _ => None,
        };
        let config = Config::read(&env, &Defaults::of_this_program()).unwrap();
        let from = |lines: &[&str]| {
            let mut headers = HeaderMap::new();
            for line in lines {
                headers.append("x-forwarded-for", line.parse().unwrap());
            }
            address(&config, &headers, Some(([10, 0, 0, 1], 1).into()))
        };
        assert_eq!(from(&["6.6.6.6, 1.2.3.4"]), "1.2.3.4");
        assert_eq!(from(&["6.6.6.6", "1.2.3.4"]), "1.2.3.4");
        assert_eq!(from(&[]), "10.0.0.1");
    }
}
