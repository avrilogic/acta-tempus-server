//! `report_issue` (specs/014 US1): an agent tells the developers of ActaTempus
//! that a tool failed, answered something odd, or that something would help. Any
//! key may send while the platform switch is on; the lengths are checked by the
//! rules (a refusal names the limit), not by the schema.

use acta_agents::agent_reports::{Sender, send_report};
use acta_agents::rule;
use acta_platform::Result;
use acta_rules::agent::AgentReason;
use acta_rules::agent::report::ReportInput;
use acta_rules::i18n::t;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, present};
use crate::shape::{answer, refused};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    request_id: String,
    kind: String,
    title: String,
    text: String,
    tool: Option<String>,
    #[serde(default, deserialize_with = "present")]
    arguments: Option<Option<Value>>,
    #[serde(default, deserialize_with = "present")]
    result: Option<Option<Value>>,
}

impl Call<'_> {
    pub async fn report_issue(&self, args: Report) -> Result<Value> {
        let p = self.p;
        let sender = Sender {
            key: &p.key,
            first_name: &p.first_name,
            last_name: &p.last_name,
            org_name: &p.org_name,
            locale: p.locale,
            via: &self.via,
        };
        let input = ReportInput {
            kind: &args.kind,
            title: &args.title,
            text: &args.text,
            tool: args.tool.as_deref(),
            arguments: args.arguments.as_ref().map(|json| json.as_ref().unwrap_or(&Value::Null)),
            result: args.result.as_ref().map(|json| json.as_ref().unwrap_or(&Value::Null)),
        };
        let e = match send_report(self.app, sender, &args.request_id, &input).await {
            Ok(sent) => return Ok(answer(serde_json::to_value(sent)?)),
            Err(e) => e,
        };
        // The report cap has its own words; the write cap's would mislead (FR-006).
        let Some(broken) = rule(&e).filter(|broken| broken.reason == AgentReason::Limit) else {
            return Err(e);
        };
        let limit = &broken.detail["limit"];
        let message = t(p.locale, "mcp.report.limit", &[("limit", limit)]);
        Ok(refused(json!({ "ok": false, "reason": "limit", "message": message, "limit": limit })))
    }
}
