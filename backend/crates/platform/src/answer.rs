//! Refusals over plain HTTP, as SvelteKit's `error()` answers them: JSON with a
//! `message` for a script, a page for a person who opened the address.

use axum::Json;
use axum::extract::Request;
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use http::{HeaderMap, StatusCode, header};
use serde_json::json;

use crate::Error;
use crate::language::{say, spoken};

pub struct Refusal(pub Error);

impl<E: Into<Error>> From<E> for Refusal {
    fn from(e: E) -> Self {
        Self(e.into())
    }
}

/// What [`refusals`] writes for the caller.
#[derive(Clone)]
struct Said(String);

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let (status, message) = match self.0 {
            Error::Refusal { kind, message } => {
                let status = StatusCode::from_u16(kind.status()).unwrap_or(StatusCode::BAD_REQUEST);
                let message =
                    if message.is_empty() { format!("Error: {}", status.as_u16()) } else { say(&message) };
                (status, message)
            }
            Error::Fault(e) => {
                tracing::error!(error = %e, "request failed");
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal Error".to_owned())
            }
        };
        let mut response = (status, Json(json!({ "message": message }))).into_response();
        response.extensions_mut().insert(Said(message));
        response
    }
}

/// Turns the JSON of a refusal into a page where the caller prefers one.
pub async fn refusals(request: Request, next: Next) -> Response {
    let page = !prefers_json(request.headers());
    let response = next.run(request).await;
    match response.extensions().get::<Said>() {
        Some(Said(message)) if page => {
            let status = response.status();
            (status, Html(error_page(status, message))).into_response()
        }
        _ => response,
    }
}

fn error_page(status: StatusCode, message: &str) -> String {
    let message = message.replace('&', "&amp;").replace('<', "&lt;");
    let (status, lang) = (status.as_u16(), spoken().as_str());
    format!(
        "<!doctype html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\" />\n<title>{message}</title>\n\
         <style>\nbody {{ color-scheme: light dark; font-family: system-ui, sans-serif; display: flex; \
         align-items: center; justify-content: center; gap: 1rem; height: 100vh; margin: 0 }}\n\
         span {{ font-weight: 200; font-size: 3rem }}\nh1 {{ font-weight: 400; font-size: 1em }}\n</style>\n\
         </head>\n<body>\n<span>{status}</span>\n<h1>{message}</h1>\n</body>\n</html>\n"
    )
}

/// Whether `Accept` ranks JSON at least as high as a page. Without the header it
/// is a page.
fn prefers_json(headers: &HeaderMap) -> bool {
    let accept = headers.get(header::ACCEPT).and_then(|v| v.to_str().ok()).unwrap_or_default();
    // How well a type fits: its weight, then how exactly it is named, then the order.
    let rank = |kind: &str, sub: &str| {
        accept
            .split(',')
            .enumerate()
            .filter_map(|(i, part)| {
                let mut fields = part.split(';').map(str::trim);
                let (k, s) = fields.next()?.split_once('/')?;
                if !(k == kind || k == "*") || !(s == sub || s == "*") {
                    return None;
                }
                let q = fields.find_map(|f| f.strip_prefix("q=")?.parse::<f64>().ok()).unwrap_or(1.0);
                Some((q, s != "*", k != "*", std::cmp::Reverse(i)))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| (a.1, a.2, a.3).cmp(&(b.1, b.2, b.3))))
    };
    match (rank("application", "json"), rank("text", "html")) {
        (Some(json), Some(html)) => json >= html,
        (json, _) => json.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_gets_a_page() {
        for (accept, json) in [
            ("*/*", true),
            ("application/json", true),
            ("text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8", false),
            ("application/json;q=0.5, text/html;q=0.4", true),
            ("text/html, application/json", false),
            ("image/png", false),
            ("", false),
        ] {
            let headers = HeaderMap::from_iter([(header::ACCEPT, accept.parse().unwrap())]);
            assert_eq!(prefers_json(&headers), json, "{accept}");
        }
        assert!(!prefers_json(&HeaderMap::new()));
        assert!(error_page(StatusCode::NOT_FOUND, "<b>").contains("<h1>&lt;b></h1>"));
    }
}
