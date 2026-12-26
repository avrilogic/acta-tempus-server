//! Runs the program.

use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match acta_server::commands::run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("acta-tempus: {e}");
            ExitCode::FAILURE
        }
    }
}
