//! Time entries: the one write path, history, queries, the timer, master data.
//!
//! A broken rule travels as [`AgentRuleError`](acta_rules::agent::AgentRuleError)
//! inside the platform's error; [`rule`] finds it. Who does not look for it
//! answers with a fault, as an exception nobody catches.

// Handlers implement the generated traits with plain `async fn`, which refines
// the trait's `impl Future` return type. That is intended.
#![allow(refining_impl_trait)]

pub mod agent_timer;
pub mod budget_alerts;
mod column;
pub mod default_activities;
pub mod entries;
pub mod entries_query;
pub mod entry_history;
pub mod entry_store;
pub mod master_data;
pub mod master_data_history;
pub mod rpc;
pub mod timer;
pub mod timer_booking;

#[cfg(test)]
mod tests;

use acta_platform::Error;
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::i18n::Text;

pub use column::Named;
pub use entry_store::Writer;

/// Generated from proto/acta/entries/v1; nothing here is written by hand.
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
pub use generated::acta::entries::v1 as pb;

/// The broken rule behind an error (`err instanceof AgentRuleError`).
pub fn rule(e: &Error) -> Option<&AgentRuleError> {
    match e {
        Error::Fault(e) => e.downcast_ref(),
        Error::Refusal { .. } => None,
    }
}

fn broken(reason: AgentReason, message: Text) -> AgentRuleError {
    AgentRuleError::new(reason, message)
}
