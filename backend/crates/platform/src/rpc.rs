//! What every Connect service shares: errors as codes, the signed-in person of
//! a call, instants.

use acta_rules::i18n::{AppLocale, LOCALE_COOKIE, LocaleSources, resolve_locale};
use buffa_types::google::protobuf::Timestamp;
use connectrpc::{ConnectError, ErrorCode, RequestContext};
use http::header::ACCEPT_LANGUAGE;

use crate::session::{Actor, Session};
use crate::{Error, Kind, cookies};

/// A refusal keeps its text; a fault is logged and answered without details.
pub fn to_connect(e: Error) -> ConnectError {
    let (kind, message) = match e {
        Error::Refusal { kind, message } => (kind, message),
        Error::Fault(e) => {
            tracing::error!(error = %e, "request failed");
            return ConnectError::internal("internal error");
        }
    };
    let code = match kind {
        Kind::Invalid => ErrorCode::InvalidArgument,
        Kind::Unauthenticated => ErrorCode::Unauthenticated,
        Kind::Forbidden => ErrorCode::PermissionDenied,
        Kind::NotFound => ErrorCode::NotFound,
        Kind::Conflict => ErrorCode::Aborted,
        Kind::TooLarge | Kind::TooMany => ErrorCode::ResourceExhausted,
        Kind::Unavailable => ErrorCode::Unavailable,
    };
    ConnectError::new(code, message)
}

impl From<Error> for ConnectError {
    fn from(e: Error) -> Self {
        to_connect(e)
    }
}

/// The signed-in person. The interceptor lets no call through without one
/// except the public ones, so a missing one is a mistake in the wiring.
pub fn actor(ctx: &RequestContext) -> Result<&Actor, ConnectError> {
    ctx.extensions().get::<Actor>().ok_or_else(|| {
        tracing::error!(path = ctx.path(), "call without an actor");
        ConnectError::internal("internal error")
    })
}

pub fn session(ctx: &RequestContext) -> Result<&Session, ConnectError> {
    ctx.extensions().get::<Session>().ok_or_else(|| {
        tracing::error!(path = ctx.path(), "call without a session");
        ConnectError::internal("internal error")
    })
}

/// The language of a page before the sign-in.
pub fn spoken(ctx: &RequestContext) -> AppLocale {
    resolve_locale(LocaleSources {
        cookie: cookies::get(ctx.headers(), LOCALE_COOKIE),
        accept_language: ctx.header(ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()),
        ..Default::default()
    })
}

/// Epoch milliseconds → `Timestamp`.
pub fn timestamp(ms: i64) -> Timestamp {
    Timestamp {
        seconds: ms.div_euclid(1000),
        nanos: i32::try_from(ms.rem_euclid(1000) * 1_000_000).unwrap_or(0),
        ..Default::default()
    }
}

/// `Timestamp` of a request → epoch milliseconds.
pub fn millis(seconds: i64, nanos: i32) -> i64 {
    seconds.saturating_mul(1000).saturating_add(i64::from(nanos) / 1_000_000)
}
