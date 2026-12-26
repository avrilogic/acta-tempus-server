//! Holidays, leave, the leave account (specs/010).

// Handlers implement the generated traits with plain `async fn`, which refines
// the trait's `impl Future` return type. That is intended.
#![allow(refining_impl_trait)]

mod cron;
pub mod holidays;
pub mod leave;
pub mod leave_account;
pub mod leave_requests;
pub mod rpc;
#[cfg(test)]
mod tests;

/// Generated from proto/acta/leave/v1; nothing here is written by hand.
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
pub use generated::acta::leave::v1 as pb;
