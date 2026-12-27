//! `list_changes` (specs/013 US4, R6): what happened to the person's entries in
//! the key's organisation since a position, oldest first, whatever made it.
//! Positions are `entry_changes.seq`; the person's lock makes their order the
//! commit order, so following the positions never skips a change.

use acta_platform::Result;
use acta_platform::db::{self, FromRow};
use acta_rules::agent::AgentRuleError;
use acta_rules::agent::text::trim;
use acta_rules::agent::time_input::{day_key_of, format_instant};
use acta_rules::text;
use jiff::civil::Date;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

use super::Call;
use crate::shape::{answer, fitting, invalid};

const MAX_LIMIT: i64 = 200;
const HINT: &str = "Read the period you need with list_entries, then follow the changes from nextCursor.";

#[derive(Deserialize)]
pub struct Position {
    cursor: Option<String>,
    limit: Option<i64>,
}

fn parse_cursor(cursor: &str) -> Result<i64, AgentRuleError> {
    let digits = trim(cursor)
        .strip_prefix('c')
        .filter(|d| (1..=18).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()));
    digits.and_then(|digits| digits.parse().ok()).ok_or_else(|| {
        invalid(text!(
            "\"{cursor}\" ist keine Position von list_changes.",
            "\"{cursor}\" is no position of list_changes."
        ))
    })
}

impl Call<'_> {
    pub async fn list_changes(&self, args: Position) -> Result<Value> {
        let Some(cursor) = args.cursor.as_deref().filter(|c| !c.is_empty()) else {
            // Below any change the person's next write can get (R6).
            let seq: i64 =
                db::query_scalar("select coalesce(max(seq), 0) from entry_changes where user_id = $1")
                    .bind(self.p.user_id())
                    .fetch_one(&self.app.db)
                    .await?;
            return Ok(answer(json!({
                "changes": [], "days": [], "nextCursor": format!("c{seq}"), "more": false, "hint": HINT,
            })));
        };
        #[derive(FromRow)]
        struct Row {
            seq: i64,
            entry_id: String,
            kind: String,
            at: i64,
            via: String,
            key: Option<String>,
            before_start: Option<i64>,
            after_start: Option<i64>,
        }
        let after = parse_cursor(cursor)?;
        let limit = args.limit.unwrap_or(MAX_LIMIT);
        let rows: Vec<Row> = db::query_as(
            "select c.seq, c.entry_id, c.kind, c.at, c.via, k.name as key,
                    (c.before ->> 'startedAt')::bigint as before_start, (c.after ->> 'startedAt')::bigint as after_start
             from entry_changes c left join api_keys k on k.id = c.key_id
             where c.user_id = $1 and c.org_id = $2 and c.seq > $3
             order by c.seq limit $4",
        )
        .bind(self.p.user_id())
        .bind(self.p.org_id())
        .bind(after)
        .bind(limit + 1)
        .fetch_all(&self.app.db)
        .await?;

        let zone = self.app.zone.tz();
        let page = rows.iter().take(limit as usize).map(|c| {
            let days: BTreeSet<Date> = [c.before_start, c.after_start]
                .into_iter()
                .flatten()
                .map(|at| day_key_of(at, zone))
                .collect();
            let change = json!({
                "position": format!("c{}", c.seq),
                "entryId": c.entry_id,
                "kind": c.kind,
                "at": format_instant(c.at, zone),
                "via": c.via,
                "key": c.key,
                "days": days,
            });
            (change, days)
        });
        let (mut changes, mut days): (Vec<Value>, Vec<BTreeSet<Date>>) = page.unzip();
        changes.truncate(fitting(&changes));
        days.truncate(changes.len());
        let last = changes.last().map_or_else(|| json!(format!("c{after}")), |c| c["position"].clone());
        let more = changes.len() < rows.len();
        Ok(answer(json!({
            "changes": changes,
            "days": days.into_iter().flatten().collect::<BTreeSet<_>>(),
            "nextCursor": last,
            "more": more,
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::parse_cursor;

    #[test]
    fn a_position_is_c_and_digits() {
        assert_eq!(parse_cursor(" c12 ").unwrap(), 12);
        for other in ["12", "c", "c+1", "c1x", "c1234567890123456789"] {
            assert_eq!(
                parse_cursor(other).unwrap_err().message.de,
                format!("\"{other}\" ist keine Position von list_changes.")
            );
        }
    }
}
