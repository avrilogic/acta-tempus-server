//! Where a program is led back to once the person has allowed it (specs/024).

use url::{Host, Url};

/// Programs with a scheme of their own. Not any scheme: `javascript:` is one too.
const SCHEMES: [&str; 4] = ["cursor", "vscode", "vscode-insiders", "windsurf"];
const MAX_NAME: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// On the person's own computer.
    Here,
    /// A web site, by its host.
    Web(String),
}

/// `None` for an address nobody is led to.
pub fn place(uri: &str) -> Option<Place> {
    let url = Url::parse(uri).ok()?;
    if url.fragment().is_some() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    match url.scheme() {
        "https" => url.host_str().map(|host| Place::Web(host.to_owned())),
        "http" => is_loopback(&url).then_some(Place::Here),
        scheme => SCHEMES.contains(&scheme).then_some(Place::Here),
    }
}

fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// The address is the registered one. On the own computer the port may differ: a
/// program takes the one that is free (RFC 8252, 7.3).
pub fn is_registered(registered: &str, given: &str) -> bool {
    if registered == given {
        return true;
    }
    let (Ok(a), Ok(b)) = (Url::parse(registered), Url::parse(given)) else { return false };
    let local = |url: &Url| url.scheme() == "http" && is_loopback(url);
    local(&a) && local(&b) && place(given).is_some() && {
        let rest = |url: &Url| (url.host_str().map(str::to_owned), url.path().to_owned());
        rest(&a) == rest(&b) && a.query() == b.query()
    }
}

/// How a program or a computer calls itself, fit to be shown: on one line, without
/// signs that turn the direction of the text, and not too long.
pub fn shown_name(name: &str, max: usize) -> String {
    let odd = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let words: String = name.chars().map(|c| if odd(c) { ' ' } else { c }).collect();
    let mut shown = String::new();
    for c in words.split_whitespace().collect::<Vec<_>>().join(" ").chars() {
        if shown.encode_utf16().count() + c.len_utf16() > max.min(MAX_NAME) {
            break;
        }
        shown.push(c);
    }
    shown.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leads_to_web_sites_and_to_the_own_computer_only() {
        let web = |host: &str| Some(Place::Web(host.to_owned()));
        assert_eq!(place("https://claude.ai/api/mcp/auth_callback"), web("claude.ai"));
        assert_eq!(place("https://clаude.ai/x"), web("xn--clude-5ve.ai")); // a Cyrillic а
        for here in
            ["http://127.0.0.1:51234/callback", "http://localhost/cb", "http://[::1]:1/", "cursor://a/cb"]
        {
            assert_eq!(place(here), Some(Place::Here), "{here}");
        }
        for nowhere in [
            "http://claude.ai/cb",
            "http://localhost.evil.test/",
            "javascript:alert(1)",
            "data:text/html,x",
            "file:///c:/x",
            "https://a.test/#x",
            "https://claude.ai@evil.test/",
            "/callback",
            "",
        ] {
            assert_eq!(place(nowhere), None, "{nowhere}");
        }
    }

    #[test]
    fn only_the_port_of_the_own_computer_may_differ() {
        assert!(is_registered("http://localhost:1/cb", "http://localhost:2/cb"));
        assert!(is_registered("https://a.test/cb", "https://a.test/cb"));
        for (registered, given) in [
            ("https://a.test/cb", "https://a.test:8443/cb"),
            ("https://a.test/cb", "https://a.test/cb/.."),
            ("http://localhost:1/cb", "http://localhost:1/other"),
            ("http://localhost:1/cb", "http://localhost:1/cb?x=1"),
            ("http://localhost:1/cb", "http://127.0.0.1:1/cb"),
            ("http://localhost:1/cb", "http://a@localhost:1/cb"),
        ] {
            assert!(!is_registered(registered, given), "{given}");
        }
    }

    #[test]
    fn a_name_is_one_short_line() {
        assert_eq!(shown_name("  Claude\n Code\u{202e} ", 60), "Claude Code");
        assert_eq!(shown_name("\u{200b}", 60), "");
        assert_eq!(shown_name(&"ä".repeat(99), 99).chars().count(), 60);
        assert_eq!(shown_name("PC von 😀😀", 9), "PC von 😀");
    }
}
