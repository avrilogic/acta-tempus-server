//! The web app as built from `webui/`: `npm run build:embed` there puts it into
//! `dist/`, and it becomes part of the program. Only `dist/.gitkeep` is
//! checked in, so everything compiles without it. A debug build reads the
//! files from disk.

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderName, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rust_embed::{Embed, EmbeddedFile};
use url::form_urlencoded;

use acta_platform::host;
use acta_rules::address::is_reserved;

#[derive(Embed)]
#[folder = "dist"]
#[exclude = ".gitkeep"]
#[exclude = "*.gz"]
struct Dist;

/// The German addresses of before, for old bookmarks and links.
const MOVED: [(&str, &str); 9] = [
    ("/zeiterfassung", "/time"),
    ("/projekte", "/projects"),
    ("/kunden", "/customers"),
    ("/auswertung", "/reports"),
    ("/stempeluhr", "/attendance"),
    ("/kalender", "/calendar"),
    ("/dokumente", "/documents"),
    ("/profil", "/profile"),
    ("/einstellungen", "/settings"),
];

/// Answers with a file of the app, and every other address with index.html,
/// where the app's own router takes over. A host of `site_hosts` leads to the
/// app at `app.` in front of it, and `<slug>.` in front of it is the door of an
/// organisation (specs/020).
pub fn serve(req: &Request, site_hosts: &[String]) -> Response {
    if !matches!(*req.method(), Method::GET | Method::HEAD) {
        return (StatusCode::METHOD_NOT_ALLOWED, "method not allowed").into_response();
    }
    let path = req.uri().path();
    let name = host::name(req.headers(), req.uri());
    if let Some(first) = host::in_front(&name, site_hosts).filter(|first| *first != "app") {
        return leads_to(behind(first, req));
    }
    if site_hosts.contains(&name) {
        let host = host::authority(req.headers(), req.uri());
        let rest = req.uri().path_and_query().map_or("/", |p| p.as_str());
        return leads_to(format!("//app.{host}{rest}"));
    }
    if let Some(to) = moved(path, req.uri().query()) {
        return (StatusCode::MOVED_PERMANENTLY, [(header::LOCATION, to)]).into_response();
    }
    let path = path.trim_start_matches('/');
    if let Some(res) = file(path, req.headers()) {
        return res;
    }
    // A file of an older build: not the app, or the browser would read HTML as
    // a script.
    if path.starts_with("_app/") {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    file("index.html", req.headers())
        .unwrap_or_else(|| (StatusCode::NOT_FOUND, "the web app is not part of this build").into_response())
}

/// Where `<first>.<host>` leads: an organisation's door in the app, or the host
/// itself when no organisation can have that name.
fn behind(first: &str, req: &Request) -> String {
    let (path, query) = (req.uri().path(), req.uri().query());
    // With the port.
    let site = host::authority(req.headers(), req.uri()).split_once('.').map_or("", |(_, site)| site);
    if is_reserved(first) {
        return format!("//{site}{path}");
    }
    let mut door = format!("//app.{site}/enter/");
    door.extend(form_urlencoded::byte_serialize(first.as_bytes()));
    let to = moved(path, query)
        .unwrap_or_else(|| query.map_or_else(|| path.to_owned(), |query| format!("{path}?{query}")));
    if to != "/" {
        door.push_str("?to=");
        door.extend(form_urlencoded::byte_serialize(to.as_bytes()));
    }
    door
}

/// Not for good: the domain will change, and a browser never forgets a 301.
fn leads_to(to: String) -> Response {
    (StatusCode::TEMPORARY_REDIRECT, [(header::LOCATION, to)]).into_response()
}

fn moved(path: &str, query: Option<&str>) -> Option<String> {
    let (rest, to) = MOVED.iter().find_map(|(from, to)| Some((path.strip_prefix(from)?, to)))?;
    (rest.is_empty() || rest.starts_with('/')).then(|| match query {
        Some(query) => format!("{to}{rest}?{query}"),
        None => format!("{to}{rest}"),
    })
}

fn file(path: &str, asked: &HeaderMap) -> Option<Response> {
    let EmbeddedFile { data, metadata } = Dist::get(path)?;
    let text = |name: HeaderName| asked.get(name).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let mut res = Response::new(Body::empty());
    let mut set = |name: HeaderName, value: &str| {
        if let Ok(value) = value.parse() {
            res.headers_mut().insert(name, value);
        }
    };
    if path.starts_with("_app/immutable/") {
        // The name changes with the content.
        set(header::CACHE_CONTROL, "public, max-age=31536000, immutable");
    } else {
        let tag: String = metadata.sha256_hash()[..12].iter().map(|b| format!("{b:02x}")).collect();
        let tag = format!("W/\"{tag}\"");
        set(header::CACHE_CONTROL, "no-cache");
        set(header::ETAG, &tag);
        if text(header::IF_NONE_MATCH).split(',').any(|t| t.trim() == tag) {
            *res.status_mut() = StatusCode::NOT_MODIFIED;
            return Some(res);
        }
    }
    set(header::CONTENT_TYPE, metadata.mimetype());
    // No other site shows the app in a frame and lets people click on it.
    set(header::X_FRAME_OPTIONS, "DENY");
    // The build puts a compressed copy next to what gets smaller by it.
    let small = Dist::get(&format!("{path}.br"));
    if small.is_some() {
        set(header::VARY, "accept-encoding");
    }
    let takes_br = text(header::ACCEPT_ENCODING).split([',', ';']).any(|e| e.trim() == "br");
    let data = match small {
        Some(small) if takes_br => {
            set(header::CONTENT_ENCODING, "br");
            small.data
        }
        _ => data,
    };
    *res.body_mut() = Body::from(data.into_owned());
    Some(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn location(host: &str, path: &str) -> Option<String> {
        let req = Request::builder().uri(path).header(header::HOST, host).body(Body::empty()).unwrap();
        let res = serve(&req, &["acta.example".to_owned()]);
        res.headers().get(header::LOCATION).map(|v| v.to_str().unwrap().to_owned())
    }

    #[test]
    fn a_site_leads_to_the_app_with_path_and_query() {
        let to = |path| location("acta.example", path);
        assert_eq!(to("/login").as_deref(), Some("//app.acta.example/login"));
        assert_eq!(to("/projects/p1?tab=x").as_deref(), Some("//app.acta.example/projects/p1?tab=x"));
        // The old German addresses are the app's to answer.
        assert_eq!(to("/kalender").as_deref(), Some("//app.acta.example/kalender"));
        assert_eq!(location("ACTA.example:8443", "/time").as_deref(), Some("//app.ACTA.example:8443/time"));
        assert_eq!(to("/").as_deref(), Some("//app.acta.example/"));
    }

    #[test]
    fn other_hosts_have_only_the_app() {
        for host in ["app.acta.example", "acta-tempus.company.example", "localhost:3000"] {
            assert_eq!(location(host, "/login"), None, "{host}");
        }
    }

    #[test]
    fn an_organisation_has_a_door() {
        let to = |host, path| location(host, path);
        let door = "//app.acta.example/enter/nordlicht";
        assert_eq!(to("nordlicht.acta.example", "/").as_deref(), Some(door));
        assert_eq!(
            to("Nordlicht.acta.example:8443", "/reports?by=project&x=1").as_deref(),
            Some("//app.acta.example:8443/enter/nordlicht?to=%2Freports%3Fby%3Dproject%26x%3D1")
        );
        let old = format!("{door}?to=%2Fcalendar");
        assert_eq!(to("nordlicht.acta.example", "/kalender").as_deref(), Some(old.as_str()));
        assert_eq!(to("www.acta.example", "/en").as_deref(), Some("//acta.example/en"));
        // One name in front, and only of a site host.
        for host in ["a.b.acta.example", "nordlicht.company.example"] {
            assert_eq!(to(host, "/login"), None, "{host}");
        }
    }

    #[test]
    fn german_addresses_lead_to_the_english_ones() {
        assert_eq!(moved("/projekte/p1", None).as_deref(), Some("/projects/p1"));
        assert_eq!(moved("/kalender", Some("view=team")).as_deref(), Some("/calendar?view=team"));
        assert_eq!(moved("/profile", None), None);
        assert_eq!(moved("/kundenliste", None), None);
    }
}
