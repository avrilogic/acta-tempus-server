//! Row ids.

/// Collision-free row id with a readable prefix (`e-…`, `att-…`).
pub fn new_id(prefix: &str) -> String {
    format!("{prefix}-{}", uuid::Uuid::new_v4())
}
