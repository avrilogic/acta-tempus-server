//! Attendance, recording modes and models, contracts, special days, reminders.

// Handlers implement the generated traits with plain `async fn`, which refines
// the trait's `impl Future` return type. That is intended.
#![allow(refining_impl_trait)]

pub mod attendance;
pub mod recording;
pub mod reminders;
pub mod rpc;
pub mod settings;
pub mod special_days;
pub mod work_contracts;
pub mod worktime;

#[cfg(test)]
mod tests;

use acta_platform::{Error, Result};
use acta_rules::i18n::Text;

/// Generated from proto/acta/worktime/v1; nothing here is written by hand.
#[allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    dead_code,
    unused_imports,
    non_camel_case_types
)]
mod generated {
    connectrpc::include_generated!();
}
pub use generated::acta::worktime::v1 as pb;

const INVALID: Text = Text::new("Ungültige Eingabe.", "Invalid input.");

/// A field of a request out of its range.
fn check(ok: bool, message: Text) -> Result<()> {
    if ok { Ok(()) } else { Err(Error::invalid(message)) }
}
