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
use crate::paper::{Block, Paper, Thing};

named! {
    pub enum NotificationType {
        AccountPassword = "account.password",
        AccountConnected = "account.connected",
        AccountDisconnected = "account.disconnected",
        AccountKey = "account.key",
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
    /// What news is about, as people choose for it on their settings page (N4,
    /// specs/027).
    pub enum NotificationPref {
        Account = "account",
        Invites = "invites",
        Team = "team",
        Entries = "entries",
        Budget = "budget",
        ReminderTimer = "reminder.timer",
        ReminderAttendance = "reminder.attendance",
        ReminderMissingTime = "reminder.missingTime",
        Leave = "leave",
        Carryover = "carryover",
        Reports = "reports",
    }
}

named! {
    /// When a mail comes.
    pub enum MailWay {
        AtOnce = "atOnce",
        /// With everything else of the day.
        Daily = "daily",
        Never = "never",
    }
}

named! {
    /// A choice for all kinds at once.
    #[derive(Default)]
    pub enum MailPreset {
        /// At once only what cannot wait.
        #[default]
        Quiet = "quiet",
        /// Everything, at once.
        All = "all",
        /// What was chosen for each kind.
        Own = "own",
    }
}

impl NotificationPref {
    /// Whether an account can leave it out of the list. What cannot is the only way
    /// that it reaches the person, guards the account, or is an answer they asked for.
    pub fn can_be_off(self) -> bool {
        !matches!(self, Self::Account | Self::Invites | Self::Carryover | Self::Reports)
    }

    /// Why nobody can switch its mail off, or nothing. Whoever got into an account
    /// would first switch off what tells its owner. That leave can forfeit is a duty
    /// of the employer to tell (specs/010 D13).
    pub fn always(self) -> Option<&'static str> {
        match self {
            Self::Account => Some("mail.always.account"),
            Self::Carryover => Some("mail.always.carryover"),
            _ => None,
        }
    }

    /// When its mail comes for whoever chose nothing: at once if somebody waits or
    /// something runs on meanwhile.
    pub fn quiet(self) -> MailWay {
        match self {
            Self::Account
            | Self::Invites
            | Self::Leave
            | Self::Carryover
            | Self::Reports
            | Self::ReminderTimer
            | Self::ReminderAttendance => MailWay::AtOnce,
            Self::Team | Self::Entries | Self::Budget | Self::ReminderMissingTime => MailWay::Daily,
        }
    }

    /// When its mail comes after what an account chose.
    pub fn mail(self, preset: MailPreset, own: Option<MailWay>) -> MailWay {
        match preset {
            _ if self.always().is_some() => MailWay::AtOnce,
            MailPreset::Quiet => self.quiet(),
            MailPreset::All => MailWay::AtOnce,
            // A kind that is newer than the choice.
            MailPreset::Own => own.unwrap_or_else(|| self.quiet()),
        }
    }

    /// What the button of its mail says.
    fn opens(self) -> &'static str {
        match self {
            Self::Account => "mail.open.account",
            Self::Invites => "mail.open.invites",
            Self::Leave | Self::Carryover => "mail.open.leave",
            Self::Entries | Self::ReminderMissingTime => "mail.open.time",
            Self::Budget => "mail.open.budget",
            Self::Reports => "mail.open.report",
            Self::Team | Self::ReminderTimer | Self::ReminderAttendance => "mail.open.app",
        }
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

/// The preference that governs a type.
pub fn pref_of(kind: NotificationType) -> NotificationPref {
    use NotificationType::*;
    match kind {
        AccountPassword | AccountConnected | AccountDisconnected | AccountKey => NotificationPref::Account,
        InviteReceived => NotificationPref::Invites,
        ReminderCarryover => NotificationPref::Carryover,
        // New and reopened to the superadmins (specs/014); replies and status from
        // postgate to whoever reported (specs/016): answers to their own report.
        AgentReportReceived | AgentReportReopened | AgentReportReply | AgentReportStatus => {
            NotificationPref::Reports
        }
        ReminderTimer => NotificationPref::ReminderTimer,
        ReminderAttendance => NotificationPref::ReminderAttendance,
        ReminderMissingTime => NotificationPref::ReminderMissingTime,
        EntryChangedByAdmin | EntryDeletedByAdmin => NotificationPref::Entries,
        BudgetThreshold => NotificationPref::Budget,
        LeaveNegativeBalance
        | LeaveMemberNegativeBalance
        | LeaveRequested
        | LeaveDecided
        | LeaveWithdrawn => NotificationPref::Leave,
        InviteAccepted | InviteDeclined | MemberJoined | MembershipRole | MembershipRemoved => {
            NotificationPref::Team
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
        AccountConnected if has("org") => ("titleOrg", "body"),
        _ => ("title", "body"),
    };
    let text = |part: &str| t(locale, &format!("notify.{}.{part}", kind.as_str()), &params);
    NotificationText { title: text(title), body: text(body) }
}

/// Something that happened, as a mail tells it.
#[derive(Clone, Debug)]
pub struct Told {
    pub kind: NotificationType,
    pub data: Value,
    /// The page it is about.
    pub link: Option<String>,
    /// Epoch milliseconds.
    pub at: i64,
}

impl Told {
    fn words(&self, locale: AppLocale, zone: &TimeZone) -> NotificationText {
        match self.data.as_object() {
            Some(data) => notification_text(self.kind, data, locale, zone),
            None => notification_text(self.kind, &Map::new(), locale, zone),
        }
    }

    /// Its own mail.
    pub fn paper(&self, locale: AppLocale, zone: &TimeZone) -> Paper {
        let say = |key: &str| t(locale, key, &[]);
        let NotificationText { title, body } = self.words(locale, zone);
        let pref = pref_of(self.kind);
        let to = self.link.clone().unwrap_or_else(|| "/".into());
        let mut blocks = vec![Block::Text(body), Block::Button(say(pref.opens()), to)];
        if pref == NotificationPref::Account {
            blocks.push(Block::Warn(say("mail.notYou.lead"), say("mail.notYou.text")));
        }
        Paper {
            subject: title,
            blocks,
            foot: pref.always().map(say).unwrap_or_default(),
            choose: pref.always().is_none(),
            ..Paper::default()
        }
    }
}

/// Nobody reads more; the list has them all.
const MOST_IN_A_MAIL: usize = 30;

/// The mail of the day: what could wait, the oldest first. There is at least one.
pub fn paper_of_the_day(all: &[Told], locale: AppLocale, zone: &TimeZone) -> Paper {
    let say = |key: &str| t(locale, key, &[]);
    let things: Vec<Thing> = all
        .iter()
        .take(MOST_IN_A_MAIL)
        .map(|told| {
            let NotificationText { title, body } = told.words(locale, zone);
            let to = told.link.clone().unwrap_or_default();
            Thing { title, text: body, at: format_instant(told.at, locale, zone), to }
        })
        .collect();
    let first = things.first().map(|thing| thing.title.clone()).unwrap_or_default();
    let subject = match all.len() {
        0 | 1 => first,
        n => t(locale, "mail.day.more", &[("first", &first), ("n", &(n - 1))]),
    };
    let mut blocks = vec![Block::Things(things)];
    if all.len() > MOST_IN_A_MAIL {
        let n = all.len() - MOST_IN_A_MAIL;
        blocks.push(Block::Text(t(locale, "mail.day.rest", &[("n", &n)])));
    }
    blocks.push(Block::Button(say("mail.open.list"), "/notifications".into()));
    Paper {
        subject,
        title: say("mail.day.title"),
        blocks,
        foot: say("mail.day.foot"),
        choose: true,
        ..Paper::default()
    }
}

/// `24.12.2026, 14:05` / `12/24/2026, 14:05`
fn format_instant(ms: i64, locale: AppLocale, zone: &TimeZone) -> String {
    let at = zone.to_datetime(jiff::Timestamp::from_millisecond(ms).unwrap_or_default());
    #[allow(clippy::cast_precision_loss)]
    let day = format_date(ms as f64, locale, zone);
    format!("{day}, {:02}:{:02}", at.hour(), at.minute())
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
    fn when_a_mail_comes() {
        use MailPreset::*;
        for &pref in NotificationPref::ALL {
            for own in [None, Some(MailWay::Never), Some(MailWay::Daily)] {
                // What guards the account or is a duty to tell comes whatever is chosen.
                if pref.always().is_some() {
                    assert!([Quiet, All, Own].iter().all(|p| pref.mail(*p, own) == MailWay::AtOnce));
                    assert!(!pref.can_be_off());
                } else {
                    assert_eq!(pref.mail(Own, own), own.unwrap_or(pref.quiet()), "{pref:?}");
                    assert_eq!(pref.mail(All, own), MailWay::AtOnce);
                }
            }
        }
        assert_eq!(NotificationPref::Team.mail(Quiet, Some(MailWay::Never)), MailWay::Daily);
    }

    #[test]
    fn what_mails_say() {
        let zone = TimeZone::get("Europe/Berlin").unwrap();
        let told = |kind, data: Value, link: Option<&str>| Told {
            kind,
            data,
            link: link.map(str::to_owned),
            at: DAY + 14 * 3_600_000 + 5 * 60_000,
        };
        let origin = "https://acta.example.org";
        let password = told(NotificationType::AccountPassword, json!({}), Some("/profile"));
        let letter = password.paper(AppLocale::De, &zone).letter(AppLocale::De, origin);
        assert_eq!(letter.subject, "Dein Passwort ist neu");
        for say in
            ["Das warst du nicht?", "Zu deinem Konto:\nhttps://acta.example.org/profile", "kommt immer"]
        {
            assert!(letter.text.contains(say), "{say}\n{}", letter.text);
        }
        assert!(!letter.text.contains("Wähle, was kommt"), "there is no choice");

        let joined = told(NotificationType::MemberJoined, json!({ "name": "Mia", "org": "Demo" }), None);
        let budget = json!({ "project": "Umbau", "percent": 80, "budget": 40 });
        let budget = told(NotificationType::BudgetThreshold, budget, Some("/projects/p-1"));
        let paper = paper_of_the_day(&[joined.clone(), budget], AppLocale::En, &zone);
        assert_eq!(paper.subject, "New member in Demo and 1 more");
        let letter = paper.letter(AppLocale::En, origin);
        for say in
            ["12/24/2026, 14:05", "https://acta.example.org/projects/p-1", "Umbau", "Choose what comes"]
        {
            assert!(letter.text.contains(say) && letter.html.contains(say), "{say}\n{}", letter.text);
        }
        assert_eq!(paper_of_the_day(&[joined], AppLocale::De, &zone).subject, "Neues Mitglied in Demo");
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
