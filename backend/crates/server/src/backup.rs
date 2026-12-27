//! Copies of an installation that keeps its data in a file. With PostgreSQL the
//! server's own tools do it (docu/deploy/docker.md).

use std::path::{Path, PathBuf};

use acta_platform::config::{Config, Storage};
use acta_platform::{App, Error, Result, db, settings_file, zone::Zone};
use acta_rules::i18n::Text;

use crate::console::say;
use crate::port::{Answers, who_answers};

/// Days whose copy of the database is kept.
const DAYS: usize = 7;
/// Copies made before an update that are kept.
const UPDATES: usize = 3;

const DATABASE: &str = "acta-tempus.db";
const UPLOADS: &str = "uploads";
const DAILY: &str = "day-";
const UPDATE: &str = "before-update-";

fn folder(config: &Config) -> PathBuf {
    config.data_dir.join("backups")
}

fn now(config: &Config, format: &str) -> Result<String> {
    let zone = Zone::new(&config.time_zone)?;
    Ok(zone.at(acta_platform::now_ms()).strftime(format).to_string())
}

/// Applies the migrations that are missing; what the tables were before stays as
/// a copy, because there is no way back.
pub async fn migrate(config: &Config) -> Result<()> {
    if db::sqlite::needs_migration(&config.database_url).await? {
        let name = format!("{UPDATE}{}.db", now(config, "%Y-%m-%d-%H%M%S")?);
        copy_database(config, &folder(config).join(name)).await?;
        keep_newest(&folder(config), UPDATE, UPDATES).await?;
    }
    db::migrate(&config.database_url).await
}

/// Once a day, with the first minute the program runs on it.
pub async fn tick(app: &App) {
    if let Err(e) = daily(&app.config).await {
        tracing::error!(error = %e, "backup of the day not written");
    }
}

async fn daily(config: &Config) -> Result<()> {
    let copy = folder(config).join(format!("{DAILY}{}.db", now(config, "%Y-%m-%d")?));
    if tokio::fs::try_exists(&copy).await? {
        return Ok(());
    }
    copy_database(config, &copy).await?;
    keep_newest(&folder(config), DAILY, DAYS).await
}

/// Complete or not there: a copy that broke off never has the right name.
async fn copy_database(config: &Config, to: &Path) -> Result<()> {
    if let Some(folder) = to.parent() {
        tokio::fs::create_dir_all(folder).await?;
    }
    let part = to.with_extension("part");
    if tokio::fs::try_exists(&part).await? {
        tokio::fs::remove_file(&part).await?;
    }
    db::sqlite::copy(&config.database_url, &part).await?;
    tokio::fs::rename(&part, to).await?;
    Ok(())
}

/// Removes the oldest copies of a kind; their names are in the order of time.
async fn keep_newest(folder: &Path, kind: &str, count: usize) -> Result<()> {
    let mut found = vec![];
    let mut entries = tokio::fs::read_dir(folder).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(kind) && name.ends_with(".db") {
            found.push(name);
        }
    }
    found.sort_unstable();
    for old in found.iter().rev().skip(count) {
        tokio::fs::remove_file(folder.join(old)).await?;
    }
    Ok(())
}

fn uses_postgres() -> Error {
    Error::invalid(Text::fixed(say(
        "Diese Installation nutzt PostgreSQL. Sichern mit pg_dump, siehe docu/deploy/docker.md.",
        "This installation uses PostgreSQL. Back it up with pg_dump, see docu/deploy/docker.md.",
    )))
}

pub(crate) async fn must_exist(file: &Path) -> Result<()> {
    if tokio::fs::try_exists(file).await? {
        return Ok(());
    }
    let nothing = say("Es gibt noch keine Datenbank:", "There is no database yet:");
    Err(Error::invalid(Text::fixed(format!("{nothing} {}", file.display()))))
}

pub(crate) async fn must_be_stopped(config: &Config) -> Result<()> {
    if who_answers(config.port).await == Answers::ActaTempus { Err(still_running()) } else { Ok(()) }
}

pub(crate) fn still_running() -> Error {
    Error::invalid(Text::fixed(say(
        "ActaTempus läuft noch. Erst beenden, dann noch einmal.",
        "ActaTempus is still running. End it first, then try again.",
    )))
}

/// Database, uploads and settings in a new folder below `to`, while the program
/// runs. The database first: a row then never names a file that came later.
pub async fn full(config: &Config, to: Option<&Path>) -> Result<PathBuf> {
    let file = db::sqlite::file(&config.database_url).ok_or_else(uses_postgres)?;
    must_exist(&file).await?;
    let to = to.map_or_else(|| folder(config), Path::to_owned);
    let copy = to.join(format!("acta-tempus-{}", now(config, "%Y-%m-%d-%H%M%S")?));
    copy_database(config, &copy.join(DATABASE)).await?;
    if let Storage::Fs { path } = &config.storage {
        copy_files(path.clone(), copy.join(UPLOADS)).await?;
    }
    settings_file::set(&copy, &[("TZ", &config.time_zone)])?;
    Ok(copy)
}

/// Puts the copy `from` in the place of today's data, which moves aside. Returns
/// where it is now.
pub async fn restore(config: &Config, from: &Path) -> Result<PathBuf> {
    let file = db::sqlite::file(&config.database_url).ok_or_else(uses_postgres)?;
    let copy = from.join(DATABASE);
    if !tokio::fs::try_exists(&copy).await? {
        let none = say("Das ist keine Sicherung, es fehlt", "This is no backup, it lacks");
        return Err(Error::invalid(Text::fixed(format!("{none} {}", copy.display()))));
    }
    must_be_stopped(config).await?;
    let aside = folder(config).join(format!("replaced-{}", now(config, "%Y-%m-%d-%H%M%S")?));
    tokio::fs::create_dir_all(&aside).await?;
    // With the log of what is not yet in the file.
    for end in ["", "-wal", "-shm"] {
        let mut old = file.clone().into_os_string();
        old.push(end);
        move_aside(Path::new(&old), &aside.join(format!("{DATABASE}{end}"))).await?;
    }
    if let Some(folder) = file.parent() {
        tokio::fs::create_dir_all(folder).await?;
    }
    tokio::fs::copy(&copy, &file).await?;
    if let Storage::Fs { path } = &config.storage {
        move_aside(path, &aside.join(UPLOADS)).await?;
        copy_files(from.join(UPLOADS), path.clone()).await?;
    }
    // The days in the copy are days of its zone.
    if let Some(zone) = settings_file::read(from)?.get("TZ") {
        settings_file::set(&config.data_dir, &[("TZ", zone)])?;
    }
    Ok(aside)
}

async fn move_aside(old: &Path, to: &Path) -> Result<()> {
    if tokio::fs::try_exists(old).await? {
        tokio::fs::rename(old, to)
            .await
            .map_err(|e| Error::invalid(Text::fixed(format!("{}: {e}", old.display()))))?;
    }
    Ok(())
}

/// All files with their folders; nothing when `from` is not there.
async fn copy_files(from: PathBuf, to: PathBuf) -> Result<()> {
    fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let to = to.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy(&entry.path(), &to)?;
            } else {
                std::fs::copy(entry.path(), to)?;
            }
        }
        Ok(())
    }
    if tokio::fs::try_exists(&from).await? {
        tokio::task::spawn_blocking(move || copy(&from, &to)).await??;
    }
    Ok(())
}
