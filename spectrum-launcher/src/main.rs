//! Program picker for the Fuse ZX Spectrum kiosk, and tools for its programs.

mod basic;
mod menu;
mod outbox;
mod screenshot;
mod settings;
mod stripes;
mod tape;
mod tracker;

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};

use crate::tracker::{Problem, Program, Tracker};

const USAGE: &str = "\
Usage:
  spectrum-launcher                      show the program menu
  spectrum-launcher run FILE             run a .bas listing (or a tape) in Fuse
  spectrum-launcher list TAPE            print the listing of a .tzx/.tap file
  spectrum-launcher tap FILE.bas OUT.tap convert a listing for any emulator
  spectrum-launcher save FILE...         store tapes and .bas listings in Program
                                         Tracker, each with the NAME.png next to it

Environment:
  SPECTRUM_TAPES  saved programs    (default: ~/tapes)
  FUSE            emulator to start (default: fuse)

Where programs are stored and sent, from the environment or else from ~/.env:
  PROGRAM_TRACKER_HOST   host name of Program Tracker, such as programs.example.com
  PROGRAM_TRACKER_TOKEN  device token from Program Tracker's Settings > Devices";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [] => menu::run(tapes_folder()?),
        ["run", file] => run(Path::new(file)),
        ["list", file] => {
            print!("{}", listing(Path::new(file))?);
            Ok(())
        }
        ["tap", from, to] => {
            std::fs::write(to, bas_to_tap(Path::new(from))?)
                .with_context(|| format!("cannot write {to}"))
        }
        ["save", ref files @ ..] if !files.is_empty() => {
            let tracker = Tracker::new(settings::load);
            save(files, |program| tracker.save(program))
        }
        ["-h" | "--help"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => bail!("{USAGE}"),
    }
}

fn tapes_folder() -> Result<PathBuf> {
    match std::env::var_os("SPECTRUM_TAPES") {
        Some(path) => Ok(path.into()),
        None => {
            let home = std::env::var_os("HOME").context("HOME is not set")?;
            Ok(Path::new(&home).join("tapes"))
        }
    }
}

fn fuse() -> Command {
    Command::new(std::env::var_os("FUSE").unwrap_or("fuse".into()))
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))
}

/// The tapes in a folder, by name.
fn tapes(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(folder)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            // Fuse's half-written files are named .NAME.tzx.tmp
            path.extension().is_some_and(|e| e == "tzx" || e == "tap")
        })
        .collect();
    paths.sort();
    Ok(paths)
}

/// The name of a tape or listing: its file name without the extension.
fn program_name(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// The text listing of the program on a tape.
fn listing(tape: &Path) -> Result<String> {
    basic::to_text(&tape::read_program(&read(tape)?)?)
}

fn is_listing(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bas"))
}

/// Reads a tape or a .bas listing, and its screenshot, into what Program
/// Tracker gets of it.
fn read_program(path: &Path) -> Result<Program> {
    let bytes =
        if is_listing(path) { read_bas(path)?.bytes } else { tape::read_program(&read(path)?)? };
    let name = program_name(path);
    Ok(Program {
        listing: basic::to_text(&bytes)?,
        tape: tape::self_starting(&name, &bytes).context("cannot make its tape")?,
        screenshot: screenshot::of(path),
        name,
    })
}

/// Stores the programs in these files. One that is wrong doesn't stop the
/// others, but a problem that all of them would have does.
fn save(files: &[&str], store: impl Fn(&Program) -> Result<(), Problem>) -> Result<()> {
    let mut failed = 0;
    for file in files {
        let path = Path::new(file);
        let program = match read_program(path) {
            Ok(program) => program,
            Err(error) => {
                eprintln!("{file}: {error:#}");
                failed += 1;
                continue;
            }
        };
        match store(&program) {
            Ok(()) if program.screenshot.is_none() && path.with_extension("png").exists() => {
                println!("{file}: stored without its screenshot, which is damaged or too big");
            }
            Ok(()) => println!("{file}: stored"),
            Err(problem @ Problem::Refused(_)) => {
                eprintln!("{file}: {problem}");
                failed += 1;
            }
            Err(problem) => bail!("{file}: {problem}"),
        }
    }
    ensure!(failed == 0, "{failed} of {} files were not stored", files.len());
    Ok(())
}

fn read_bas(path: &Path) -> Result<basic::Program> {
    let text = String::from_utf8(read(path)?).context("the listing is not UTF-8 text")?;
    basic::from_text(&text).with_context(|| path.display().to_string())
}

fn bas_to_tap(path: &Path) -> Result<Vec<u8>> {
    let program = read_bas(path)?;
    tape::write_tap(&program_name(path), &program.bytes, program.first_line)
}

fn run(path: &Path) -> Result<()> {
    let mut temporary = None;
    let tape = if is_listing(path) {
        let file = std::env::temp_dir().join(format!("spectrum-{}.tap", std::process::id()));
        std::fs::write(&file, bas_to_tap(path)?)?;
        temporary.insert(file).as_path()
    } else {
        path
    };
    let status = fuse().arg("--tape").arg(tape).status();
    if let Some(file) = &temporary {
        let _ = std::fs::remove_file(file);
    }
    let status = status.context("cannot start Fuse (is it installed? otherwise set FUSE)")?;
    ensure!(status.success(), "Fuse stopped with {status}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const LISTING: &str = "10 PRINT 1\n";
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nIEND\xaeB`\x82";

    /// A folder with these files, removed afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str, files: &[(&str, &[u8])]) -> Self {
            let folder =
                std::env::temp_dir().join(format!("spectrum-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir(&folder).unwrap();
            for (name, content) in files {
                std::fs::write(folder.join(name), content).unwrap();
            }
            Self(folder)
        }

        /// Saves these files with a server that answers like this. Returns the
        /// result and the programs the server got.
        fn save(
            &self,
            files: &[&str],
            answer: impl Fn(&Program) -> Result<(), Problem>,
        ) -> (Result<()>, Vec<Program>) {
            let paths: Vec<_> =
                files.iter().map(|file| self.0.join(file).to_str().unwrap().to_owned()).collect();
            let paths: Vec<_> = paths.iter().map(String::as_str).collect();
            let received = RefCell::new(Vec::new());
            let result = save(&paths, |program| {
                received.borrow_mut().push(program.clone());
                answer(program)
            });
            (result, received.into_inner())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tape(start_line: u16) -> Vec<u8> {
        tape::write_tap("eins", &basic::from_text(LISTING).unwrap().bytes, start_line).unwrap()
    }

    fn names(programs: &[Program]) -> Vec<&str> {
        programs.iter().map(|program| program.name.as_str()).collect()
    }

    #[test]
    fn saves_tapes_and_listings() {
        // A start line from 32768 on means that the program doesn't start by itself.
        let folder = Folder::new(
            "save",
            &[("eins.tap", &tape(0x8000)), ("eins.png", PNG), ("drei.bas", LISTING.as_bytes())],
        );
        let (result, programs) = folder.save(&["eins.tap", "drei.bas"], |_| Ok(()));
        result.unwrap();
        let expected = |name: &str, screenshot: Option<&[u8]>| Program {
            name: name.into(),
            listing: LISTING.into(),
            tape: tape::self_starting(name, &basic::from_text(LISTING).unwrap().bytes).unwrap(),
            screenshot: screenshot.map(Into::into),
        };
        assert_eq!(programs, [expected("eins", Some(PNG)), expected("drei", None)]);
    }

    #[test]
    fn a_wrong_file_does_not_stop_the_others() {
        let folder = Folder::new(
            "save-wrong",
            &[("kaputt.tap", b"x"), ("leer.tap", &tape(10)), ("gut.tap", &tape(10))],
        );
        let (result, programs) = folder.save(
            &["kaputt.tap", "fehlt.tap", "leer.tap", "gut.tap"],
            |program| match program.name.as_str() {
                "leer" => Err(Problem::Refused("The listing is empty".into())),
                _ => Ok(()),
            },
        );
        assert_eq!(names(&programs), ["leer", "gut"]);
        assert_eq!(result.unwrap_err().to_string(), "3 of 4 files were not stored");
    }

    #[test]
    fn a_problem_of_all_programs_stops() {
        let folder = Folder::new("save-stop", &[("eins.tap", &tape(10)), ("zwei.tap", &tape(10))]);
        let (result, programs) =
            folder.save(&["eins.tap", "zwei.tap"], |_| Err(Problem::NoConnection));
        assert_eq!(names(&programs), ["eins"]);
        assert!(result.unwrap_err().to_string().ends_with("no connection to Program Tracker"));
    }
}
