//! Sign-in, sessions, memberships, invites, organisations, administration.

// Handlers implement the generated traits with plain `async fn`, which refines
// the trait's `impl Future` return type. That is intended.
#![allow(refining_impl_trait)]

pub mod account_lock;
pub mod address;
pub mod admin;
pub mod arrivals;
pub mod auth;
pub mod delete_account;
pub mod deletion;
pub mod fields;
pub mod forgotten;
pub mod http;
pub mod invites;
pub mod mail_codes;
pub mod me;
pub mod memberships;
pub mod new_account;
pub mod onboarding;
pub mod org;
pub mod people;
pub mod profile;
pub mod providers;
pub mod rpc;
pub mod seats;
pub mod seats_page;

/// Generated from proto/acta/accounts/v1; nothing here is written by hand.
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
pub use generated::acta::accounts::v1 as pb;
