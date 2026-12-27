//! API keys, agent reports and postgate.
//!
//! A broken rule travels as [`AgentRuleError`] inside the platform's error, as
//! in `acta-entries`; [`rule`] finds it.

// Handlers implement the generated traits with plain `async fn`, which refines
// the trait's `impl Future` return type. That is intended.
#![allow(refining_impl_trait)]

pub mod agent_reports;
pub mod agent_reports_postgate;
pub mod api_keys;
pub mod postgate;
pub mod programs;
pub mod rpc;

#[cfg(test)]
mod tests;

use acta_platform::Error;
use acta_rules::agent::AgentRuleError;

/// Generated from proto/acta/agents/v1; nothing here is written by hand.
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
pub use generated::acta::agents::v1 as pb;

/// The broken rule behind an error (`err instanceof AgentRuleError`).
pub fn rule(e: &Error) -> Option<&AgentRuleError> {
    match e {
        Error::Fault(e) => e.downcast_ref(),
        Error::Refusal { .. } => None,
    }
}
