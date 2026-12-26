//! A rule an agent's write broke (specs/013 contracts/mcp.md `reason`). The
//! rules return it; the MCP layer turns it into a refusal, the app shows its
//! message.

use std::fmt;

use serde_json::{Map, Value};

named! {
    pub enum AgentReason {
        Stale = "stale",
        NotFound = "not_found",
        Window = "window",
        Transferred = "transferred",
        HumanText = "human_text",
        Overlap = "overlap",
        Sum = "sum",
        Invalid = "invalid",
        Limit = "limit",
        ChangedSince = "changed_since",
        /// specs/015: a customer, project or activity of that name exists.
        Duplicate = "duplicate",
        /// specs/015: a created row is in use and cannot be removed by an undo.
        Referenced = "referenced",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentRuleError {
    pub reason: AgentReason,
    pub message: String,
    /// Extra facts for the refusal, e.g. the overlapping entry.
    pub detail: Map<String, Value>,
}

impl AgentRuleError {
    pub fn new(reason: AgentReason, message: impl Into<String>) -> Self {
        Self { reason, message: message.into(), detail: Map::new() }
    }

    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.detail.insert(key.to_owned(), value.into());
        self
    }
}

impl fmt::Display for AgentRuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AgentRuleError {}
