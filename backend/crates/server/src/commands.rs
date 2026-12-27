//! What the program does, by its first argument.

use std::path::{Path, PathBuf};

use acta_platform::config::Config;
use acta_platform::{Error, Result, db, version};
use acta_rules::i18n::Text;
use tokio::runtime::Runtime;
use tokio::sync::watch;
use tracing_subscriber::EnvFilter;

use crate::console::say;
use crate::move_to::move_to;
use crate::{asked_to_stop, backup, context, serve};

/// Days of logs that are kept in the data directory.
const LOGS: usize = 14;

pub fn run(arguments: &[String]) -> Result<()> {
    let command = arguments.first().map(String::as_str);
    let rest = arguments.get(1..).unwrap_or_default();
    match (command, rest) {
        #[cfg(windows)]
        (None, _) if std::env::var_os("DATABASE_URL").is_none() => crate::windows::double_click(),
        #[cfg(windows)]
        (Some("service"), []) => crate::windows::service::run(),
        #[cfg(windows)]
        (Some("install"), options) => crate::windows::service::install(options),
        #[cfg(windows)]
        (Some("uninstall"), []) => crate::windows::service::uninstall(),
        (None | Some("serve"), []) => {
            log_to_console();
            let config = Config::load()?;
            Runtime::new()?.block_on(serve(config, asked_to_stop(), || {}))
        }
        // Kubernetes: once per release, before the pods roll.
        (Some("migrate"), []) => {
            log_to_console();
            Runtime::new()?.block_on(backup::migrate(&Config::load()?))
        }
        // For the container, which has no curl.
        (Some("healthcheck"), []) => {
            let url = format!("http://127.0.0.1:{}/readyz", Config::load()?.port);
            Runtime::new()?.block_on(async { Ok(reqwest::get(url).await?.error_for_status().map(|_| ())?) })
        }
        (Some("backup"), [] | [_]) => {
            let copy =
                Runtime::new()?.block_on(backup::full(&Config::load()?, rest.first().map(Path::new)))?;
            println!("{} {}", say("Gesichert in", "Backup written to"), copy.display());
            Ok(())
        }
        (Some("restore"), [folder]) => {
            let old = Runtime::new()?.block_on(backup::restore(&Config::load()?, Path::new(folder)))?;
            println!(
                "{}\n{} {}",
                say("Wiederhergestellt.", "Restored."),
                say("Was vorher da war, liegt in", "What was there before is in"),
                old.display()
            );
            Ok(())
        }
        (Some("move-to"), [address]) => {
            println!("{}", Runtime::new()?.block_on(move_to(&Config::load()?, address))?);
            Ok(())
        }
        (Some("admin"), [email]) => {
            Runtime::new()?.block_on(make_admin(Config::load()?, email))?;
            println!("{email}: {}", say("ist jetzt Plattform-Admin", "is platform admin now"));
            Ok(())
        }
        (Some("version" | "--version" | "-V"), []) => {
            println!("ActaTempus {}", version());
            Ok(())
        }
        (Some("help" | "--help" | "-h" | "/?"), _) => {
            println!("{}", help());
            Ok(())
        }
        // What follows is not repeated: it may hold a password.
        (Some(command), _) => {
            let unknown = say(
                "Unbekannter Befehl oder andere Angaben dahinter:",
                "Unknown command, or not with that behind it:",
            );
            Err(Error::invalid(Text::fixed(format!("{unknown} {command}\n\n{}", help()))))
        }
        (None, _) => Err(Error::invalid(Text::fixed(help()))),
    }
}

fn help() -> String {
    let mut lines = vec![
        ("serve", say("startet den Server", "starts the server")),
        (
            "migrate",
            say("bringt die Datenbank auf den Stand dieser Version", "updates the database to this version"),
        ),
        ("backup [<folder>]", say("sichert Datenbank und Dateien", "copies database and files")),
        ("restore <folder>", say("holt eine Sicherung zurück", "brings a backup back")),
        (
            "move-to <postgres://…>",
            say(
                "überträgt die Daten der Datei in eine leere PostgreSQL-Datenbank",
                "moves the data of the file into an empty PostgreSQL database",
            ),
        ),
        ("admin <email>", say("macht ein Konto zum Plattform-Admin", "makes an account platform admin")),
        ("healthcheck", say("fragt den laufenden Server", "asks the running server")),
        ("version", say("nennt die Version", "names the version")),
    ];
    if cfg!(windows) {
        lines.push((
            "install [--port <n>] [--network]",
            say(
                "richtet den Windows-Dienst ein oder aktualisiert ihn",
                "sets up or updates the Windows service",
            ),
        ));
        lines.push((
            "uninstall",
            say("entfernt den Dienst; die Daten bleiben", "removes the service, the data stays"),
        ));
    }
    let lines: Vec<String> = lines.iter().map(|(name, does)| format!("  {name:<34}{does}")).collect();
    format!("ActaTempus {}\n\n{}", version(), lines.join("\n"))
}

async fn make_admin(config: Config, email: &str) -> Result<()> {
    let (_stop, shutdown) = watch::channel(false);
    let app = context(config, shutdown)?;
    let done = acta_accounts::admin::make_superadmin(&app, email).await;
    app.db.close().await;
    done
}

fn filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx::postgres::notice=warn"))
}

fn log_to_console() {
    tracing_subscriber::fmt().with_env_filter(filter()).with_writer(std::io::stderr).init();
}

/// A file per day in `logs`, for a program that nobody watches.
pub fn log_to_files(config: &Config) -> Result<PathBuf> {
    let folder = config.data_dir.join("logs");
    std::fs::create_dir_all(&folder)?;
    let files = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("acta-tempus")
        .filename_suffix("log")
        .max_log_files(LOGS)
        .build(&folder)?;
    tracing_subscriber::fmt().with_env_filter(filter()).with_ansi(false).with_writer(files).init();
    Ok(folder)
}

/// The database in words, without its password.
pub fn database_name(config: &Config) -> String {
    match db::sqlite::file(&config.database_url) {
        Some(file) => format!("SQLite, {}", file.display()),
        None => "PostgreSQL".to_owned(),
    }
}
