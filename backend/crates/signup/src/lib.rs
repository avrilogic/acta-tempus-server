//! Sign-up, the first steps of a new owner, demo data. Above the areas because
//! a new account needs three of them.

// Handlers implement the generated traits with plain `async fn`, which refines
// the trait's `impl Future` return type. That is intended.
#![allow(refining_impl_trait)]

pub mod demo;
pub mod rpc;
pub mod setup;
pub mod signup;

/// Generated from proto/acta/signup/v1; nothing here is written by hand.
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
pub use generated::acta::signup::v1 as pb;
