//! Where programs are sent: the host name and device token of Program Tracker,
//! from the environment or else from `~/.env`.
//!
//! Errors are shown on the screen, so they are German and never quote a value: it
//! could be the token.

use std::collections::HashMap;
use std::path::Path;

const HOST: &str = "PROGRAM_TRACKER_HOST";
const TOKEN: &str = "PROGRAM_TRACKER_TOKEN";

/// Has no `Debug`, so the token cannot end up in a message by accident.
pub struct Server {
    /// Scheme and host, without a slash at the end.
    pub origin: String,
    pub token: String,
}

/// Reads the settings, or says what a grown-up has to fix.
pub fn load() -> Result<Server, String> {
    let home = std::env::var_os("HOME").ok_or("HOME fehlt")?;
    read(&Path::new(&home).join(".env"), |name| std::env::var(name).ok())
}

fn read(file: &Path, environment: impl Fn(&str) -> Option<String>) -> Result<Server, String> {
    // A file that is missing or damaged only matters for what the environment lacks.
    let file = read_file(file);
    let setting = |name: &str| {
        let from_file = || match &file {
            Ok(values) => Ok(values.get(name).cloned().unwrap_or_default()),
            Err(problem) => Err(problem.clone()),
        };
        let value = match environment(name).filter(|value| !value.is_empty()) {
            Some(value) => value,
            None => from_file()?,
        };
        if value.is_empty() { Err(format!("{name} fehlt in ~/.env")) } else { Ok(value) }
    };

    let host = setting(HOST)?;
    if !host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
        return Err(format!("{HOST} darf nur ein Hostname sein"));
    }
    let token = setting(TOKEN)?;
    if !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(format!("{TOKEN} ist kein Geräte-Token"));
    }
    Ok(Server { origin: format!("https://{host}"), token })
}

fn read_file(file: &Path) -> Result<HashMap<String, String>, String> {
    dotenvy::from_path_iter(file).and_then(Iterator::collect).map_err(|error| match error {
        dotenvy::Error::Io(error) if error.kind() == std::io::ErrorKind::NotFound => {
            "~/.env fehlt".into()
        }
        dotenvy::Error::Io(_) => "~/.env ist nicht lesbar".into(),
        // The original message quotes the line.
        _ => "eine Zeile in ~/.env ist nicht NAME=Wert".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::report;
    use crate::outbox::Outcome;

    /// Reads a file with this content, or a missing one, and these variables.
    fn read_with(content: Option<&str>, environment: &[(&str, &str)]) -> Result<Server, String> {
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let file =
            std::env::temp_dir().join(format!("spectrum-env-{}-{count}", std::process::id()));
        if let Some(content) = content {
            std::fs::write(&file, content).unwrap();
        }
        let result = read(&file, |name| {
            environment.iter().find(|(n, _)| *n == name).map(|(_, value)| value.to_string())
        });
        let _ = std::fs::remove_file(&file);
        result
    }

    fn problem(content: Option<&str>) -> String {
        let problem = read_with(content, &[]).err().expect("should not be accepted");
        assert_fits_the_menu(&problem);
        problem
    }

    fn assert_fits_the_menu(problem: &str) {
        let outcome = ("spiel".into(), Outcome::NotSetUp(problem.into()));
        let sentence = report(Some("spiel"), &[outcome]);
        assert!(sentence.contains(problem) && sentence.chars().count() <= 80, "{sentence}");
    }

    #[test]
    fn reads_the_example() {
        let server = read_with(Some(include_str!("../.env.example")), &[]).ok().unwrap();
        assert_eq!(server.origin, "https://programs.example.com");
        assert_eq!(server.token, "paste-the-device-token-here");
    }

    #[test]
    fn the_environment_wins() {
        let file = "PROGRAM_TRACKER_HOST=file.example.com\nPROGRAM_TRACKER_TOKEN=file\n";
        let server = read_with(Some(file), &[(TOKEN, "variable")]).ok().unwrap();
        assert_eq!(server.origin, "https://file.example.com");
        assert_eq!(server.token, "variable");

        let both = [(HOST, "variable.example.com"), (TOKEN, "variable")];
        assert_eq!(read_with(None, &both).ok().unwrap().origin, "https://variable.example.com");
    }

    #[test]
    fn says_what_is_missing() {
        assert_eq!(problem(None), "~/.env fehlt");
        assert_eq!(problem(Some("")), "PROGRAM_TRACKER_HOST fehlt in ~/.env");
        assert_eq!(
            problem(Some("PROGRAM_TRACKER_HOST=programs.example.com\nPROGRAM_TRACKER_TOKEN=\n")),
            "PROGRAM_TRACKER_TOKEN fehlt in ~/.env"
        );
    }

    #[test]
    fn takes_only_a_host_name() {
        for host in ["http://programs.example.com", "programs.example.com/x", "a@b", "a:80"] {
            let file = format!("PROGRAM_TRACKER_HOST={host}\nPROGRAM_TRACKER_TOKEN=t\n");
            assert_eq!(problem(Some(&file)), "PROGRAM_TRACKER_HOST darf nur ein Hostname sein");
        }
    }

    #[test]
    fn says_when_the_file_is_unreadable() {
        // A folder can be opened but not read.
        let problem = read(&std::env::temp_dir(), |_| None).err().unwrap();
        assert_eq!(problem, "~/.env ist nicht lesbar");
        assert_fits_the_menu(&problem);
    }

    #[test]
    fn never_quotes_the_token() {
        let host = "PROGRAM_TRACKER_HOST=programs.example.com";
        for (line, expected) in [
            ("PROGRAM_TRACKER_TOKEN secret", "eine Zeile in ~/.env ist nicht NAME=Wert"),
            (
                "PROGRAM_TRACKER_TOKEN='secret with spaces'",
                "PROGRAM_TRACKER_TOKEN ist kein Geräte-Token",
            ),
        ] {
            assert_eq!(problem(Some(&format!("{host}\n{line}\n"))), expected);
        }
    }
}
