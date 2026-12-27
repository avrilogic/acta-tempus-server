//! On Windows: the double click and the service (specs/021).

pub mod service;

use std::io::Write as _;
use std::process::{Command, Stdio};

use acta_platform::config::Config;
use acta_platform::{Error, Result, db};
use acta_rules::i18n::Text;
use tokio::runtime::Runtime;

use crate::commands::log_to_files;
use crate::console::say;
use crate::port::{Answers, who_answers};
use crate::{asked_to_stop, port_taken, serve};

/// Starts the program for the person at this computer and opens the browser; the
/// second time it only opens the browser. An error waits for a key, because the
/// window closes with the program.
pub fn double_click() -> Result<()> {
    let done = start();
    if let Err(e) = &done {
        eprintln!("\n{e}\n\n{}", say("Weiter mit der Eingabetaste.", "Press Enter to close."));
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    done
}

fn start() -> Result<()> {
    // The copy the service runs: its settings are not for everybody to read.
    if let Some(address) = service::address() {
        return open(&address);
    }
    let config = Config::load()?;
    let address = format!("http://localhost:{}", config.port);
    let runtime = Runtime::new()?;
    match runtime.block_on(who_answers(config.port)) {
        Answers::ActaTempus => return open(&address),
        Answers::AnotherProgram => return Err(Error::invalid(Text::fixed(port_taken(config.port)))),
        Answers::Nobody => {}
    }
    // Nobody has an account yet.
    let first_time = db::sqlite::file(&config.database_url).is_some_and(|file| !file.exists());
    let page = if first_time { "/register" } else { "" };
    log_to_files(&config)?;
    let data = config.data_dir.display().to_string();
    runtime.block_on(serve(config, asked_to_stop(), || {
        println!(
            "\n  ActaTempus: {address}\n\n  {}\n  {} {data}\n",
            say(
                "Dieses Fenster offen lassen: Wer es schließt, beendet ActaTempus.",
                "Keep this window open: closing it ends ActaTempus."
            ),
            say("Die Daten liegen in", "The data is in"),
        );
        let _ = std::io::stdout().flush();
        if let Err(e) = open(&format!("{address}{page}")) {
            tracing::warn!(error = %e, "the browser did not open");
        }
    }))
}

/// Opens an address with the browser of the person.
fn open(address: &str) -> Result<()> {
    Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", address])
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| Error::invalid(Text::fixed(format!("{address}: {e}"))))?;
    Ok(())
}
