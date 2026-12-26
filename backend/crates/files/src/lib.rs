//! Everything whose body is a file: documents, screenshots, the logo, a
//! person's report and the exports. The files travel over plain HTTP
//! ([`http::routes`]), what is JSON around them over Connect ([`rpc`]).

// Handlers implement the generated traits with plain `async fn`, which refines
// the trait's `impl Future` return type. That is intended.
#![allow(refining_impl_trait)]

mod answer;
pub mod documents;
pub mod export;
pub mod exports;
pub mod files;
mod form;
pub mod http;
pub mod kostenkontrolle_export;
pub mod logo;
pub mod rpc;
pub mod screenshots;
pub mod timesheet_export;

#[cfg(test)]
mod tests;

use acta_platform::Result;

/// Generated from proto/acta/files/v1; nothing here is written by hand.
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
pub use generated::acta::files::v1 as pb;

/// Runs a change of a row and its file as a task of its own: a caller who hangs
/// up half-way leaves neither a file without its row nor a row without its file.
async fn to_the_end<T: Send + 'static>(work: impl Future<Output = Result<T>> + Send + 'static) -> Result<T> {
    tokio::spawn(work).await?
}
