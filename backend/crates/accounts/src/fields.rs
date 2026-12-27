//! Refusals that belong to a field of a form. The error of a call carries one
//! `acta.accounts.v1.FieldError` per field in its details, so a form shows the
//! sentence where it belongs; the error's own message is the first of them.
//!
//! A use case behind a form returns [`FormResult`]. In it `?` takes every
//! [`Error`] along as before, [`at`] puts one refusal at a field and [`Fields`]
//! gathers several. In a handler `?` turns it into the `ConnectError`.

use acta_platform::language::say;
use acta_platform::rpc::to_connect;
use acta_platform::{Error, Kind};
use acta_rules::i18n::Text;
use connectrpc::{ConnectError, ErrorDetail};

use crate::pb;

#[derive(Debug)]
pub struct FormError {
    pub error: Error,
    /// Field (JSON name, e.g. `firstName`) and message.
    pub fields: Vec<(&'static str, Text)>,
}

pub type FormResult<T> = Result<T, FormError>;

impl<E: Into<Error>> From<E> for FormError {
    fn from(e: E) -> Self {
        Self { error: e.into(), fields: Vec::new() }
    }
}

impl From<FormError> for ConnectError {
    fn from(e: FormError) -> Self {
        let details = e.fields.into_iter().map(|(field, message)| {
            let detail =
                pb::FieldError { field: field.to_owned(), message: say(&message), ..Default::default() };
            ErrorDetail::from_message("acta.accounts.v1.FieldError", &detail)
        });
        let details = details.collect();
        let mut error = to_connect(e.error);
        error.details = details;
        error
    }
}

/// The refusal belongs to `field`. A fault belongs to none: it is not shown.
pub fn at(field: &'static str, error: Error) -> FormError {
    let fields = match &error {
        Error::Refusal { message, .. } => vec![(field, message.clone())],
        Error::Fault(_) => Vec::new(),
    };
    FormError { error, fields }
}

/// Checks the fields of a form and tells everything that is wrong at once.
#[derive(Default)]
pub struct Fields(Vec<(&'static str, Text)>);

impl Fields {
    /// Unless `ok`, `message` belongs to `field`; of several the first counts.
    pub fn check(&mut self, ok: bool, field: &'static str, message: Text) {
        if !ok && self.0.iter().all(|(f, _)| *f != field) {
            self.0.push((field, message));
        }
    }

    pub fn finish(self) -> FormResult<()> {
        match self.0.first() {
            None => Ok(()),
            Some((_, message)) => {
                Err(FormError { error: Error::new(Kind::Invalid, message.clone()), fields: self.0 })
            }
        }
    }
}

pub const NAME_REQUIRED: Text = Text::new("Name ist erforderlich", "Name is required");
pub const TOO_LONG: Text = Text::new("Zu lang", "Too long");
pub const EMAIL_INVALID: Text = Text::new("Ungültige E-Mail-Adresse", "Invalid e-mail address");
/// Values no form sends; today's words for them.
pub const INVALID_VALUES: Text = Text::new("Ungültige Werte.", "Invalid values.");

/// Length as a browser counts it, so both sides agree on a limit.
pub use acta_rules::agent::text::utf16_len as length;

/// The address check of the sign-in and sign-up forms (valibot's `email`):
/// `^[\w+-]+(\.[\w+-]+)*@[\da-z]+([.-][\da-z]+)*\.[a-z]{2,}$`, ignoring case.
pub fn is_email(s: &str) -> bool {
    let Some((local, domain)) = s.split_once('@') else { return false };
    let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-');
    let Some((name, top)) = domain.rsplit_once('.') else { return false };
    local.split('.').all(|part| !part.is_empty() && part.chars().all(word))
        && name
            .split(['.', '-'])
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric()))
        && top.len() >= 2
        && top.chars().all(|c| c.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_as_valibot_has_them() {
        for good in ["a@b.de", "Nora.x+y@sub-domain.example.COM", "a_b-c@1.io"] {
            assert!(is_email(good), "{good}");
        }
        for bad in ["", "a", "a@b", "a@b.c", "a.@b.de", ".a@b.de", "a@-b.de", "a@b..de", "a b@c.de", "a@b.d3"]
        {
            assert!(!is_email(bad), "{bad}");
        }
    }

    #[test]
    fn an_error_names_each_field_once() {
        let mut fields = Fields::default();
        fields.check(false, "name", NAME_REQUIRED);
        fields.check(false, "name", TOO_LONG);
        fields.check(true, "color", Text::same("nie"));
        fields.check(false, "slug", Text::new("Slug fehlt", "Slug missing"));
        let error = ConnectError::from(fields.finish().unwrap_err());
        assert_eq!(error.message.as_deref(), Some(&*NAME_REQUIRED.de));
        assert_eq!(error.details.len(), 2);
        assert_eq!(error.details[0].type_url, "acta.accounts.v1.FieldError");

        let fault = ConnectError::from(at("name", Error::fault("secret")));
        assert!(fault.details.is_empty() && fault.message.as_deref() == Some("internal error"));
    }
}
