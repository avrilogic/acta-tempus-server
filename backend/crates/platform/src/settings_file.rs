//! `config.env` in the data directory: the settings of an installation where
//! nobody sets an environment. One `NAME=value` per line.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use acta_rules::i18n::Text;

use crate::{Error, Result};

const NAME: &str = "config.env";

const NEW: &str = "\
# ActaTempus reads this file when it starts. An environment variable wins over it.
# ActaTempus liest diese Datei beim Start. Eine Umgebungsvariable geht vor.
#
# PORT=3000
# DATABASE_URL=postgres://user:password@host:5432/acta_tempus

# Never change the zone: the days in the database hang on it.
# Die Zeitzone nie ändern: An ihr hängen die Tage in der Datenbank.
";

fn path(folder: &Path) -> PathBuf {
    folder.join(NAME)
}

fn text(folder: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path(folder)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::invalid(Text::fixed(format!("{}: {e}", path(folder).display())))),
    }
}

/// What the file in `folder` says; nothing when there is none.
pub fn read(folder: &Path) -> Result<HashMap<String, String>> {
    Ok(text(folder)?.as_deref().map(parse).unwrap_or_default())
}

/// `#` begins a comment, quotes around a value go.
fn parse(text: &str) -> HashMap<String, String> {
    let lines = text.trim_start_matches('\u{FEFF}').lines().map(str::trim);
    lines
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(name, value)| (name.trim().to_owned(), value.trim().trim_matches('"').to_owned()))
        .collect()
}

/// Sets values and leaves the other lines as they are; makes folder and file.
pub fn set(folder: &Path, values: &[(&str, &str)]) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let text = text(folder)?.unwrap_or_else(|| NEW.to_owned());
    std::fs::write(path(folder), with(&text, values))?;
    Ok(())
}

fn with(text: &str, values: &[(&str, &str)]) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for (name, value) in values {
        let line = format!("{name}={value}");
        let old = lines.iter_mut().rfind(|l| l.split_once('=').is_some_and(|(n, _)| n.trim() == *name));
        match old {
            Some(old) => *old = line,
            None => lines.push(line),
        }
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_comments() {
        let file =
            parse("\u{FEFF}# Port\r\n PORT = 3100 \r\n#HOST=x\r\nORIGIN=\"http://a.test\"\r\nnonsense\r\n");
        let found = |name: &str| file.get(name).map(String::as_str);
        assert_eq!((found("PORT"), found("ORIGIN")), (Some("3100"), Some("http://a.test")));
        assert_eq!(file.len(), 2);
    }

    #[test]
    fn a_value_is_replaced_or_added() {
        let new = with(NEW, &[("TZ", "Europe/Berlin")]);
        assert_eq!(parse(&new).len(), 1, "examples are comments");
        let changed = with(&(new + "PORT=1\n"), &[("PORT", "3100"), ("HOST", "0.0.0.0")]);
        let file = parse(&changed);
        assert_eq!((file["PORT"].as_str(), file["HOST"].as_str(), file.len()), ("3100", "0.0.0.0", 3));
        assert!(changed.starts_with("# ActaTempus"));
    }
}
