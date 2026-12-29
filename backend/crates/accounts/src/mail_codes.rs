//! Codes sent by mail, to show that an address belongs to whoever typed it
//! (specs/023 FR-010 to FR-012). Eight digits instead of a link: the program does
//! not always know its public address, and the form stays open where it is.

use acta_platform::db;
use acta_platform::ids::new_id;
use acta_platform::{App, Error, Kind, Result, counters, now_ms};
use acta_rules::i18n::{AppLocale, Text, t};
use acta_rules::paper::{Block, Letter, Paper};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::fields::{FormResult, at};

const MINUTES: i64 = 30;
const TRIES: i32 = 5;
const DAY_SEC: i64 = 24 * 60 * 60;
/// With five tries each, guessing takes thousands of years.
const PER_ADDRESS: i32 = 10;
/// An office signs up from one address of the internet.
const PER_CLIENT: i32 = 100;

const NOT_SENT: Text = Text::new(
    "Die Mail konnte nicht verschickt werden. Bitte versuche es später noch einmal.",
    "The mail could not be sent. Please try again later.",
);
const TOO_MANY: Text = Text::new(
    "Heute wurden schon viele Codes verschickt. Bitte versuche es morgen noch einmal.",
    "Many codes have been sent today already. Please try again tomorrow.",
);
pub(crate) const WRONG: Text =
    Text::new("Der Code stimmt nicht oder ist abgelaufen.", "The code is wrong or has expired.");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    SignUp,
    Password,
    /// News may come to the address (specs/027).
    Address,
}

impl Purpose {
    fn as_str(self) -> &'static str {
        match self {
            Purpose::SignUp => "sign-up",
            Purpose::Password => "password",
            Purpose::Address => "address",
        }
    }
}

fn hash(purpose: Purpose, email: &str, code: &str) -> String {
    hex::encode(Sha256::digest(format!("{}\n{email}\n{code}", purpose.as_str())))
}

/// A new code; the one before it is no longer good. `email` is in lower case,
/// `client` the address of the browser where it is known.
pub async fn new_code(app: &App, purpose: Purpose, email: &str, client: Option<&str>) -> Result<String> {
    // Hashed so that neither address ends up in the table.
    let key = |of: &str| format!("acta:rl:code:{}", hex::encode(Sha256::digest(of.as_bytes())));
    let counted = [(Some(email), PER_ADDRESS), (client, PER_CLIENT)];
    for (of, most) in counted.into_iter().filter_map(|(of, most)| Some((of?, most))) {
        if counters::bump(&app.db, &key(of), DAY_SEC, None).await? > most {
            return Err(Error::new(Kind::TooMany, TOO_MANY));
        }
    }
    let code = format!("{:08}", rand::random_range(0..100_000_000));
    db::query(
        "insert into mail_codes (purpose, email, code_hash, tries, expires_at) values ($1, $2, $3, 0, $4)
         on conflict (purpose, email) do update set
           code_hash = excluded.code_hash, tries = 0, expires_at = excluded.expires_at",
    )
    .bind(purpose.as_str())
    .bind(email)
    .bind(hash(purpose, email, &code))
    .bind(now_ms() + MINUTES * 60_000)
    .execute(&app.db)
    .await?;
    Ok(code)
}

fn letter(app: &App, purpose: Purpose, code: &str, locale: AppLocale) -> Letter {
    let shown = format!("{} {}", &code[..4], &code[4..]);
    let say = |part: &str| {
        let key = format!("mail.{}.{part}", purpose.as_str());
        t(locale, &key, &[("code", &shown), ("minutes", &MINUTES)])
    };
    let paper = Paper {
        subject: say("subject"),
        blocks: vec![Block::Text(say("text"))],
        foot: say("foot"),
        code: shown.clone(),
        ..Paper::default()
    };
    paper.letter(locale, &app.config.origin)
}

pub async fn send(app: &App, purpose: Purpose, email: &str, code: &str, locale: AppLocale) -> Result<()> {
    let letter = letter(app, purpose, code, locale);
    app.mail.send(&new_id("mail"), email, &letter).await.map_err(|e| {
        tracing::error!(error = %e, "mail not sent");
        Error::new(Kind::Unavailable, NOT_SENT)
    })
}

/// Counts a try and compares. Each code has five; what is typed around the
/// digits does not matter.
pub async fn check(app: &App, purpose: Purpose, email: &str, typed: &str) -> FormResult<()> {
    let typed: String = typed.chars().filter(char::is_ascii_digit).collect();
    let stored: Option<String> = db::query_scalar(
        "update mail_codes set tries = tries + 1
         where purpose = $1 and email = $2 and expires_at > $3 and tries < $4 returning code_hash",
    )
    .bind(purpose.as_str())
    .bind(email)
    .bind(now_ms())
    .bind(TRIES)
    .fetch_optional(&app.db)
    .await?;
    let given = hash(purpose, email, &typed);
    if stored.is_some_and(|stored| bool::from(stored.as_bytes().ct_eq(given.as_bytes()))) {
        return Ok(());
    }
    Err(at("code", Error::invalid(WRONG)))
}

/// A code works once.
pub async fn forget(app: &App, purpose: Purpose, email: &str) -> Result<()> {
    db::query("delete from mail_codes where purpose = $1 and email = $2")
        .bind(purpose.as_str())
        .bind(email)
        .execute(&app.db)
        .await?;
    Ok(())
}

/// Removes what has expired; the scheduler calls it.
pub async fn prune(app: &App) -> Result<()> {
    db::query("delete from mail_codes where expires_at <= $1").bind(now_ms()).execute(&app.db).await?;
    Ok(())
}
