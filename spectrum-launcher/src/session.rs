//! The time from starting Fuse until it is closed: what he saves and runs in it
//! becomes changes for Program Tracker while it is still running.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};

use crate::library::Change;
use crate::tracker::{Program, StoredProgram};
use crate::{basic, tape};

/// Where the patched Fuse writes every run of a BASIC program: the program as
/// NUMBER.bin and then its screen as NUMBER.png, numbered in the order they stopped.
const RUNS: &str = ".runs";
/// How often the folder is looked at. It is in memory, so this costs nothing.
const LOOK_EVERY: Duration = Duration::from_millis(500);

const PNG_START: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The type and checksum of the last chunk, which is always empty.
const PNG_END: &[u8] = b"IEND\xaeB`\x82";
/// Program Tracker refuses a program with a bigger one.
const MAX_SIZE: usize = 200 * 1024;

/// Runs Fuse until it is closed, with this program loaded but not started.
/// Hands over every change at once. Returns the names of what he saved that is
/// no BASIC program, which Program Tracker can't keep.
pub fn play(
    programs: &[StoredProgram],
    open: Option<&StoredProgram>,
    mut store: impl FnMut(Change),
) -> Result<Vec<String>> {
    let folder = Folder::new(&memory()?)?;
    let mut fuse = crate::fuse();
    fuse.args(["--full-screen", "--no-statusbar"])
        // Tells the patched Fuse where SAVE "name" and the screens of runs go.
        .env("FUSE_SAVE_DIR", &folder.0);
    if let Some(program) = open {
        // Not .tzx, so it isn't taken for something he saved.
        let tape = folder.0.join("opened.tap");
        std::fs::write(&tape, tape::waiting(&program.name, &bytes_of(program)?)?)?;
        fuse.arg("--tape").arg(tape);
    }

    let mut session = Session::new(programs);
    let mut fuse = fuse.spawn()?;
    loop {
        // Asked before looking, so nothing written until the end is missed.
        let is_closed = fuse.try_wait()?.is_some();
        session.look(&folder, &mut store);
        if is_closed {
            return Ok(session.not_basic);
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

/// The program area of a stored program.
pub fn bytes_of(program: &StoredProgram) -> Result<Vec<u8>> {
    match program.tape.as_deref().map(tape::read_program) {
        Some(Ok(bytes)) => Ok(bytes),
        _ => Ok(basic::from_text(&program.listing)?.bytes),
    }
}

/// The picture in this file. A damaged or too big one is left out, because the
/// server would refuse the program because of it.
pub fn read_screen(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok().filter(|png| is_whole(png) && is_accepted(png))
}

fn is_whole(png: &[u8]) -> bool {
    png.starts_with(PNG_START) && png.ends_with(PNG_END)
}

fn is_accepted(png: &[u8]) -> bool {
    png.len() <= MAX_SIZE
}

/// Where files are kept in memory. Without it, they would end up on the SD card.
fn memory() -> Result<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .context("XDG_RUNTIME_DIR is not set")
}

/// The latest version of a program.
struct Latest {
    /// The listing of its bytes. Code is compared as listings, because running a
    /// program can change its bytes: the ROM stores the arguments of a `DEF FN`
    /// inside the line.
    code: String,
    /// What is stored again to add a screen.
    program: Program,
}

/// Decides which screen belongs to which program: that of the last run of
/// exactly its code.
struct Session {
    latest: BTreeMap<String, Latest>,
    /// The screen of the last run in this session, by code.
    screens: BTreeMap<String, Vec<u8>>,
    not_basic: Vec<String>,
}

impl Session {
    fn new(programs: &[StoredProgram]) -> Self {
        let latest = programs
            .iter()
            .filter_map(|stored| {
                let bytes = bytes_of(stored).ok()?;
                let program = Program {
                    name: stored.name.clone(),
                    // As it is stored, or else it would become a new version.
                    listing: stored.listing.clone(),
                    tape: tape::self_starting(&stored.name, &bytes).ok()?,
                    screenshot: None,
                };
                Some((stored.name.clone(), Latest { code: basic::to_text(&bytes).ok()?, program }))
            })
            .collect();
        Self { latest, screens: BTreeMap::new(), not_basic: Vec::new() }
    }

    /// Takes what Fuse wrote since the last look. Runs come first: one before a
    /// save belongs to the code before it, and one after it finds the same code.
    fn look(&mut self, folder: &Folder, store: &mut impl FnMut(Change)) {
        for (program, screen) in folder.take_runs() {
            self.ran(&program, screen).into_iter().for_each(&mut *store);
        }
        for (name, tape) in folder.take_saves() {
            self.saved(name, &tape).into_iter().for_each(&mut *store);
        }
    }

    /// Gives the screen to every program with exactly this code.
    fn ran(&mut self, program: &[u8], screen: Vec<u8>) -> Vec<Change> {
        let Ok(code) = basic::to_text(program) else { return Vec::new() };
        let changes = self
            .latest
            .values()
            .filter(|latest| latest.code == code)
            .map(|latest| {
                Change::Screen(Program {
                    screenshot: Some(screen.clone()),
                    ..latest.program.clone()
                })
            })
            .collect();
        self.screens.insert(code, screen);
        changes
    }

    fn saved(&mut self, name: String, tape: &[u8]) -> Option<Change> {
        let read = || -> Result<(String, Vec<u8>)> {
            let bytes = tape::read_program(tape)?;
            Ok((basic::to_text(&bytes)?, tape::self_starting(&name, &bytes)?))
        };
        let Ok((code, tape)) = read() else {
            self.not_basic.push(name);
            return None;
        };
        let program =
            Program { name: name.clone(), listing: code.clone(), tape, screenshot: None };
        let screenshot = self.screens.get(&code).cloned();
        self.latest.insert(name, Latest { code, program: program.clone() });
        Some(Change::Saved(Program { screenshot, ..program }))
    }
}

/// The folder in memory that Fuse writes to, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(parent: &Path) -> io::Result<Self> {
        let folder = parent.join(format!("spectrum-{}", std::process::id()));
        // One left over from a crash.
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir(&folder)?;
        let folder = Self(folder);
        std::fs::create_dir(folder.0.join(RUNS))?;
        Ok(folder)
    }

    /// The programs that ran and their screens, in this order. A run whose
    /// screen is still being written stays for the next look.
    fn take_runs(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut programs = files(&self.0.join(RUNS), "bin");
        programs.sort();
        programs
            .iter()
            .filter_map(|program| {
                let picture = program.with_extension("png");
                let screen = std::fs::read(&picture).ok().filter(|png| is_whole(png))?;
                let bytes = std::fs::read(program).ok()?;
                let _ = std::fs::remove_file(program);
                let _ = std::fs::remove_file(picture);
                is_accepted(&screen).then_some((bytes, screen))
            })
            .collect()
    }

    /// The names and tapes he saved, in this order.
    fn take_saves(&self) -> Vec<(String, Vec<u8>)> {
        // Fuse's half-written tapes are named .NAME.tzx.tmp
        let mut tapes = files(&self.0, "tzx");
        tapes.sort_by_key(|tape| tape.metadata().and_then(|file| file.modified()).ok());
        let taken = self.0.join("taken");
        tapes
            .iter()
            .filter_map(|tape| {
                // Fuse may save the same name again at any time. Moved away first,
                // the newer tape can't be deleted by mistake.
                std::fs::rename(tape, &taken).ok()?;
                Some((crate::program_name(tape), std::fs::read(&taken).ok()?))
            })
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == extension))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "10 PRINT 1\n";
    const CHANGED: &str = "10 PRINT 2\n";

    fn png(content: &str) -> Vec<u8> {
        [PNG_START, content.as_bytes(), PNG_END].concat()
    }

    fn bytes(listing: &str) -> Vec<u8> {
        basic::from_text(listing).unwrap().bytes
    }

    fn stored(name: &str, listing: &str) -> StoredProgram {
        StoredProgram {
            id: format!("id of {name}"),
            name: name.into(),
            favorite: false,
            listing: listing.into(),
            tape: Some(tape::self_starting(name, &bytes(listing)).unwrap()),
        }
    }

    fn program(name: &str, listing: &str, screen: Option<&str>) -> Program {
        Program {
            name: name.into(),
            listing: listing.into(),
            tape: tape::self_starting(name, &bytes(listing)).unwrap(),
            screenshot: screen.map(png),
        }
    }

    fn saved(name: &str, listing: &str, screen: Option<&str>) -> Change {
        Change::Saved(program(name, listing, screen))
    }

    fn screen(name: &str, listing: &str, screen: &str) -> Change {
        Change::Screen(program(name, listing, Some(screen)))
    }

    /// A session, and what Fuse writes in it.
    struct Fuse {
        folder: Folder,
        session: Session,
        runs: u32,
        parent: PathBuf,
    }

    impl Fuse {
        fn start(test: &str, programs: &[StoredProgram]) -> Self {
            let parent =
                std::env::temp_dir().join(format!("spectrum-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&parent);
            std::fs::create_dir(&parent).unwrap();
            let folder = Folder::new(&parent).unwrap();
            Self { folder, session: Session::new(programs), runs: 0, parent }
        }

        fn write_run(&mut self, program: &[u8], screen: &[u8]) {
            self.runs += 1;
            let run = self.folder.0.join(RUNS).join(format!("{:06}", self.runs));
            std::fs::write(run.with_extension("bin"), program).unwrap();
            std::fs::write(run.with_extension("png"), screen).unwrap();
        }

        fn write_tape(&self, name: &str, tape: &[u8]) {
            std::fs::write(self.folder.0.join(format!("{name}.tzx")), tape).unwrap();
        }

        fn look(&mut self) -> Vec<Change> {
            let mut changes = Vec::new();
            self.session.look(&self.folder, &mut |change| changes.push(change));
            changes
        }

        fn run(&mut self, listing: &str, screen: &str) -> Vec<Change> {
            self.write_run(&bytes(listing), &png(screen));
            self.look()
        }

        fn save(&mut self, name: &str, listing: &str) -> Vec<Change> {
            self.write_tape(name, &tape::write_tap(name, &bytes(listing), 0x8000).unwrap());
            self.look()
        }
    }

    impl Drop for Fuse {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.parent);
        }
    }

    #[test]
    fn a_save_is_stored_once() {
        let mut fuse = Fuse::start("save", &[]);
        assert_eq!(fuse.save("zaehlen", CODE), [saved("zaehlen", CODE, None)]);
        assert_eq!(fuse.look(), []);
        // The same name again is a save of its own.
        assert_eq!(fuse.save("zaehlen", CHANGED), [saved("zaehlen", CHANGED, None)]);
    }

    #[test]
    fn a_run_adds_its_screen_to_the_opened_program() {
        let mut fuse =
            Fuse::start("opened", &[stored("spiel", CODE), stored("anderes", CHANGED)]);
        assert_eq!(fuse.run(CODE, "first"), [screen("spiel", CODE, "first")]);
        assert_eq!(fuse.run(CODE, "last"), [screen("spiel", CODE, "last")]);
    }

    #[test]
    fn saving_and_running_can_happen_in_either_order() {
        let mut fuse = Fuse::start("order", &[]);
        assert_eq!(fuse.save("vorher", CODE), [saved("vorher", CODE, None)]);
        assert_eq!(fuse.run(CODE, "1"), [screen("vorher", CODE, "1")]);

        assert_eq!(fuse.run(CHANGED, "2"), []);
        assert_eq!(fuse.save("nachher", CHANGED), [saved("nachher", CHANGED, Some("2"))]);
    }

    #[test]
    fn changed_code_has_no_screen_until_it_runs() {
        let mut fuse = Fuse::start("changed", &[stored("spiel", CODE)]);
        fuse.run(CODE, "old code");
        assert_eq!(fuse.save("spiel", CHANGED), [saved("spiel", CHANGED, None)]);
        // The code before is no longer the latest.
        assert_eq!(fuse.run(CODE, "old code"), []);
        assert_eq!(fuse.run(CHANGED, "new code"), [screen("spiel", CHANGED, "new code")]);
    }

    #[test]
    fn a_run_and_then_a_save_of_changed_code_between_two_looks() {
        let mut fuse = Fuse::start("one-look", &[stored("spiel", CODE)]);
        fuse.write_run(&bytes(CODE), &png("1"));
        assert_eq!(
            fuse.save("spiel", CHANGED),
            [screen("spiel", CODE, "1"), saved("spiel", CHANGED, None)]
        );
    }

    #[test]
    fn code_never_saved_changes_nothing() {
        let mut fuse = Fuse::start("unsaved", &[stored("spiel", CODE)]);
        assert_eq!(fuse.run(CHANGED, "never saved"), []);
    }

    #[test]
    fn programs_with_the_same_code_all_get_the_screen() {
        let mut fuse = Fuse::start("same-code", &[stored("eins", CODE)]);
        fuse.save("zwei", CODE);
        assert_eq!(fuse.run(CODE, "1"), [screen("eins", CODE, "1"), screen("zwei", CODE, "1")]);
    }

    #[test]
    fn arguments_stored_by_a_run_are_no_change() {
        let listing = "10 DEF FN a(x)=x*2\n20 PRINT FN a(3)\n";
        let mut fuse = Fuse::start("def-fn", &[stored("doppelt", listing)]);
        let mut program = bytes(listing);
        // The value of x, after the 0x0e that follows its name.
        let value = program.iter().position(|b| *b == 0x0e).unwrap() + 1;
        program[value..value + 5].copy_from_slice(&[0, 0, 3, 0, 0]);
        fuse.write_run(&program, &png("6"));
        assert_eq!(fuse.look(), [screen("doppelt", listing, "6")]);
    }

    #[test]
    fn a_program_stored_without_a_tape_keeps_its_listing() {
        // The Spectrum ends it with a newline, and sending that would make a new version.
        let listing = "10 PRINT 1";
        let mut fuse =
            Fuse::start("no-tape", &[StoredProgram { tape: None, ..stored("spiel", listing) }]);
        assert_eq!(fuse.run(CODE, "1"), [screen("spiel", listing, "1")]);
    }

    #[test]
    fn a_half_written_picture_waits_for_the_next_look() {
        let mut fuse = Fuse::start("half-written", &[stored("spiel", CODE)]);
        let whole = png("whole");
        fuse.write_run(&bytes(CODE), &whole[..whole.len() - 1]);
        assert_eq!(fuse.look(), []);
        std::fs::write(fuse.folder.0.join(RUNS).join("000001.png"), whole).unwrap();
        assert_eq!(fuse.look(), [screen("spiel", CODE, "whole")]);
    }

    #[test]
    fn a_damaged_run_is_ignored() {
        let mut fuse = Fuse::start("damaged", &[stored("spiel", CODE)]);
        fuse.write_run(&bytes(CODE)[..5], &png("half a program"));
        fuse.write_run(&bytes(CODE), &png(&"x".repeat(MAX_SIZE)));
        assert_eq!(fuse.look(), []);
    }

    #[test]
    fn something_else_than_basic_is_not_stored() {
        let mut fuse = Fuse::start("not-basic", &[]);
        let mut screen = tape::write_tap("bild", &[0; 6912], 0).unwrap();
        screen[3] = 3; // the type CODE
        fuse.write_tape("bild", &screen);
        assert_eq!(fuse.look(), []);
        assert_eq!(fuse.session.not_basic, ["bild"]);
    }

    #[test]
    fn nothing_is_left_after_a_session() {
        let mut fuse = Fuse::start("left-over", &[]);
        fuse.save("spiel", CODE);
        let folder = fuse.folder.0.clone();
        assert!(folder.exists());
        drop(fuse);
        assert!(!folder.exists());
    }

    #[test]
    fn leaves_out_a_picture_the_server_would_refuse() {
        let file = std::env::temp_dir().join(format!("spectrum-{}.png", std::process::id()));
        let biggest = MAX_SIZE - PNG_START.len() - PNG_END.len();
        let whole = png("screen");
        for (content, is_sent) in [
            (png(&"x".repeat(biggest)), true),
            (png(&"x".repeat(biggest + 1)), false),
            (whole[..whole.len() - 1].to_vec(), false),
            (b"text".to_vec(), false),
            (Vec::new(), false),
        ] {
            std::fs::write(&file, content).unwrap();
            assert_eq!(read_screen(&file).is_some(), is_sent);
        }
        std::fs::remove_file(&file).unwrap();
        assert_eq!(read_screen(&file), None);
    }
}
