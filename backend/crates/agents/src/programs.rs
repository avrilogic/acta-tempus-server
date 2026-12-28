//! Programs that a person connects by signing in instead of copying a key
//! (specs/024): Claude, ChatGPT, ActaTempus Desktop. This is the authorization server
//! of OAuth 2.1 for them, with PKCE and for public clients only.
//!
//! What a program gets is a key like one made by hand ([`crate::api_keys`]), which
//! remembers where the program is. So everything that hangs on a key holds for it too:
//! rights, window, history, undo, revoking.
//!
//! Nothing is kept until somebody has said yes. The id of a program holds what it said
//! about itself; it proves nothing and need not, since anybody may introduce a program.
//! What protects the person is the page that says where the program leads back to.

use std::time::Duration;

use acta_platform::config::Config;
use acta_platform::{Actor, App, Error, Result, db, host, now_ms, tickets};
use acta_rules::agent::program::{Place, is_registered, place, shown_name};
use acta_rules::i18n::Text;
use acta_rules::text;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use http::{HeaderMap, Uri};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use url::Url;

use crate::api_keys::{
    ApiKeyScope, Approved, PERSONAL_CEILING, UNUSED_DAYS, approve, has_room, make_key, normalize_scopes,
    parse_key, verify_key,
};

/// ActaTempus Desktop introduces itself with this and nothing else.
pub const DESKTOP: &str = "acta-tempus-desktop";
/// What its connection is called unless the person names it otherwise, with the
/// computer behind it.
pub const DESKTOP_NAME: &str = "ActaTempus Desktop";
const DESKTOP_REDIRECT: &str = "http://127.0.0.1/callback";
/// The page of the web app where the person says yes or no.
pub const PAGE: &str = "/allow";

const CLIENT_PREFIX: &str = "prg_";
const MAX_REDIRECTS: usize = 10;
/// It travels in an address, which must not get too long for a proxy.
const MAX_CLIENT_ID: usize = 3000;
const MAX_STATE: usize = 2000;
const CODE: &str = "program-code";
const CODE_TIME: Duration = Duration::from_secs(5 * 60);

/// A refusal for a program, as OAuth words it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub code: &'static str,
    pub description: String,
}

fn refused<T>(code: &'static str, description: &str) -> std::result::Result<T, Refused> {
    Err(Refused { code, description: description.to_owned() })
}

/// A program as it introduced itself.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Client {
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "r")]
    pub redirects: Vec<String>,
}

/// Takes in what a program says about itself and returns its id (RFC 7591).
pub fn introduce(name: &str, redirects: Vec<String>) -> std::result::Result<(String, Client), Refused> {
    if redirects.is_empty() || redirects.len() > MAX_REDIRECTS {
        return refused("invalid_redirect_uri", "one to ten redirect_uris are needed");
    }
    if redirects.iter().any(|uri| place(uri).is_none()) {
        return refused("invalid_redirect_uri", "redirect_uris must be https or on the own computer");
    }
    let name = shown_name(name, usize::MAX);
    let client = Client { name: if name.is_empty() { "Agent".to_owned() } else { name }, redirects };
    let content = serde_json::to_vec(&client).unwrap_or_default();
    let id = format!("{CLIENT_PREFIX}{}", URL_SAFE_NO_PAD.encode(content));
    if id.len() > MAX_CLIENT_ID {
        return refused("invalid_client_metadata", "the redirect_uris are too long");
    }
    Ok((id, client))
}

fn client_of(id: &str) -> Option<Client> {
    if id == DESKTOP {
        let redirects = vec![DESKTOP_REDIRECT.to_owned()];
        return Some(Client { name: DESKTOP_NAME.to_owned(), redirects });
    }
    let content = URL_SAFE_NO_PAD.decode(id.strip_prefix(CLIENT_PREFIX)?).ok()?;
    let said: Client = serde_json::from_slice(&content).ok()?;
    // Read as strictly as it is written: the id may be made up.
    introduce(&said.name, said.redirects).ok().map(|(_, client)| client)
}

/// The address of the authorization server: that of the app.
pub fn issuer(config: &Config, headers: &HeaderMap, uri: &Uri) -> String {
    if config.origin.is_empty() {
        return format!("http://{}", host::authority(headers, uri));
    }
    config.origin.trim_end_matches('/').to_owned()
}

/// What a program sends along with the person (RFC 6749, 7636, 8707).
#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub client_id: String,
    pub redirect_uri: String,
    pub response_type: String,
    pub code_challenge: String,
    pub code_challenge_method: String,
    /// Rights with blanks between them; without a known one: all.
    pub scope: String,
    pub state: String,
    /// The address of the MCP service that the program wants to use.
    pub resource: String,
    /// What the computer is called; ActaTempus Desktop says so.
    pub device: String,
}

/// What the person is asked about.
#[derive(Clone, Debug)]
pub struct Program {
    pub name: String,
    pub place: Place,
    /// The rights it asks for.
    pub scopes: Vec<ApiKeyScope>,
    /// Those that are on until the person says otherwise.
    pub suggested: Vec<ApiKeyScope>,
    /// Where a no leads.
    pub refuse_url: String,
}

fn is_ours(config: &Config, resource: &str) -> bool {
    let Ok(url) = Url::parse(resource) else { return false };
    let name = url.host_str().unwrap_or_default().trim_matches(['[', ']']).to_lowercase();
    config.mcp_hosts.contains(&name) && matches!(url.path().trim_end_matches('/'), "" | "/mcp")
}

/// Whether it may be asked at all. The person sees the refusals, not the program: as
/// long as its address is in doubt nobody is led there.
pub fn look_at(config: &Config, ask: &Ask, issuer: &str) -> Result<Program> {
    let again = |de: &str, en: &str| {
        Err(Error::invalid(text!(
            "{de} Verbinde das Programm dort bitte noch einmal.",
            "{en} Please connect the program there once more."
        )))
    };
    let Some(client) = client_of(&ask.client_id) else {
        return again("ActaTempus kennt dieses Programm nicht.", "ActaTempus does not know this program.");
    };
    let registered = client.redirects.iter().any(|uri| is_registered(uri, &ask.redirect_uri));
    let Some(place) = place(&ask.redirect_uri).filter(|_| registered) else {
        return again(
            "Das Programm nennt eine andere Adresse als bei seiner Anmeldung.",
            "The program names another address than when it introduced itself.",
        );
    };
    let is_challenge = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    if ask.response_type != "code"
        || ask.code_challenge_method != "S256"
        || ask.code_challenge.len() != 43
        || !ask.code_challenge.bytes().all(is_challenge)
        || ask.state.len() > MAX_STATE
    {
        return again(
            "Die Anfrage des Programms ist unvollständig.",
            "The request of the program is not complete.",
        );
    }
    if !ask.resource.is_empty() && !is_ours(config, &ask.resource) {
        return again(
            "Das Programm fragt nach einem anderen Dienst.",
            "The program asks for another service.",
        );
    }
    let desktop = ask.client_id == DESKTOP;
    let asked: Vec<&str> = ask.scope.split_whitespace().filter(|s| ApiKeyScope::parse(s).is_some()).collect();
    let scopes = if asked.is_empty() { ApiKeyScope::ALL.to_vec() } else { normalize_scopes(&asked) };
    let suggested = scopes.iter().copied().filter(|scope| match scope {
        ApiKeyScope::Read | ApiKeyScope::Describe | ApiKeyScope::Book => true,
        ApiKeyScope::Clock => desktop,
        ApiKeyScope::Computer | ApiKeyScope::Masterdata => false,
    });
    let device = shown_name(&ask.device, 38);
    Ok(Program {
        name: if desktop && !device.is_empty() { format!("{} ({device})", client.name) } else { client.name },
        place,
        suggested: suggested.collect(),
        scopes,
        refuse_url: back(ask, issuer, ("error", "access_denied"))?,
    })
}

/// The way back to the program, with an answer for it.
fn back(ask: &Ask, issuer: &str, (name, value): (&str, &str)) -> Result<String> {
    let mut url = Url::parse(&ask.redirect_uri)?;
    url.query_pairs_mut().append_pair(name, value);
    if !ask.state.is_empty() {
        url.query_pairs_mut().append_pair("state", &ask.state);
    }
    // So that a program with several servers knows which one answers (RFC 9207).
    url.query_pairs_mut().append_pair("iss", issuer);
    Ok(url.into())
}

/// What was allowed, until the program fetches it.
#[derive(Serialize, Deserialize)]
struct Promise {
    key: Approved,
    /// As in [`crate::api_keys::KeyRow::program`].
    program: String,
    client_id: String,
    redirect_uri: String,
    code_challenge: String,
}

/// What the person says yes to.
pub struct Yes<'a> {
    /// Tells several connections of one program apart, one for each computer say.
    pub name: &'a str,
    pub org_id: &'a str,
    pub scopes: &'a [ApiKeyScope],
}

/// The person says yes. Returns the way back to the program.
pub async fn allow(app: &App, me: &Actor, ask: &Ask, yes: Yes<'_>, issuer: &str) -> Result<String> {
    let program = look_at(&app.config, ask, issuer)?;
    if yes.scopes.iter().any(|scope| !program.scopes.contains(scope)) {
        return Err(Error::invalid(Text::new("Ungültige Eingabe.", "Invalid input.")));
    }
    has_room(&mut app.db.acquire().await?, &me.id).await?;
    let window = |days: i32| Ok((days.min(PERSONAL_CEILING), false));
    let key = approve(app, me, yes.name, yes.org_id, yes.scopes, |org| window(org.ceiling)).await?;
    let promise = Promise {
        key,
        program: match program.place {
            Place::Here => String::new(),
            Place::Web(host) => host,
        },
        client_id: ask.client_id.clone(),
        redirect_uri: ask.redirect_uri.clone(),
        code_challenge: ask.code_challenge.clone(),
    };
    let code = tickets::issue(&app.db, CODE, &promise, CODE_TIME).await?;
    back(ask, issuer, ("code", &code))
}

/// What a program sends to get what was allowed.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Fetch {
    pub grant_type: String,
    pub code: String,
    pub client_id: String,
    pub redirect_uri: String,
    pub code_verifier: String,
}

/// What it gets.
#[derive(Serialize)]
pub struct Granted {
    /// A key of [`crate::api_keys`].
    pub access_token: String,
    pub token_type: &'static str,
    pub scope: String,
}

/// Hands out the key, once per code.
pub async fn fetch(app: &App, fetch: &Fetch) -> Result<std::result::Result<Granted, Refused>> {
    if fetch.grant_type != "authorization_code" {
        return Ok(refused("unsupported_grant_type", "only authorization_code"));
    }
    let promise: Option<Promise> = tickets::redeem(&app.db, CODE, &fetch.code).await?;
    let known_length = (43..=128).contains(&fetch.code_verifier.len());
    let made = URL_SAFE_NO_PAD.encode(Sha256::digest(&fetch.code_verifier));
    let fits = |p: &Promise| {
        known_length
            && p.client_id == fetch.client_id
            && (fetch.redirect_uri.is_empty() || p.redirect_uri == fetch.redirect_uri)
            && bool::from(p.code_challenge.as_bytes().ct_eq(made.as_bytes()))
    };
    let Some(promise) = promise.filter(fits) else {
        return Ok(refused("invalid_grant", "the code is unknown, too old, used or not yours"));
    };
    let key = match make_key(app, &promise.key, Some(UNUSED_DAYS), Some(&promise.program)).await {
        Ok(key) => key,
        Err(Error::Refusal { message, .. }) => return Ok(refused("invalid_grant", &message.en)),
        Err(e) => return Err(e),
    };
    Ok(Ok(Granted { access_token: key.key, token_type: "Bearer", scope: promise.key.scopes.join(" ") }))
}

/// A program gives its key back (RFC 7009). Who has the key may end it; one made by
/// hand stays, it may be in use elsewhere.
pub async fn give_back(app: &App, key: &str) -> Result<()> {
    let Some(parts) = parse_key(Some(&format!("Bearer {key}"))) else { return Ok(()) };
    if let Some(key) = verify_key(app, &parts).await?.filter(|key| key.program.is_some()) {
        db::query("update api_keys set revoked_at = $2 where id = $1")
            .bind(&key.id)
            .bind(now_ms())
            .execute(&app.db)
            .await?;
    }
    Ok(())
}
