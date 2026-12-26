//! The address of an organisation, `<slug>.<host>` (specs/020): a slug is a
//! name in the DNS.

/// Names in front of the host that no organisation gets: the app itself, and
/// what a domain usually has there or what looks official.
const RESERVED: [&str; 24] = [
    "admin",
    "api",
    "app",
    "auth",
    "autoconfig",
    "autodiscover",
    "cdn",
    "docs",
    "ftp",
    "help",
    "id",
    "imap",
    "login",
    "mail",
    "mcp",
    "ns1",
    "ns2",
    "smtp",
    "sso",
    "static",
    "status",
    "support",
    "webmail",
    "www",
];

/// 2 to 48 of a to z, 0 to 9 and dashes, none of them at an end. `xn--` begins
/// the names with other letters.
pub fn is_slug(slug: &str) -> bool {
    (2..=48).contains(&slug.len())
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !slug.starts_with("xn--")
        && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn is_reserved(slug: &str) -> bool {
    RESERVED.contains(&slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        for good in ["ab", "1-x", "a--b", &"a".repeat(48)] {
            assert!(is_slug(good), "{good}");
        }
        for bad in ["a", "-ab", "ab-", "aB", "a_b", "ä1", "a.b", "xn--4ca", &"a".repeat(49)] {
            assert!(!is_slug(bad), "{bad}");
        }
        assert!(is_reserved("app") && !is_reserved("nordlicht"));
    }
}
