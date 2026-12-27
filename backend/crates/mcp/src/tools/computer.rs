//! A day as the person's own computer saw it (specs/025).

use acta_platform::{Result, now_ms};
use acta_rules::agent::time_input::{format_instant, parse_day};
use acta_rules::i18n::t;
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};

use super::Call;
use crate::computer::{Block, Computer, Trouble, ask};
use crate::shape::{answer, fitting, today};

/// So many windows of a block; fewer when the day would not fit into an answer.
const WINDOWS: [usize; 4] = [12, 6, 3, 1];

#[derive(Deserialize)]
pub struct Day {
    day: Option<String>,
}

impl Call<'_> {
    pub async fn get_computer_day(&self, args: Day) -> Result<Value> {
        let (app, p) = (self.app, self.p);
        let day = match args.day.as_deref().filter(|day| !day.is_empty()) {
            Some(day) => parse_day(day)?,
            None => today(&app.zone, now_ms()),
        };
        let computers = ask(app, p, day).await?;
        if computers.is_empty() {
            let hint = t(p.locale, "mcp.computer.none", &[]);
            return Ok(answer(json!({ "day": day, "computers": [], "hint": hint })));
        }
        let shown = |windows| -> Vec<Value> { computers.iter().map(|c| self.computer(c, windows)).collect() };
        let fits = |list: &Vec<Value>| fitting(list) == list.len();
        let list = WINDOWS.into_iter().map(shown).find(fits).unwrap_or_else(|| shown(0));
        Ok(answer(json!({ "day": day, "computers": list })))
    }

    fn computer(&self, computer: &Computer, windows: usize) -> Value {
        let blocks = match &computer.told {
            Ok(blocks) => blocks,
            Err(trouble) => {
                let key = match trouble {
                    Trouble::Nothing => "mcp.computer.nothing",
                    Trouble::Failed => "mcp.computer.failed",
                    Trouble::Silent => "mcp.computer.silent",
                    Trouble::Closed => "mcp.computer.closed",
                };
                let hint = t(self.p.locale, key, &[]);
                return json!({ "name": computer.name, "blocks": [], "hint": hint });
            }
        };
        let blocks: Vec<Value> = blocks.iter().map(|block| self.block(block, windows)).collect();
        json!({ "name": computer.name, "blocks": blocks })
    }

    fn block(&self, b: &Block, windows: usize) -> Value {
        let at = |time: Timestamp| format_instant(time.as_millisecond(), self.app.zone.tz());
        let named = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        json!({
            "start": at(b.start),
            "end": at(b.end),
            "activeSec": u64::from(b.minutes) * 60,
            "topic": named(&b.topic),
            "projectId": named(&b.project_id),
            "project": named(&b.project),
            "activityId": named(&b.activity_id),
            "description": named(&b.description),
            "windows": b.windows.iter().take(windows).map(|w| json!({
                "program": w.program, "title": w.title, "activeSec": u64::from(w.minutes) * 60,
            })).collect::<Vec<_>>(),
        })
    }
}
