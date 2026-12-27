//! `move-to`: from the file of this installation to PostgreSQL (specs/022).

use std::path::Path;

use acta_platform::config::{Config, Storage};
use acta_platform::db::transfer::{Moved, NotMoved, transfer};
use acta_platform::{Error, Result, db};
use acta_rules::i18n::Text;

use crate::backup;
use crate::console::say;

/// Copies everything into the database of `address` and gives what to tell the
/// person: how much it was and what is left to do. The settings stay as they are.
pub async fn move_to(config: &Config, address: &str) -> Result<String> {
    let file = db::sqlite::file(&config.database_url).ok_or_else(|| {
        Error::invalid(Text::fixed(say(
            "Diese Installation nutzt schon PostgreSQL. move-to überträgt nur die Datei einer Installation ohne.",
            "This installation uses PostgreSQL already. move-to only moves the file of one without.",
        )))
    })?;
    backup::must_exist(&file).await?;
    backup::must_be_stopped(config).await?;
    let moved = transfer(&file, address).await.map_err(reason)?;
    Ok(what_now(config, &file, &moved))
}

fn reason(why: NotMoved) -> Error {
    let nothing = say("Es wurde nichts übertragen.", "Nothing was moved.");
    let why = match why {
        NotMoved::InUse => return backup::still_running(),
        // Not repeated: it may hold a password.
        NotMoved::NoAddress => say(
            "Das ist keine Adresse einer PostgreSQL-Datenbank. So sieht eine aus: \
             postgres://benutzer:passwort@rechner:5432/acta_tempus (im Passwort @ als %40, / als %2F).",
            "This is no address of a PostgreSQL database. One looks like this: \
             postgres://user:password@host:5432/acta_tempus (in the password @ as %40, / as %2F).",
        )
        .to_owned(),
        NotMoved::OtherState { file, program } if file < program => say(
            "Die Datei ist noch auf dem Stand einer älteren Version. Erst „acta-tempus migrate“ aufrufen, dann noch einmal.",
            "The file still has the state of an older version. Run \"acta-tempus migrate\" first, then try again.",
        )
        .to_owned(),
        NotMoved::OtherState { .. } => say(
            "Die Datei gehört zu einer neueren Version von ActaTempus. Mit dieser übertragen.",
            "The file belongs to a newer version of ActaTempus. Move it with that one.",
        )
        .to_owned(),
        NotMoved::OtherTables => say(
            "Die Zieldatenbank hat schon Tabellen, und es sind nicht die dieser Version. Bitte eine neue, leere Datenbank nehmen.",
            "The target has tables already, and not those of this version. Please take a new, empty database.",
        )
        .to_owned(),
        NotMoved::NotEmpty(table) => format!(
            "{} ({table})",
            say(
                "Die Zieldatenbank ist nicht leer. Bitte eine neue nehmen, mit der noch kein ActaTempus lief.",
                "The target is not empty. Please take a new one, on which no ActaTempus has run yet.",
            )
        ),
        NotMoved::Refused { table, error } => {
            format!("{} {table}: {error}", say("Eine Zeile ging nicht hinüber, Tabelle", "A row did not go over, table"))
        }
        NotMoved::Incomplete { table, file, target } => format!(
            "{} {table}: {file} / {target}",
            say(
                "Danach stimmte die Zahl der Zeilen nicht (Datei / Ziel), Tabelle",
                "Afterwards the number of rows was not the same (file / target), table",
            )
        ),
        NotMoved::Failed(error) => error.to_string(),
    };
    Error::invalid(Text::fixed(format!("{nothing} {why}")))
}

fn what_now(config: &Config, file: &Path, moved: &Moved) -> String {
    let uploads = match &config.storage {
        Storage::Fs { path } => format!(
            "{} {}\n{}",
            say(
                "Hochgeladene Dateien sind nicht dabei, sie bleiben in",
                "Uploaded files are not part of it, they stay in"
            ),
            path.display(),
            say(
                "Läuft ActaTempus ab jetzt auf einem anderen Rechner, muss dieser Ordner mit.",
                "If ActaTempus runs on another computer from now on, take this folder along.",
            )
        ),
        Storage::S3(_) => say(
            "Hochgeladene Dateien sind nicht dabei, sie bleiben im S3-Bucket.",
            "Uploaded files are not part of it, they stay in the S3 bucket.",
        )
        .to_owned(),
    };
    [
        format!(
            "{} {} {} {}.",
            say("Übertragen und nachgezählt:", "Moved and counted:"),
            moved.rows,
            say("Zeilen, Tabellen:", "rows, tables:"),
            moved.tables,
        ),
        format!(
            "{} {}",
            say("Die Datei bleibt, wie sie war:", "The file stays as it was:"),
            file.display()
        ),
        format!(
            "{}\n\n  DATABASE_URL={}\n  MIGRATE_ON_START=1\n\n{}",
            say(
                "Noch benutzt ActaTempus die Datei. Vor dem nächsten Start eintragen, als Umgebungsvariable oder in config.env:",
                "ActaTempus still uses the file. Set this before the next start, in the environment or in config.env:",
            ),
            say("<die Adresse von eben>", "<the address of just now>"),
            say(
                "Die Zeitzone (TZ) muss dieselbe bleiben: An ihr hängen die Tage.",
                "The time zone (TZ) must stay the same: the days hang on it.",
            ),
        ),
        uploads,
    ]
    .join("\n\n")
}
