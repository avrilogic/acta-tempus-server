//! Notification kinds, what an account can switch off, and the texts
//! (their twins: `notifications.ts` and `notification-text.ts` in `webui/src/lib`; docu/feat/collaboration
//! N3, N4). The tables hold `type` + `data`; the interface renders the text in
//! the reader's language.

use std::fmt::Display;

use jiff::tz::TimeZone;
use serde_json::{Map, Value};

use crate::agent::named;
use crate::agent::text::number;
use crate::i18n::{AppLocale, t};

named! {
    pub enum NotificationType {
        InviteReceived = "invite.received",
        InviteAccepted = "invite.accepted",
        InviteDeclined = "invite.declined",
        MemberJoined = "member.joined",
        MembershipRole = "membership.role",
        MembershipRemoved = "membership.removed",
        EntryChangedByAdmin = "entry.changedByAdmin",
        EntryDeletedByAdmin = "entry.deletedByAdmin",
        BudgetThreshold = "budget.threshold",
        ReminderTimer = "reminder.timer",
        ReminderAttendance = "reminder.attendance",
        ReminderMissingTime = "reminder.missingTime",
        ReminderCarryover = "reminder.carryover",
        LeaveNegativeBalance = "leave.negativeBalance",
        LeaveMemberNegativeBalance = "leave.memberNegativeBalance",
        LeaveRequested = "leave.requested",
        LeaveDecided = "leave.decided",
        LeaveWithdrawn = "leave.withdrawn",
        AgentReportReceived = "agentReport.received",
        AgentReportReopened = "agentReport.reopened",
        AgentReportReply = "agentReport.reply",
        AgentReportStatus = "agentReport.status",
    }
}

named! {
    /// What an account can switch off on its notification settings page (N4).
    pub enum NotificationPref {
        Team = "team",
        Entries = "entries",
        Budget = "budget",
        ReminderTimer = "reminder.timer",
        ReminderAttendance = "reminder.attendance",
        ReminderMissingTime = "reminder.missingTime",
        Leave = "leave",
    }
}

named! {
    pub enum NotificationTone {
        Team = "team",
        Entries = "entries",
        Budget = "budget",
        Reminder = "reminder",
    }
}

pub const DEFAULT_TIMER_HOURS: i32 = 8;

/// The preference that governs a type; `None` = always delivered.
pub fn pref_of(kind: NotificationType) -> Option<NotificationPref> {
    use NotificationType::*;
    match kind {
        // The only way an invitation reaches the person.
        InviteReceived => None,
        // Documents the employer's duty to warn before leave forfeits (specs/010 D13).
        ReminderCarryover => None,
        // New and reopened to the superadmins (specs/014); replies and status from
        // postgate to whoever reported (specs/016): answers to their own report.
        AgentReportReceived | AgentReportReopened | AgentReportReply | AgentReportStatus => None,
        ReminderTimer => Some(NotificationPref::ReminderTimer),
        ReminderAttendance => Some(NotificationPref::ReminderAttendance),
        ReminderMissingTime => Some(NotificationPref::ReminderMissingTime),
        EntryChangedByAdmin | EntryDeletedByAdmin => Some(NotificationPref::Entries),
        BudgetThreshold => Some(NotificationPref::Budget),
        LeaveNegativeBalance
        | LeaveMemberNegativeBalance
        | LeaveRequested
        | LeaveDecided
        | LeaveWithdrawn => Some(NotificationPref::Leave),
        InviteAccepted | InviteDeclined | MemberJoined | MembershipRole | MembershipRemoved => {
            Some(NotificationPref::Team)
        }
    }
}

pub fn notification_tone(kind: NotificationType) -> NotificationTone {
    use NotificationType::*;
    match kind {
        ReminderTimer | ReminderAttendance | ReminderMissingTime | ReminderCarryover => {
            NotificationTone::Reminder
        }
        EntryChangedByAdmin | EntryDeletedByAdmin => NotificationTone::Entries,
        BudgetThreshold => NotificationTone::Budget,
        _ => NotificationTone::Team,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationText {
    pub title: String,
    pub body: String,
}

/// Title and body of a notification in the reader's language (plan E7). Some
/// parameters are codes that need their own translation first.
pub fn notification_text(
    kind: NotificationType,
    data: &Map<String, Value>,
    locale: AppLocale,
    zone: &TimeZone,
) -> NotificationText {
    use NotificationType::*;
    let shown = |name: &str, value: &Value| match (name, value) {
        ("role", Value::String(role)) => t(locale, &format!("role.{role}"), &[]),
        ("status", Value::String(status)) if kind == AgentReportStatus => {
            t(locale, &format!("agentReports.status.{status}"), &[])
        }
        ("date" | "from" | "to", Value::Number(ms)) => format_date(ms.as_f64().unwrap_or(0.0), locale, zone),
        ("days", Value::Number(days)) => format_days(days.as_f64().unwrap_or(0.0), locale),
        (_, Value::Number(n)) => n.as_f64().map_or_else(|| n.to_string(), number),
        (_, Value::String(s)) => s.clone(),
        (_, other) => other.to_string(),
    };
    let values: Vec<(&str, String)> =
        data.iter().map(|(name, value)| (name.as_str(), shown(name, value))).collect();
    let params: Vec<(&str, &dyn Display)> =
        values.iter().map(|(name, value)| (*name, value as &dyn Display)).collect();

    let has = |name: &str| data.get(name).is_some_and(is_truthy);
    let (title, body) = match kind {
        MemberJoined if data.get("via").is_some_and(|via| via == "link") => ("title", "bodyLink"),
        MemberJoined if data.get("via").is_some_and(|via| via == "provider") => ("title", "bodyProvider"),
        MembershipRemoved if has("self") => ("title", "bodySelf"),
        BudgetThreshold if data.get("percent").and_then(Value::as_f64).is_some_and(|p| p >= 100.0) => {
            ("title", "bodyOver")
        }
        // specs/016: the developers' message when there is one.
        AgentReportStatus if !has("text") => ("title", "bodyNoText"),
        LeaveDecided if !has("approved") && has("note") => ("titleDeclined", "bodyDeclinedNote"),
        LeaveDecided if !has("approved") => ("titleDeclined", "bodyDeclined"),
        _ => ("title", "body"),
    };
    let text = |part: &str| t(locale, &format!("notify.{}.{part}", kind.as_str()), &params);
    NotificationText { title: text(title), body: text(body) }
}

fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `24.12.2026` / `12/24/2026`
fn format_date(ms: f64, locale: AppLocale, zone: &TimeZone) -> String {
    #[allow(clippy::cast_possible_truncation)]
    let day = crate::agent::time_input::day_key_of(ms as i64, zone);
    let (y, m, d) = (day.year(), day.month(), day.day());
    match locale {
        AppLocale::De => format!("{d:02}.{m:02}.{y}"),
        AppLocale::En => format!("{m:02}/{d:02}/{y}"),
    }
}

/// Leave days with up to two decimals in the reader's notation: 2,5 / 2.5.
fn format_days(days: f64, locale: AppLocale) -> String {
    let text = number((days * 100.0).round() / 100.0);
    match locale {
        AppLocale::De => text.replace('.', ","),
        AppLocale::En => text,
    }
}

/// "vor 5 Minuten" / "5 minutes ago"; from a week on the date.
pub fn time_ago(ms: i64, now: i64, locale: AppLocale, zone: &TimeZone) -> String {
    // Halves round up, also below zero, as `Math.round` does.
    let rounded = |n: i64, by: i64| (n + by / 2).div_euclid(by);
    let sec = rounded(ms - now, 1000);
    let (n, unit) = match sec.abs() {
        0..60 => (sec, 0),
        60..3600 => (rounded(sec, 60), 1),
        3600..86_400 => (rounded(sec, 3600), 2),
        86_400..604_800 => (rounded(sec, 86_400), 3),
        #[allow(clippy::cast_precision_loss)]
        _ => return format_date(ms as f64, locale, zone),
    };
    let count = n.abs();
    let one = usize::from(count != 1);
    match locale {
        AppLocale::De => match (n, unit) {
            (0, _) => "jetzt".into(),
            (-2, 3) => "vorgestern".into(),
            (-1, 3) => "gestern".into(),
            (1, 3) => "morgen".into(),
            (2, 3) => "übermorgen".into(),
            _ => {
                let unit =
                    [["Sekunde", "Sekunden"], ["Minute", "Minuten"], ["Stunde", "Stunden"], ["Tag", "Tagen"]]
                        [unit][one];
                format!("{} {count} {unit}", if n < 0 { "vor" } else { "in" })
            }
        },
        AppLocale::En => match (n, unit) {
            (0, _) => "now".into(),
            (-1, 3) => "yesterday".into(),
            (1, 3) => "tomorrow".into(),
            _ => {
                let unit = ["second", "minute", "hour", "day"][unit];
                let plural = if one == 0 { "" } else { "s" };
                if n < 0 {
                    format!("{count} {unit}{plural} ago")
                } else {
                    format!("in {count} {unit}{plural}")
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn text(kind: NotificationType, data: Value, locale: AppLocale) -> (String, String) {
        let zone = TimeZone::get("Europe/Berlin").unwrap();
        let text = notification_text(kind, data.as_object().unwrap(), locale, &zone);
        (text.title, text.body)
    }

    /// 24.12.2026 00:00 in Berlin
    const DAY: i64 = 1_798_066_800_000;

    #[test]
    fn every_type_has_its_texts_in_both_languages() {
        for &kind in NotificationType::ALL {
            for &locale in AppLocale::ALL {
                let (title, body) = text(kind, json!({}), locale);
                assert!(!title.starts_with("notify.") && !body.starts_with("notify."), "{title} {body}");
            }
        }
    }

    #[test]
    fn codes_days_and_dates_in_the_readers_language() {
        use NotificationType::*;
        let data = json!({ "org": "Demo", "inviter": "Nora", "role": "member" });
        assert_eq!(
            text(InviteReceived, data, AppLocale::De),
            ("Einladung zu Demo".into(), "Nora lädt dich als Mitglied ein.".into())
        );
        let data = json!({ "days": 2.5, "year": 2026, "date": DAY });
        assert_eq!(
            text(ReminderCarryover, data.clone(), AppLocale::De),
            (
                "Resturlaub 2026: 2,5 Tage offen".into(),
                "Nimm ihn bis zum 24.12.2026. Danach kann er verfallen.".into()
            )
        );
        assert_eq!(
            text(ReminderCarryover, data, AppLocale::En).1,
            "Take it by 12/24/2026. After that it can forfeit."
        );
        let data = json!({ "number": 7, "title": "Lücke", "status": "done", "text": "" });
        assert_eq!(
            text(AgentReportStatus, data, AppLocale::De),
            ("Meldung #7: Erledigt".into(), "Lücke".into())
        );
        let data = json!({ "admin": "Nora", "from": DAY, "to": DAY, "approved": 0, "note": "Messe" });
        assert_eq!(
            text(LeaveDecided, data, AppLocale::De),
            (
                "Urlaubsantrag abgelehnt".into(),
                "Nora hat deinen Antrag vom 24.12.2026 bis 24.12.2026 abgelehnt: Messe".into()
            )
        );
    }
}
