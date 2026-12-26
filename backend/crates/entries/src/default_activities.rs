//! The first activities of a new organisation.

use acta_platform::Result;
use acta_platform::db::Connection;
use acta_rules::masterdata::ActivityInput;

use crate::entry_store::Writer;
use crate::master_data::{create_activity, md_write};

/// Name and colour.
pub const DEFAULT_ACTIVITIES: [(&str, &str); 5] = [
    ("Entwicklung", "#2B6CB0"),
    ("Meeting", "#3D5A73"),
    ("Planung", "#2E7D5B"),
    ("Dokumentation", "#44546A"),
    ("Support", "#A8312E"),
];

/// Logged like any other write (specs/015 R3).
pub async fn seed_default_activities(
    tx: &mut Connection,
    org_id: &str,
    actor_id: Option<&str>,
) -> Result<()> {
    let writer = Writer::new(actor_id, "app");
    let mut w = md_write(tx, org_id, &writer);
    for (i, (name, color)) in DEFAULT_ACTIVITIES.into_iter().enumerate() {
        let input = ActivityInput { name: Some(name), color: Some(color) };
        create_activity(&mut w, &input, Some(format!("act-{org_id}-{i}"))).await?;
    }
    Ok(())
}
