//! A multipart form read as it comes in: of each field only as much is kept as
//! its rule allows, so a file that is too large never lies in memory as a
//! whole. The rest is still read, else a browser reports a broken connection
//! instead of the refusal.

use std::collections::HashMap;

use acta_platform::{Error, Kind};
use acta_rules::i18n::Text;
use axum::extract::multipart::{Multipart, MultipartError};
use axum::extract::{FromRequest, Request};
use bytes::{Bytes, BytesMut};
use http::{StatusCode, header};

/// Bytes of a request at most, a little over the largest upload limit
/// (plan E11, `UPLOAD_MAX_MB_LIMIT`).
pub const MAX_BODY: usize = 110 * 1024 * 1024;
/// Enough for every field but notes and files: what is longer is refused or cut
/// by the rules anyway.
pub const TEXT: usize = 64 * 1024;

pub struct Part {
    /// Set when the part is a file.
    file_name: Option<String>,
    pub content_type: String,
    /// Bytes sent, also those not kept.
    pub size: usize,
    pub data: Bytes,
}

impl Part {
    pub fn file_name(&self) -> &str {
        self.file_name.as_deref().unwrap_or_default()
    }
}

#[derive(Debug)]
pub enum FormError {
    TooLarge,
    Unreadable(String),
}

impl From<MultipartError> for FormError {
    fn from(e: MultipartError) -> Self {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Self::TooLarge
        } else {
            Self::Unreadable(e.body_text())
        }
    }
}

impl From<FormError> for Error {
    fn from(e: FormError) -> Self {
        match e {
            FormError::TooLarge => Error::new(Kind::TooLarge, Text::same("Payload Too Large")),
            FormError::Unreadable(why) => Error::fault(format!("unreadable form: {why}")),
        }
    }
}

pub struct Form(HashMap<&'static str, Part>);

impl Form {
    /// Reads the named fields, each with the bytes to keep of it. Of several
    /// parts with one name the first counts.
    pub async fn read(request: Request, fields: &[(&'static str, usize)]) -> Result<Self, FormError> {
        let length =
            request.headers().get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()?.parse().ok());
        if length.is_some_and(|n: usize| n > MAX_BODY) {
            return Err(FormError::TooLarge);
        }
        let mut multipart =
            Multipart::from_request(request, &()).await.map_err(|e| FormError::Unreadable(e.body_text()))?;
        let mut parts = HashMap::new();
        while let Some(mut field) = multipart.next_field().await? {
            let known = fields.iter().find(|(name, _)| field.name() == Some(name));
            let Some(&(name, keep)) = known.filter(|(name, _)| !parts.contains_key(name)) else {
                // The next part is found by reading over this one.
                continue;
            };
            let file_name = field.file_name().map(decoded);
            let content_type = field.content_type().unwrap_or("text/plain").to_owned();
            let (mut size, mut data) = (0, BytesMut::new());
            while let Some(chunk) = field.chunk().await? {
                size += chunk.len();
                data.extend_from_slice(&chunk[..chunk.len().min(keep - data.len())]);
            }
            parts.insert(name, Part { file_name, content_type, size, data: data.freeze() });
        }
        Ok(Self(parts))
    }

    /// The part, if it is a file.
    pub fn take_file(&mut self, name: &str) -> Option<Part> {
        self.0.remove(name).filter(|part| part.file_name.is_some())
    }

    /// The part, if it is none.
    pub fn text(&self, name: &str) -> Option<String> {
        let part = self.0.get(name).filter(|part| part.file_name.is_none())?;
        Some(String::from_utf8_lossy(&part.data).into_owned())
    }

    /// Bytes sent for a field, also those not kept.
    pub fn size(&self, name: &str) -> usize {
        self.0.get(name).map_or(0, |part| part.size)
    }
}

/// Browsers escape these three in a file's name, and nothing else.
fn decoded(name: &str) -> String {
    let mut name = name.replace("%22", "\"");
    for (escaped, c) in [("%0A", "\n"), ("%0a", "\n"), ("%0D", "\r"), ("%0d", "\r")] {
        name = name.replace(escaped, c);
    }
    name
}
