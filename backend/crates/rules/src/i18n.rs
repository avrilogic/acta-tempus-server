//! The language of a request and the texts the server writes itself
//! (`webui/src/lib/i18n`): refusals ([`Text`]), answers of `/mcp` and of a person's
//! report, and the notifications. Everything else is worded in the interface.

use std::borrow::Cow;
use std::fmt::{Display, Write};

use crate::agent::named;

named! {
    pub enum AppLocale {
        De = "de",
        En = "en",
    }
}

pub const DEFAULT_LOCALE: AppLocale = AppLocale::De;
pub const LOCALE_COOKIE: &str = "locale";

/// The first language of an `Accept-Language` header the app has.
pub fn locale_from_accept_language(header: &str) -> Option<AppLocale> {
    let mut wanted: Vec<(f64, &str)> = header
        .split(',')
        .map(|part| {
            let mut fields = part.trim().split(';');
            let tag = fields.next().unwrap_or("");
            let q = fields.next().and_then(|q| q.strip_prefix("q=")?.trim().parse::<f64>().ok());
            (q.filter(|q| q.is_finite()).unwrap_or(1.0), tag)
        })
        .collect();
    // Stable: the first of two equal ones wins.
    wanted.sort_by(|a, b| b.0.total_cmp(&a.0));
    wanted.iter().find_map(|(_, tag)| AppLocale::parse(&tag.split('-').next()?.to_lowercase()))
}

/// What a request says about its language; what is no language of the app
/// counts as missing.
#[derive(Clone, Copy, Debug, Default)]
pub struct LocaleSources<'a> {
    pub user: Option<&'a str>,
    pub cookie: Option<&'a str>,
    pub accept_language: Option<&'a str>,
    pub org_default: Option<&'a str>,
}

/// Account, then cookie, then `Accept-Language`, then the organisation's default.
pub fn resolve_locale(from: LocaleSources<'_>) -> AppLocale {
    let known = |s: Option<&str>| s.and_then(AppLocale::parse);
    known(from.user)
        .or_else(|| known(from.cookie))
        .or_else(|| from.accept_language.and_then(locale_from_accept_language))
        .or_else(|| known(from.org_default))
        .unwrap_or(DEFAULT_LOCALE)
}

/// A sentence in both languages, side by side where it is written. Who writes
/// it does not know who reads it: the language is chosen where the sentence
/// leaves the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub de: Cow<'static, str>,
    pub en: Cow<'static, str>,
}

impl Text {
    pub const NONE: Self = Self::same("");

    pub const fn new(de: &'static str, en: &'static str) -> Self {
        Self { de: Cow::Borrowed(de), en: Cow::Borrowed(en) }
    }

    /// No sentence but a word of the contract or of a protocol.
    pub const fn same(word: &'static str) -> Self {
        Self::new(word, word)
    }

    /// The same for what is made at runtime, or worded in one language already.
    pub fn fixed(text: impl Into<String>) -> Self {
        let text = text.into();
        Self { en: text.clone().into(), de: text.into() }
    }

    /// The text of [`t`] in both languages.
    pub fn of(key: &str, params: &[(&str, &dyn Display)]) -> Self {
        Self::from((t(AppLocale::De, key, params), t(AppLocale::En, key, params)))
    }

    /// Puts this text into a longer one of the same language.
    pub fn within(&self, de: impl FnOnce(&str) -> String, en: impl FnOnce(&str) -> String) -> Self {
        Self::from((de(&self.de), en(&self.en)))
    }

    pub fn speak(&self, locale: AppLocale) -> &str {
        match locale {
            AppLocale::De => &self.de,
            AppLocale::En => &self.en,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.de.is_empty()
    }
}

impl From<(String, String)> for Text {
    fn from((de, en): (String, String)) -> Self {
        Self { de: de.into(), en: en.into() }
    }
}

/// A [`Text`](crate::i18n::Text) with values, written as for `format!`:
/// `text!("Höchstens {limit} Tage.", "{limit} days at most.")`.
#[macro_export]
macro_rules! text {
    ($de:literal, $en:literal $(, $value:expr)* $(,)?) => {
        $crate::i18n::Text::from((format!($de $(, $value)*), format!($en $(, $value)*)))
    };
}

/// The text of `key` with its `{name}`s filled in; one without a value stays
/// as it is, an unknown key is its own text.
///
/// `t(locale, "report.sent", &[("number", &42)])`
pub fn t(locale: AppLocale, key: &str, params: &[(&str, &dyn Display)]) -> String {
    let text = match (texts(key), locale) {
        (Some((de, _)), AppLocale::De) => de,
        (Some((_, en)), AppLocale::En) => en,
        (None, _) => key,
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, name)) = rest.split_once('{') {
        out.push_str(before);
        let end = name.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(name.len());
        let value = params.iter().find(|(n, _)| *n == &name[..end]).map(|(_, value)| value);
        match (value, name[end..].strip_prefix('}')) {
            (Some(value), Some(after)) => {
                // Writing into a string does not fail.
                let _ = write!(out, "{value}");
                rest = after;
            }
            _ => {
                out.push('{');
                rest = name;
            }
        }
    }
    out + rest
}

/// German and English. What the interface shows too is word for word as in
/// `webui/src/lib/i18n/messages`.
fn texts(key: &str) -> Option<(&'static str, &'static str)> {
    Some(match key {
        "role.superadmin" => ("Superadmin", "Superadmin"),
        "role.solo" => ("Einzelnutzer", "Solo user"),
        "role.orgadmin" => ("Org-Admin", "Org admin"),
        "role.member" => ("Mitglied", "Member"),
        "mail.code" => ("Dein Code für ActaTempus", "Your code for ActaTempus"),
        "mail.choose" => ("Wähle, was kommt und wie", "Choose what comes, and how"),
        "mail.sign-up.subject" => ("{code} ist dein Code für ActaTempus", "{code} is your ActaTempus code"),
        "mail.sign-up.text" => (
            "Gib ihn auf der Seite ein, auf der du dich registrierst. Er gilt {minutes} Minuten.",
            "Enter it on the page where you are signing up. It is valid for {minutes} minutes.",
        ),
        "mail.sign-up.foot" => (
            "Du hast dich nicht registriert? Dann brauchst du nichts zu tun: Ohne den Code entsteht kein \
             Konto.",
            "You did not sign up? Then there is nothing to do: without the code there will be no account.",
        ),
        "mail.password.subject" => {
            ("{code} ist dein Code für ein neues Passwort", "{code} is your code for a new password")
        }
        "mail.password.text" => (
            "Gib ihn auf der Seite ein, auf der du ein neues Passwort angefordert hast. Er gilt {minutes} \
             Minuten.",
            "Enter it on the page where you asked for a new password. It is valid for {minutes} minutes.",
        ),
        "mail.password.foot" => (
            "Du hast kein neues Passwort angefordert? Dann brauchst du nichts zu tun: Dein Passwort \
             bleibt, wie es ist.",
            "You did not ask for a new password? Then there is nothing to do: your password stays as it is.",
        ),
        "mail.address.subject" => {
            ("{code} ist dein Code für Mails von ActaTempus", "{code} is your code for mails from ActaTempus")
        }
        "mail.address.text" => (
            "Gib ihn auf der Seite „Benachrichtigungen“ ein. Danach kommt per Mail, was du dort wählst. Er \
             gilt {minutes} Minuten.",
            "Enter it on the page “Notifications”. After that, what you choose there comes by mail. It is \
             valid for {minutes} minutes.",
        ),
        "mail.address.foot" => (
            "Du hast keinen Code angefordert? Dann brauchst du nichts zu tun: Ohne ihn kommen keine Mails.",
            "You did not ask for a code? Then there is nothing to do: without it no mails will come.",
        ),
        "mail.day.title" => ("Was seit gestern passiert ist", "What happened since yesterday"),
        "mail.day.more" => ("{first} und {n} weitere", "{first} and {n} more"),
        "mail.day.rest" => ("Und {n} weitere.", "And {n} more."),
        "mail.day.foot" => ("Einmal am Tag kommt, was warten kann.", "Once a day you get what can wait."),
        "mail.open.list" => ("Alle ansehen", "See all"),
        "mail.open.app" => ("ActaTempus öffnen", "Open ActaTempus"),
        "mail.open.account" => ("Zu deinem Konto", "Open your account"),
        "mail.open.invites" => ("Einladung ansehen", "See the invitation"),
        "mail.open.leave" => ("Im Kalender ansehen", "See it in the calendar"),
        "mail.open.time" => ("Zu deinen Zeiten", "Open your times"),
        "mail.open.budget" => ("Projekt ansehen", "See the project"),
        "mail.open.report" => ("Meldung ansehen", "See the report"),
        "mail.always.account" => (
            "Diese Mail kommt immer: Sie schützt dein Konto.",
            "This mail always comes: it guards your account.",
        ),
        "mail.always.carryover" => (
            "Diese Mail kommt immer: Deine Organisation muss dich auf verfallenden Urlaub hinweisen.",
            "This mail always comes: your organisation has to tell you that leave can forfeit.",
        ),
        "mail.notYou.lead" => ("Das warst du nicht?", "Was it not you?"),
        "mail.notYou.text" => (
            "Ändere dein Passwort: Damit sind alle anderen Sitzungen beendet. Kommst du nicht mehr hinein, \
             hilft „Passwort vergessen“ oder die Verwaltung deiner Organisation.",
            "Change your password: that ends all other sessions. If you cannot get in any more, use “Forgot \
             password” or ask the admins of your organisation.",
        ),
        "notify.account.password.title" => ("Dein Passwort ist neu", "Your password is new"),
        "notify.account.password.body" => {
            ("Alle anderen Sitzungen sind beendet.", "All other sessions have ended.")
        }
        "notify.account.connected.title" => {
            ("{provider} öffnet jetzt dein Konto", "{provider} opens your account now")
        }
        "notify.account.connected.body" => (
            "Dein Konto ist mit einem Anmeldedienst verbunden.",
            "Your account is connected to a sign-in provider.",
        ),
        // The provider of an organisation opens nothing else.
        "notify.account.connected.titleOrg" => {
            ("{provider} öffnet dir jetzt {org}", "{provider} opens {org} for you now")
        }
        "notify.account.disconnected.title" => {
            ("{provider} öffnet dein Konto nicht mehr", "{provider} no longer opens your account")
        }
        "notify.account.disconnected.body" => (
            "Die Verbindung zum Anmeldedienst ist getrennt.",
            "The connection to the sign-in provider is removed.",
        ),
        "notify.account.key.title" => ("Neuer Zugang: {name}", "New access: {name}"),
        "notify.account.key.body" => (
            "Er arbeitet in deinem Namen in {org}, bis du ihn trennst.",
            "It works in your name in {org} until you disconnect it.",
        ),
        "notify.invite.received.title" => ("Einladung zu {org}", "Invitation to {org}"),
        "notify.invite.received.body" => {
            ("{inviter} lädt dich als {role} ein.", "{inviter} invites you as {role}.")
        }
        "notify.invite.accepted.title" => ("Einladung angenommen", "Invitation accepted"),
        "notify.invite.accepted.body" => ("{name} ist {org} beigetreten.", "{name} joined {org}."),
        "notify.invite.declined.title" => ("Einladung abgelehnt", "Invitation declined"),
        "notify.invite.declined.body" => {
            ("{name} hat die Einladung zu {org} abgelehnt.", "{name} declined the invitation to {org}.")
        }
        "notify.member.joined.title" => ("Neues Mitglied in {org}", "New member in {org}"),
        "notify.member.joined.body" => {
            ("{name} ist über eine Einladung beigetreten.", "{name} joined through an invitation.")
        }
        "notify.member.joined.bodyLink" => {
            ("{name} ist über einen Beitrittslink beigetreten.", "{name} joined through a join link.")
        }
        "notify.member.joined.bodyProvider" => (
            "{name} ist über euren Anmeldedienst beigetreten.",
            "{name} joined through your sign-in provider.",
        ),
        "notify.membership.role.title" => ("Deine Rolle in {org}", "Your role in {org}"),
        "notify.membership.role.body" => ("Du bist jetzt {role} in {org}.", "You are now {role} in {org}."),
        "notify.membership.removed.title" => ("Mitgliedschaft beendet", "Membership ended"),
        "notify.membership.removed.body" => (
            "Du wurdest aus {org} entfernt. Deine Buchungen bleiben dort erhalten.",
            "You were removed from {org}. Your bookings stay there.",
        ),
        "notify.membership.removed.bodySelf" => ("{name} hat {org} verlassen.", "{name} left {org}."),
        "notify.entry.changedByAdmin.title" => ("Eintrag geändert", "Entry changed"),
        "notify.entry.changedByAdmin.body" => (
            "{admin} hat deinen Eintrag vom {date} ({project}) geändert.",
            "{admin} changed your entry of {date} ({project}).",
        ),
        "notify.entry.deletedByAdmin.title" => ("Eintrag gelöscht", "Entry deleted"),
        "notify.entry.deletedByAdmin.body" => (
            "{admin} hat deinen Eintrag vom {date} ({project}) gelöscht.",
            "{admin} deleted your entry of {date} ({project}).",
        ),
        "notify.budget.threshold.title" => ("Budget {project}: {percent} %", "Budget {project}: {percent} %"),
        "notify.budget.threshold.body" => (
            "{project} hat {percent} % des Budgets von {budget} h erreicht.",
            "{project} has used {percent} % of its {budget} h budget.",
        ),
        "notify.budget.threshold.bodyOver" => (
            "{project} hat das Budget von {budget} h aufgebraucht.",
            "{project} has used up its {budget} h budget.",
        ),
        "notify.reminder.timer.title" => {
            ("Stoppuhr läuft seit {hours} Stunden", "Timer running for {hours} hours")
        }
        "notify.reminder.timer.body" => (
            "{project} – noch aktiv? Stoppe die Uhr oder korrigiere die Zeit danach.",
            "{project} — still working? Stop the timer or correct the time afterwards.",
        ),
        "notify.reminder.attendance.title" => ("Noch eingestempelt", "Still clocked in"),
        "notify.reminder.attendance.body" => (
            "Du bist seit {date} eingestempelt. Bitte trage das Ende nach.",
            "You have been clocked in since {date}. Please add the end time.",
        ),
        "notify.reminder.missingTime.title" => ("Keine Zeiten für {date}", "No time booked for {date}"),
        "notify.reminder.missingTime.body" => (
            "Für deinen letzten Arbeitstag ist noch nichts gebucht.",
            "Nothing is booked for your last workday yet.",
        ),
        "notify.leave.negativeBalance.title" => {
            ("Urlaubskonto {year} im Minus", "Leave balance {year} negative")
        }
        "notify.leave.negativeBalance.body" => (
            "Durch den Betriebsurlaub fehlen dir {days} Urlaubstage. Die Tage bleiben bezahlt.",
            "The company closure leaves you {days} days of leave short. The days stay paid.",
        ),
        "notify.leave.memberNegativeBalance.title" => {
            ("Urlaubskonto von {name} im Minus", "{name}'s leave balance negative")
        }
        "notify.leave.memberNegativeBalance.body" => (
            "Durch den Betriebsurlaub fehlen {name} {days} Urlaubstage in {year}.",
            "The company closure leaves {name} {days} days of leave short in {year}.",
        ),
        "notify.reminder.carryover.title" => {
            ("Resturlaub {year}: {days} Tage offen", "Carry-over from {year}: {days} days left")
        }
        "notify.reminder.carryover.body" => (
            "Nimm ihn bis zum {date}. Danach kann er verfallen.",
            "Take it by {date}. After that it can forfeit.",
        ),
        "notify.leave.requested.title" => ("Urlaubsantrag von {name}", "Leave request from {name}"),
        "notify.leave.requested.body" => {
            ("{from} bis {to}, {days} Urlaubstage.", "{from} to {to}, {days} days of leave.")
        }
        "notify.leave.decided.title" => ("Urlaub genehmigt", "Leave approved"),
        "notify.leave.decided.body" => (
            "{admin} hat deinen Urlaub vom {from} bis {to} genehmigt.",
            "{admin} approved your leave from {from} to {to}.",
        ),
        "notify.leave.decided.titleDeclined" => ("Urlaubsantrag abgelehnt", "Leave request declined"),
        "notify.leave.decided.bodyDeclined" => (
            "{admin} hat deinen Antrag vom {from} bis {to} abgelehnt.",
            "{admin} declined your request from {from} to {to}.",
        ),
        "notify.leave.decided.bodyDeclinedNote" => (
            "{admin} hat deinen Antrag vom {from} bis {to} abgelehnt: {note}",
            "{admin} declined your request from {from} to {to}: {note}",
        ),
        "notify.leave.withdrawn.title" => ("Urlaub zurückgezogen", "Leave withdrawn"),
        "notify.leave.withdrawn.body" => (
            "{name} hat den Urlaub vom {from} bis {to} zurückgezogen.",
            "{name} withdrew the leave from {from} to {to}.",
        ),
        "mcp.failed" => (
            "Das hat nicht geklappt; bitte später erneut versuchen.",
            "Something went wrong; try again later.",
        ),
        "mcp.noBooking" => (
            "Dieser API-Schlüssel hat das Recht „Buchen“ nicht.",
            "This API key does not have the right to book.",
        ),
        "mcp.computer.none" => (
            "Kein Rechner gibt gerade seinen Tag frei. ActaTempus Desktop muss laufen, verbunden sein und in den Einstellungen „Agenten dürfen meinen Tag lesen“ eingeschaltet haben.",
            "No computer gives out its day right now. ActaTempus Desktop has to run, be connected, and have \"Agenten dürfen meinen Tag lesen\" switched on in its settings.",
        ),
        "mcp.computer.silent" => (
            "Der Rechner antwortet nicht; vielleicht schläft er.",
            "The computer does not answer; it may be asleep.",
        ),
        "mcp.computer.closed" => (
            "Dieser Rechner ist verbunden, gibt seinen Tag aber nicht frei. Frag die Person, ob sie das möchte: in ActaTempus Desktop unter Einstellungen → „Agenten dürfen meinen Tag lesen“.",
            "This computer is connected but does not give out its day. Ask the person whether they want that: in ActaTempus Desktop under Einstellungen → \"Agenten dürfen meinen Tag lesen\".",
        ),
        "mcp.computer.nothing" => (
            "An diesem Tag wurde auf dem Rechner nichts aufgezeichnet.",
            "Nothing was recorded on the computer that day.",
        ),
        "mcp.computer.failed" => {
            ("Der Rechner konnte den Tag nicht lesen.", "The computer could not read the day.")
        }
        "mcp.report.sent" => (
            "Gemeldet als #{number}. Die Entwickler von ActaTempus lesen die Meldung.",
            "Reported as #{number}. The developers of ActaTempus will read it.",
        ),
        "mcp.report.repeated" => (
            "Schon bekannt als #{number} ({count}×); der neue Text ist angehängt.",
            "Already known as #{number} ({count}×); the new text is attached.",
        ),
        "mcp.report.limit" => (
            "Höchstens {limit} Meldungen je Schlüssel in 24 Stunden.",
            "At most {limit} reports per key in 24 hours.",
        ),
        "notify.agentReport.received.title" => ("Neue Meldung #{number}", "New report #{number}"),
        "notify.agentReport.received.body" => ("{title}", "{title}"),
        "notify.agentReport.reopened.title" => {
            ("Meldung #{number} erneut gemeldet", "Report #{number} reported again")
        }
        "notify.agentReport.reopened.body" => ("{title}", "{title}"),
        "notify.agentReport.reply.title" => {
            ("Antwort auf deine Meldung #{number}", "Answer to your report #{number}")
        }
        "notify.agentReport.reply.body" => ("{text}", "{text}"),
        "notify.agentReport.status.title" => ("Meldung #{number}: {status}", "Report #{number}: {status}"),
        "notify.agentReport.status.body" => ("{title} — {text}", "{title} — {text}"),
        "notify.agentReport.status.bodyNoText" => ("{title}", "{title}"),
        "agentReports.status.open" => ("Offen", "Open"),
        "agentReports.status.done" => ("Erledigt", "Done"),
        "agentReports.status.discarded" => ("Verworfen", "Discarded"),
        "report.sent" => ("Gemeldet als #{number}. Danke!", "Reported as #{number}. Thank you!"),
        "report.failed" => ("Senden hat nicht geklappt.", "Sending failed."),
        "report.tooLarge" => ("Das Bild ist größer als 5 MB.", "The image is larger than 5 MB."),
        "report.badType" => ("Nur PNG, JPEG oder WebP.", "PNG, JPEG or WebP only."),
        "report.limit" => (
            "Höchstens {limit} Meldungen je Person in 24 Stunden.",
            "At most {limit} reports per person in 24 hours.",
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_with_their_values_in_both_languages() {
        let sent = |locale| t(locale, "report.sent", &[("number", &42)]);
        assert_eq!(sent(AppLocale::De), "Gemeldet als #42. Danke!");
        assert_eq!(sent(AppLocale::En), "Reported as #42. Thank you!");
        // A value is not read again, a missing one stays visible, an unknown key is its text.
        assert_eq!(
            t(AppLocale::De, "notify.invite.received.title", &[("org", &"{org}")]),
            "Einladung zu {org}"
        );
        assert_eq!(t(AppLocale::En, "notify.invite.received.title", &[]), "Invitation to {org}");
        assert_eq!(t(AppLocale::En, "no.such.key", &[]), "no.such.key");

        let text = Text::of("report.sent", &[("number", &42)]);
        assert_eq!((text.speak(AppLocale::De), text.speak(AppLocale::En)), (&*text.de, &*text.en));
        assert_eq!(text.en, "Reported as #42. Thank you!");
        let n = 3;
        assert_eq!(crate::text!("{n} von {}", "{n} of {}", 5), Text::new("3 von 5", "3 of 5"));
    }

    #[test]
    fn account_then_cookie_then_browser_then_organisation() {
        let all = LocaleSources {
            user: Some("en"),
            cookie: Some("de"),
            accept_language: Some("fr;q=0.9, en-US;q=0.8, de;q=0.7"),
            org_default: Some("de"),
        };
        assert_eq!(resolve_locale(all), AppLocale::En);
        assert_eq!(resolve_locale(LocaleSources { user: Some("fr"), ..all }), AppLocale::De);
        assert_eq!(resolve_locale(LocaleSources { user: None, cookie: None, ..all }), AppLocale::En);
        let org =
            LocaleSources { org_default: Some("en"), accept_language: Some("fr"), ..Default::default() };
        assert_eq!(resolve_locale(org), AppLocale::En);
        assert_eq!(resolve_locale(LocaleSources::default()), AppLocale::De);
        assert_eq!(locale_from_accept_language("de;q=0.5,en"), Some(AppLocale::En));
    }
}
