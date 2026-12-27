//! The language a call is answered in. A refusal carries both; [`say`] picks one
//! where it leaves the server, so nobody in between has to hand the language on.

use acta_rules::i18n::{AppLocale, DEFAULT_LOCALE, LOCALE_COOKIE, LocaleSources, Text, resolve_locale};
use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;
use http::header::ACCEPT_LANGUAGE;

use crate::cookies;
use crate::session::Actor;

tokio::task_local! {
    static SPOKEN: AppLocale;
}

/// The language of the call that is being answered; the app's own outside of one.
pub fn spoken() -> AppLocale {
    SPOKEN.try_with(|locale| *locale).unwrap_or(DEFAULT_LOCALE)
}

pub fn say(text: &Text) -> String {
    text.speak(spoken()).to_owned()
}

/// Finds the language as the web app does. Belongs behind the sign-in.
pub async fn listen(request: Request, next: Next) -> Response {
    let actor = request.extensions().get::<Actor>();
    let locale = resolve_locale(LocaleSources {
        user: actor.and_then(|a| a.locale.as_deref()),
        cookie: cookies::get(request.headers(), LOCALE_COOKIE),
        accept_language: request.headers().get(ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()),
        org_default: actor.and_then(|a| a.org_locale.as_deref()),
    });
    speaking(locale, next.run(request)).await
}

/// Answers in `locale`, for who comes another way than through [`listen`].
pub async fn speaking<T>(locale: AppLocale, answer: impl Future<Output = T>) -> T {
    SPOKEN.scope(locale, answer).await
}
