//! One error for all areas. A refusal is meant for the person and keeps its
//! (German) text; a fault is logged and answered without details.

use crate::db;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 400
    Invalid,
    /// 401
    Unauthenticated,
    /// 403
    Forbidden,
    /// 404
    NotFound,
    /// 409
    Conflict,
    /// 413
    TooLarge,
    /// 429
    TooMany,
    /// 503
    Unavailable,
}

impl Kind {
    pub fn status(self) -> u16 {
        match self {
            Kind::Invalid => 400,
            Kind::Unauthenticated => 401,
            Kind::Forbidden => 403,
            Kind::NotFound => 404,
            Kind::Conflict => 409,
            Kind::TooLarge => 413,
            Kind::TooMany => 429,
            Kind::Unavailable => 503,
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Refusal { kind: Kind, message: String },
    Fault(Box<dyn std::error::Error + Send + Sync>),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Refusal { message, .. } => f.write_str(message),
            Error::Fault(e) => write!(f, "{e}"),
        }
    }
}

/// Everything else that goes wrong is a fault. (No `impl std::error::Error for
/// Error`: it would make this conversion overlap with the reflexive one.)
impl<E: std::error::Error + Send + Sync + 'static> From<E> for Error {
    fn from(e: E) -> Self {
        Error::Fault(Box::new(e))
    }
}

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Error::Refusal { kind, message: message.into() }
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(Kind::Invalid, message)
    }
    pub fn unauthenticated(message: impl Into<String>) -> Self {
        Self::new(Kind::Unauthenticated, message)
    }
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(Kind::Forbidden, message)
    }
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(Kind::NotFound, message)
    }
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(Kind::Conflict, message)
    }
    /// A broken assumption that is no error value of a library.
    pub fn fault(message: impl Into<String>) -> Self {
        Error::Fault(message.into().into())
    }
    pub fn kind(&self) -> Option<Kind> {
        match self {
            Error::Refusal { kind, .. } => Some(*kind),
            Error::Fault(_) => None,
        }
    }

    fn refused(&self) -> Option<db::Refused> {
        let Error::Fault(e) = self else { return None };
        db::refused(e.downcast_ref()?)
    }
    /// The row would be there twice.
    pub fn is_unique_violation(&self) -> bool {
        self.refused() == Some(db::Refused::Twice)
    }
    /// The row is still referenced, or it names one that is not there.
    pub fn is_foreign_key_violation(&self) -> bool {
        self.refused() == Some(db::Refused::Reference)
    }
}
