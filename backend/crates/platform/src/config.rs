//! Every runtime setting, read in one place and checked at start: from the
//! environment, then from `config.env` in the data directory, else what [`Defaults`]
//! says.

use std::path::{Path, PathBuf};

use acta_rules::i18n::Text;

use crate::{Error, Result, db, settings_file};

/// Characters of a key that somebody makes up: nobody guesses 32 random ones.
const LEAST_KEY: usize = 32;

#[derive(Clone, Debug)]
pub struct Config {
    pub production: bool,
    /// Uploads, backups and, unless another one is named, the database.
    pub data_dir: PathBuf,
    /// `postgres://…`, or `sqlite:` and a file, for one process.
    pub database_url: String,
    pub database_pool_max: u32,
    pub migrate_on_start: bool,
    /// Day boundaries and cron slots follow this zone.
    pub time_zone: String,
    pub host: String,
    pub port: u16,
    /// Public address, e.g. `https://acta-tempus.example.com`; empty in development.
    pub origin: String,
    /// Other origins allowed to send writing requests.
    pub trusted_origins: Vec<String>,
    pub cookie_secure: bool,
    pub demo_seed: bool,
    pub storage: Storage,
    /// Header with the client's address set by the proxy, e.g. `x-forwarded-for`.
    pub address_header: Option<String>,
    /// How many proxies append to it (`XFF_DEPTH` of adapter-node).
    pub xff_depth: usize,
    /// Hosts with the app at `app.` in front of them and the organisations at
    /// `<slug>.`. Empty: every host is the app.
    pub site_hosts: Vec<String>,
    pub mcp_hosts: Vec<String>,
    pub mcp_origins: Vec<String>,
    pub mcp_requests_per_minute: i32,
    pub mcp_writes_per_day: i64,
    pub mcp_reports_per_day: i64,
    /// Forward reports to postgate; `None` unless URL and key are both set.
    pub postgate: Option<Postgate>,
    /// Sends codes for the sign-up and for a forgotten password; `None` without
    /// `SMTP_HOST` (specs/023).
    pub mail: Option<Mail>,
    /// Where the seats of an organisation are managed, with `{org}` and `{slug}`
    /// to fill in (specs/023 FR-008).
    pub seats_url: Option<String>,
    /// The imprint and the privacy statement of whoever runs this (specs/024 FR-011).
    pub imprint_url: Option<String>,
    pub privacy_url: Option<String>,
    /// What that page and this program share, so that it can set the seats
    /// (docu/seats.md). `None`: `seats_url` is a link and nothing more.
    pub seats_key: Option<Secret>,
    /// Seals what the database keeps for organisations (specs/020 FR-007).
    /// `None`: they cannot have a provider of their own.
    pub secret_key: Option<Secret>,
    /// The provider everybody can sign in with; `None` without `OIDC_ISSUER`.
    pub oidc: Option<Oidc>,
}

/// An OpenID Connect provider of the installation.
#[derive(Clone, Debug)]
pub struct Oidc {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: Secret,
    /// What the button says: "Weiter mit …".
    pub label: String,
}

/// A text that cannot be printed.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    /// The text itself, for whoever has to send or compare it.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl<T: Into<String>> From<T> for Secret {
    fn from(text: T) -> Self {
        Self(text.into())
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

#[derive(Clone)]
pub struct Mail {
    pub host: String,
    pub port: u16,
    pub tls: MailTls,
    /// Name and password, a secret; `None` for a server that asks for none.
    pub login: Option<(String, String)>,
    /// The sender: `name@example.com` or `ActaTempus <name@example.com>`.
    pub from: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailTls {
    /// Begins without TLS and refuses to go on without it.
    StartTls,
    Tls,
    /// Only for a server on the same machine or network.
    Off,
}

#[derive(Clone, Debug)]
pub enum Storage {
    /// Root directory, shared by all replicas.
    Fs {
        path: PathBuf,
    },
    S3(S3),
}

#[derive(Clone)]
pub struct S3 {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    pub force_path_style: bool,
    /// Key prefix, so several installations can share one bucket.
    pub prefix: String,
}

#[derive(Clone)]
pub struct Postgate {
    pub url: String,
    /// A secret: never logged, never sent to a browser.
    pub key: String,
}

impl std::fmt::Debug for S3 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "S3 {{ endpoint: {:?}, bucket: {:?}, .. }}", self.endpoint, self.bucket)
    }
}

impl std::fmt::Debug for Mail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Mail {{ host: {:?}, from: {:?}, .. }}", self.host, self.from)
    }
}

impl std::fmt::Debug for Postgate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Postgate {{ url: {:?}, .. }}", self.url)
    }
}

/// What holds where nobody has set anything. A program made for use is in
/// production; on Windows, where it stands alone without a proxy, only this
/// computer reaches it and a session needs no TLS.
#[derive(Clone, Debug)]
pub struct Defaults {
    pub data_dir: PathBuf,
    pub production: bool,
    pub host: &'static str,
    pub cookie_secure: bool,
}

impl Defaults {
    pub fn of_this_program() -> Self {
        let production = !cfg!(debug_assertions);
        Self {
            data_dir: default_data_dir(),
            production,
            host: if cfg!(windows) { "localhost" } else { "0.0.0.0" },
            cookie_secure: !cfg!(windows),
        }
    }
}

fn default_data_dir() -> PathBuf {
    if cfg!(windows) {
        let folder = |name: &str| std::env::var_os(name).map(|root| Path::new(&root).join("ActaTempus"));
        // The installed copy belongs to the service.
        let program = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned));
        let installed = program.is_some() && program == folder("ProgramFiles");
        return folder(if installed { "ProgramData" } else { "LOCALAPPDATA" })
            .unwrap_or_else(|| PathBuf::from("."));
    }
    // The volume of the container.
    let volume = Path::new("/data");
    if volume.exists() { volume.to_owned() } else { PathBuf::from(".") }
}

impl Config {
    /// The settings of this program where it runs.
    pub fn load() -> Result<Self> {
        let env = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
        let defaults = Defaults::of_this_program();
        let folder = env("DATA_DIR").map_or_else(|| defaults.data_dir.clone(), PathBuf::from);
        let mut file = settings_file::read(&folder)?;
        // On a computer of its own the days are those of the computer. Written
        // down with the first start: a zone changed later would move them.
        if cfg!(windows) && env("DATABASE_URL").or_else(|| env("TZ")).is_none() && !file.contains_key("TZ") {
            let system = jiff::tz::TimeZone::system();
            if let Some(zone) = system.iana_name() {
                settings_file::set(&folder, &[("TZ", zone)])?;
                file.insert("TZ".to_owned(), zone.to_owned());
            }
        }
        Self::read(&|name| env(name).or_else(|| file.get(name).cloned()), &defaults)
    }

    /// Fails with every problem at once.
    pub fn read(env: &dyn Fn(&str) -> Option<String>, defaults: &Defaults) -> Result<Self> {
        let get = |name: &str| env(name).unwrap_or_default();
        let mut problems = Vec::new();

        let production = match get("NODE_ENV").as_str() {
            "" => defaults.production,
            named => named == "production",
        };
        let origin = get("ORIGIN").trim_end_matches('/').to_owned();
        let data_dir = Some(get("DATA_DIR")).filter(|d| !d.is_empty()).map(PathBuf::from);
        let data_dir = data_dir.unwrap_or_else(|| defaults.data_dir.clone());
        // Without a database there is one in a file, for this process alone.
        let own_database = || format!("sqlite:{}", data_dir.join("acta-tempus.db").display());
        let database_url =
            Some(get("DATABASE_URL")).filter(|url| !url.is_empty()).unwrap_or_else(own_database);
        let database = db::Kind::of(&database_url);
        if database.is_none() {
            problems.push("DATABASE_URL must be a postgres:// address or sqlite: and a file".to_owned());
        }
        let time_zone = or(get("TZ"), "Europe/Berlin");
        if crate::zone::Zone::new(&time_zone).is_err() {
            problems.push(format!("TZ \"{time_zone}\" is not a valid IANA time zone"));
        }

        let storage = match get("STORAGE_DRIVER").as_str() {
            "" | "fs" => {
                let path = Some(get("STORAGE_PATH")).filter(|p| !p.is_empty());
                Storage::Fs { path: path.map_or_else(|| data_dir.join("uploads"), PathBuf::from) }
            }
            "s3" => {
                let endpoint = get("S3_ENDPOINT").trim_end_matches('/').to_owned();
                let prefix = get("S3_PREFIX").trim_end_matches('/').to_owned();
                let s3 = S3 {
                    // Self-hosted S3 (RustFS, Garage, MinIO, SeaweedFS) wants path-style URLs.
                    force_path_style: flag(&get("S3_FORCE_PATH_STYLE"), !endpoint.is_empty()),
                    endpoint,
                    region: or(get("S3_REGION"), "us-east-1"),
                    bucket: get("S3_BUCKET"),
                    access_key_id: get("S3_ACCESS_KEY_ID"),
                    secret_access_key: get("S3_SECRET_ACCESS_KEY"),
                    prefix: if prefix.is_empty() { prefix } else { prefix + "/" },
                };
                for (name, value) in [
                    ("S3_BUCKET", &s3.bucket),
                    ("S3_ACCESS_KEY_ID", &s3.access_key_id),
                    ("S3_SECRET_ACCESS_KEY", &s3.secret_access_key),
                ] {
                    if value.is_empty() {
                        problems.push(format!("{name} is required with STORAGE_DRIVER=s3"));
                    }
                }
                Storage::S3(s3)
            }
            other => {
                problems.push(format!("STORAGE_DRIVER must be \"fs\" or \"s3\", got \"{other}\""));
                Storage::Fs { path: PathBuf::new() }
            }
        };

        let url = get("POSTGATE_URL").trim().trim_end_matches('/').to_owned();
        let key = get("POSTGATE_KEY").trim().to_owned();
        let postgate = (!url.is_empty() && !key.is_empty()).then_some(Postgate { url, key });
        if let Some(p) = &postgate
            && !(p.url.starts_with("http://") || p.url.starts_with("https://"))
        {
            problems.push("POSTGATE_URL must start with http:// or https://".to_owned());
        }

        let mail = mail(&get, &mut problems);
        let mut page = |name: &str| {
            let url = Some(get(name).trim().to_owned()).filter(|url| !url.is_empty());
            if url.as_ref().is_some_and(|url| !(url.starts_with("http://") || url.starts_with("https://"))) {
                problems.push(format!("{name} must start with http:// or https://"));
            }
            url
        };
        let (seats_url, imprint_url, privacy_url) =
            (page("SEATS_URL"), page("IMPRINT_URL"), page("PRIVACY_URL"));
        let mut key = |name: &str| {
            let key = Some(get(name).trim().to_owned()).filter(|key| !key.is_empty()).map(Secret);
            if key.as_ref().is_some_and(|key| key.reveal().len() < LEAST_KEY) {
                problems.push(format!("{name} needs at least {LEAST_KEY} characters"));
            }
            key
        };
        let (seats_key, secret_key) = (key("SEATS_KEY"), key("SECRET_KEY"));
        if seats_key.is_some() && seats_url.is_none() {
            problems.push("SEATS_KEY belongs to SEATS_URL".to_owned());
        }
        let oidc = oidc(&get, &mut problems);
        if oidc.is_some() && origin.is_empty() {
            problems.push("OIDC_ISSUER needs ORIGIN, the address people come back to".to_owned());
        }

        let site_hosts = list(&get("SITE_HOSTS"));
        let mut mcp_hosts = list(&get("MCP_HOSTS"));
        if mcp_hosts.is_empty() {
            mcp_hosts = vec!["localhost".into(), "127.0.0.1".into(), "::1".into()];
        }
        for host in site_hosts.iter().flat_map(|host| [host.clone(), format!("app.{host}")]) {
            if !mcp_hosts.contains(&host) {
                mcp_hosts.push(host);
            }
        }
        let config = Config {
            production,
            // Several processes of a deployment leave it to one of them.
            migrate_on_start: flag(&get("MIGRATE_ON_START"), database == Some(db::Kind::Sqlite)),
            data_dir,
            database_url,
            database_pool_max: positive(&get("DATABASE_POOL_MAX"), 10),
            time_zone,
            host: or(get("HOST"), defaults.host),
            port: get("PORT").parse().unwrap_or(3000),
            cookie_secure: flag(
                &get("COOKIE_SECURE"),
                match origin.as_str() {
                    "" => production && defaults.cookie_secure,
                    origin => origin.starts_with("https://"),
                },
            ),
            origin,
            trusted_origins: get("TRUSTED_ORIGINS")
                .split(',')
                .map(|o| o.trim().to_owned())
                .filter(|o| !o.is_empty())
                .collect(),
            demo_seed: !production || flag(&get("ALLOW_DEMO_SEED"), false),
            storage,
            address_header: Some(get("ADDRESS_HEADER").to_lowercase()).filter(|h| !h.is_empty()),
            xff_depth: positive(&get("XFF_DEPTH"), 1),
            site_hosts,
            mcp_hosts,
            mcp_origins: list(&get("MCP_ORIGINS")),
            mcp_requests_per_minute: positive(&get("MCP_REQUESTS_PER_MINUTE"), 120),
            mcp_writes_per_day: positive(&get("MCP_WRITES_PER_DAY"), 500),
            mcp_reports_per_day: positive(&get("MCP_REPORTS_PER_DAY"), 20),
            postgate,
            mail,
            seats_url,
            imprint_url,
            privacy_url,
            seats_key,
            secret_key,
            oidc,
        };
        if problems.is_empty() {
            Ok(config)
        } else {
            Err(Error::invalid(Text::fixed(format!(
                "Invalid configuration:\n  - {}",
                problems.join("\n  - ")
            ))))
        }
    }
}

/// All of it or nothing; whether the address works shows the first sign-in.
fn oidc(get: &dyn Fn(&str) -> String, problems: &mut Vec<String>) -> Option<Oidc> {
    let text = |name: &str| get(name).trim().to_owned();
    let issuer = text("OIDC_ISSUER").trim_end_matches('/').to_owned();
    if issuer.is_empty() {
        return None;
    }
    let (client_id, client_secret) = (text("OIDC_CLIENT_ID"), text("OIDC_CLIENT_SECRET"));
    for (name, value) in [("OIDC_CLIENT_ID", &client_id), ("OIDC_CLIENT_SECRET", &client_secret)] {
        if value.is_empty() {
            problems.push(format!("{name} is required with OIDC_ISSUER"));
        }
    }
    let host = url::Url::parse(&issuer).ok().and_then(|url| url.host_str().map(str::to_owned));
    if host.is_none() {
        problems.push("OIDC_ISSUER must be an address like https://id.example.com".to_owned());
    }
    let label = Some(text("OIDC_LABEL")).filter(|label| !label.is_empty()).or(host).unwrap_or_default();
    Some(Oidc { issuer, client_id, client_secret: Secret(client_secret), label })
}

fn mail(get: &dyn Fn(&str) -> String, problems: &mut Vec<String>) -> Option<Mail> {
    let host = get("SMTP_HOST").trim().to_owned();
    if host.is_empty() {
        return None;
    }
    let (tls, usual) = match get("SMTP_TLS").to_lowercase().as_str() {
        "" | "starttls" => (MailTls::StartTls, 587),
        "tls" => (MailTls::Tls, 465),
        "off" => (MailTls::Off, 25),
        other => {
            problems.push(format!("SMTP_TLS must be \"starttls\", \"tls\" or \"off\", got \"{other}\""));
            (MailTls::StartTls, 587)
        }
    };
    let (user, password) = (get("SMTP_USER"), get("SMTP_PASSWORD"));
    if user.is_empty() != password.is_empty() {
        problems.push("SMTP_USER and SMTP_PASSWORD belong together".to_owned());
    }
    // Most mailboxes are named like their address.
    let from = Some(get("MAIL_FROM")).filter(|from| !from.is_empty());
    let from =
        from.or_else(|| user.contains('@').then(|| format!("ActaTempus <{user}>"))).unwrap_or_default();
    if crate::mail::sender(&from).is_none() {
        problems.push("MAIL_FROM must be an address, e.g. ActaTempus <no-reply@example.com>".to_owned());
    }
    let login = (!user.is_empty()).then_some((user, password));
    Some(Mail { host, port: positive(&get("SMTP_PORT"), usual), tls, login, from })
}

fn or(value: String, fallback: &str) -> String {
    if value.is_empty() { fallback.to_owned() } else { value }
}

fn flag(value: &str, fallback: bool) -> bool {
    if value.is_empty() { fallback } else { value == "1" || value.eq_ignore_ascii_case("true") }
}

fn list(value: &str) -> Vec<String> {
    value.split(',').map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty()).collect()
}

/// A positive number, cut to a whole one; anything else is the fallback.
fn positive<T: TryFrom<u32>>(value: &str, fallback: T) -> T {
    let n = value.trim().parse::<f64>().ok().filter(|n| *n >= 1.0 && *n <= f64::from(i32::MAX));
    // In range by the filter, so the cast only cuts the fraction.
    n.and_then(|n| T::try_from(n as u32).ok()).unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: Defaults =
        Defaults { data_dir: PathBuf::new(), production: false, host: "0.0.0.0", cookie_secure: true };

    fn read(vars: &[(&str, &str)]) -> Result<Config> {
        read_with(vars, &SERVER)
    }

    fn read_with(vars: &[(&str, &str)], defaults: &Defaults) -> Result<Config> {
        let vars: Vec<(String, String)> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Config::read(&|name| vars.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()), defaults)
    }

    #[test]
    fn without_a_database_there_is_a_file() {
        let alone =
            Defaults { data_dir: "home".into(), production: true, host: "127.0.0.1", cookie_secure: false };
        let config = read_with(&[], &alone).unwrap();
        let file = db::sqlite::file(&config.database_url).unwrap();
        assert_eq!(file, Path::new("home").join("acta-tempus.db"));
        assert!(config.migrate_on_start && !config.demo_seed && !config.cookie_secure);
        let server =
            read_with(&[("DATABASE_URL", "postgres://x"), ("ORIGIN", "https://a.test")], &alone).unwrap();
        assert!(!server.migrate_on_start && server.cookie_secure);
        assert!(matches!(server.storage, Storage::Fs { path } if path == Path::new("home").join("uploads")));
    }

    #[test]
    fn a_site_brings_its_hosts_for_agents() {
        let db = ("DATABASE_URL", "postgres://x");
        let alone = read(&[db]).unwrap();
        assert!(alone.site_hosts.is_empty());
        assert_eq!(alone.mcp_hosts, ["localhost", "127.0.0.1", "::1"]);
        let site =
            read(&[db, ("SITE_HOSTS", "Acta.example"), ("MCP_HOSTS", "acta.example,old.example")]).unwrap();
        assert_eq!(site.site_hosts, ["acta.example"]);
        assert_eq!(site.mcp_hosts, ["acta.example", "old.example", "app.acta.example"]);
    }

    #[test]
    fn mail_needs_a_server_and_a_sender() {
        let db = ("DATABASE_URL", "postgres://x");
        assert!(read(&[db, ("MAIL_FROM", "a@b.test")]).unwrap().mail.is_none());
        let named = [("SMTP_HOST", "mx.test"), ("SMTP_USER", "no-reply@b.test"), ("SMTP_PASSWORD", "geheim")];
        let config = read(&[&[db], named.as_slice()].concat()).unwrap();
        let mail = config.mail.clone().unwrap();
        assert_eq!((mail.port, mail.tls), (587, MailTls::StartTls));
        assert_eq!(mail.from, "ActaTempus <no-reply@b.test>");
        assert!(!format!("{config:?}").contains("geheim"));
        for wrong in [("SMTP_TLS", "ssl"), ("SMTP_USER", "nora")] {
            assert!(read(&[db, ("SMTP_HOST", "mx.test"), ("MAIL_FROM", "a@b.test"), wrong]).is_err());
        }
        assert!(read(&[db, ("SMTP_HOST", "mx.test")]).is_err());
        assert!(read(&[db, ("SEATS_URL", "shop.test")]).is_err());
    }

    #[test]
    fn a_key_for_the_seats_is_long_and_stays_out_of_the_log() {
        let (db, url) = (("DATABASE_URL", "postgres://x"), ("SEATS_URL", "https://shop.test/seats"));
        let key = ("SEATS_KEY", "0123456789abcdef0123456789abcdef");
        let config = read(&[db, url, key]).unwrap();
        assert_eq!(config.seats_key.as_ref().map(Secret::reveal), Some(key.1));
        assert!(!format!("{config:?}").contains(key.1));
        assert!(read(&[db, key]).is_err());
        assert!(read(&[db, url, ("SEATS_KEY", "geheim")]).is_err());
    }

    #[test]
    fn a_provider_needs_everything_and_the_way_back() {
        let all = [
            ("DATABASE_URL", "postgres://x"),
            ("ORIGIN", "https://zeit.test"),
            ("OIDC_ISSUER", "https://id.test/"),
            ("OIDC_CLIENT_ID", "acta"),
            ("OIDC_CLIENT_SECRET", "geheim"),
        ];
        let oidc = read(&all).unwrap().oidc.unwrap();
        assert_eq!((oidc.issuer.as_str(), oidc.label.as_str()), ("https://id.test", "id.test"));
        assert!(!format!("{oidc:?}").contains("geheim"));
        for missing in [1, 3, 4] {
            let mut some = all.to_vec();
            some.remove(missing);
            assert!(read(&some).is_err(), "{}", all[missing].0);
        }
    }

    #[test]
    fn every_problem_at_once() {
        let settings = [("DATABASE_URL", "mysql://x"), ("STORAGE_DRIVER", "s3"), ("TZ", "Mars/Base")];
        let e = read(&settings).unwrap_err().to_string();
        for part in ["DATABASE_URL", "S3_BUCKET", "S3_SECRET_ACCESS_KEY", "Mars/Base"] {
            assert!(e.contains(part), "{part} in {e}");
        }
    }

    #[test]
    fn the_secure_flag_follows_the_origin() {
        let db = ("DATABASE_URL", "postgres://x");
        assert!(read(&[db, ("ORIGIN", "https://a.test")]).unwrap().cookie_secure);
        assert!(!read(&[db, ("ORIGIN", "http://a.test"), ("NODE_ENV", "production")]).unwrap().cookie_secure);
        assert!(read(&[db, ("NODE_ENV", "production")]).unwrap().cookie_secure);
        assert!(!read(&[db, ("NODE_ENV", "production"), ("COOKIE_SECURE", "0")]).unwrap().cookie_secure);
    }
}
