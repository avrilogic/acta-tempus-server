//! The address of an organisation, `<slug>.<host>` (specs/020): a slug is a
//! name in the DNS.

/// Names in front of the host that no organisation gets: the app itself, and
/// what a domain usually has there or what looks official.
const RESERVED: [&str; 36] = [
    "account",
    "accounts",
    "acta-tempus",
    "actatempus",
    "admin",
    "api",
    "app",
    "auth",
    "autoconfig",
    "autodiscover",
    "billing",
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
    "pay",
    "register",
    "security",
    "shop",
    "signin",
    "signup",
    "smtp",
    "sso",
    "static",
    "status",
    "support",
    "webmail",
    "website",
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

/// Lower case, with one dash for everything that is no letter from a to z and
/// no digit; 48 characters at most. Letters with a mark become what people write
/// without them.
pub fn to_slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            'ä' | 'æ' => "ae",
            'ö' | 'ø' | 'œ' => "oe",
            'ü' => "ue",
            'ß' => "ss",
            'à' | 'á' | 'â' | 'ã' | 'å' | 'ą' => "a",
            'ç' | 'ć' | 'č' => "c",
            'è' | 'é' | 'ê' | 'ë' | 'ę' | 'ě' => "e",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'ł' => "l",
            'ñ' | 'ń' => "n",
            'ò' | 'ó' | 'ô' | 'õ' => "o",
            'ś' | 'š' => "s",
            'ù' | 'ú' | 'û' => "u",
            'ź' | 'ż' | 'ž' => "z",
            c if c.is_ascii_lowercase() || c.is_ascii_digit() => {
                slug.push(c);
                continue;
            }
            // An apostrophe belongs to its word.
            '\'' | '’' => continue,
            _ => {
                if !slug.is_empty() && !slug.ends_with('-') {
                    slug.push('-');
                }
                continue;
            }
        };
        slug.push_str(plain);
    }
    slug.truncate(48);
    slug.truncate(slug.trim_end_matches('-').len());
    slug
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
        assert!(RESERVED.is_sorted());
    }

    #[test]
    fn from_a_name() {
        for (name, slug) in [
            ("  Müller & Söhne GmbH! ", "mueller-soehne-gmbh"),
            ("Café “Chez l'Ami”", "cafe-chez-lami"),
            ("STRAẞE 7", "strasse-7"),
            ("東京", ""),
            ("???", ""),
        ] {
            assert_eq!(to_slug(name), slug, "{name}");
        }
        assert_eq!(to_slug(&"abc".repeat(40)).len(), 48);
        assert_eq!(to_slug(&format!("{} b", "a".repeat(47))), "a".repeat(47));
    }
}
