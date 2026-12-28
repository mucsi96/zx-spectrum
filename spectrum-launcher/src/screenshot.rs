//! Keeps the screen of a program's last run as its screenshot: NAME.png next to
//! its tape. Programs work without one, so callers can ignore every failure.

use std::collections::BTreeMap;
use std::io::Result;
use std::path::{Path, PathBuf};

use crate::basic;

/// Where the patched Fuse writes every run of a BASIC program: the program as
/// NUMBER.bin and its screen as NUMBER.png, numbered in the order they stopped.
const RUNS: &str = ".runs";

const PNG_START: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The type and checksum of the last chunk, which is always empty.
const PNG_END: &[u8] = b"IEND\xaeB`\x82";
/// Program Tracker refuses a program with a bigger one.
const MAX_SIZE: usize = 200 * 1024;

/// The listing on each tape, or `None` without a readable BASIC program.
///
/// Code is compared as listings, because running a program can change its bytes:
/// the ROM stores the arguments of a `DEF FN` inside the line.
type Tapes = BTreeMap<PathBuf, Option<String>>;

/// The time from starting Fuse until it is closed.
pub struct Session {
    folder: PathBuf,
    before: Tapes,
}

impl Session {
    /// Call it before starting Fuse.
    pub fn start(folder: &Path) -> Result<Self> {
        // Runs left over from a power cut would be taken for this session's.
        let runs = folder.join(RUNS);
        if runs.exists() {
            std::fs::remove_dir_all(&runs)?;
        }
        std::fs::create_dir(&runs)?;
        Ok(Self { folder: folder.into(), before: listings(folder)? })
    }

    /// Gives every program the screen of the last run of exactly its saved code.
    /// One saved with other code that did not run loses its old screenshot.
    pub fn finish(self) -> Result<()> {
        let runs = self.folder.join(RUNS);
        let screens = last_screens(&runs)?;
        for (tape, code) in listings(&self.folder)? {
            let screenshot = tape.with_extension("png");
            let is_changed = self.before.get(&tape).unwrap_or(&None) != &code;
            // One program's failure must not cost the others their screenshot.
            let _ = match code.and_then(|code| screens.get(&code)) {
                Some(screen) => std::fs::write(screenshot, screen),
                None if is_changed => std::fs::remove_file(screenshot),
                None => Ok(()),
            };
        }
        std::fs::remove_dir_all(runs)
    }
}

/// The screenshot to send with the program on this tape. A damaged or too big
/// one is left out, because the server would refuse the program because of it.
pub fn of(tape: &Path) -> Option<Vec<u8>> {
    read_png(&tape.with_extension("png"))
}

fn read_png(path: &Path) -> Option<Vec<u8>> {
    let png = std::fs::read(path).ok()?;
    let is_whole = png.starts_with(PNG_START) && png.ends_with(PNG_END);
    (is_whole && png.len() <= MAX_SIZE).then_some(png)
}

fn listings(folder: &Path) -> Result<Tapes> {
    let tapes = crate::tapes(folder)?;
    Ok(tapes.into_iter().map(|tape| (tape.clone(), crate::listing(&tape).ok())).collect())
}

/// The screen of the last run of each program, by its listing.
fn last_screens(runs: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut programs: Vec<PathBuf> = std::fs::read_dir(runs)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "bin"))
        .collect();
    programs.sort();
    // A later run of the same code replaces the earlier one.
    Ok(programs
        .iter()
        .filter_map(|program| {
            let code = basic::to_text(&std::fs::read(program).ok()?).ok()?;
            Some((code, read_png(&program.with_extension("png"))?))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tape;

    const CODE: &str = "10 PRINT 1\n";
    const CHANGED: &str = "10 PRINT 2\n";

    fn png(content: &[u8]) -> Vec<u8> {
        [PNG_START, content, PNG_END].concat()
    }

    fn bytes(listing: &str) -> Vec<u8> {
        basic::from_text(listing).unwrap().bytes
    }

    /// An empty tapes folder, and what Fuse does in it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("spectrum-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir(&folder).unwrap();
            Self(folder)
        }

        fn tape(&self, name: &str) -> PathBuf {
            self.0.join(format!("{name}.tzx"))
        }

        fn save(&self, name: &str, listing: &str) {
            let tape = tape::write_tap(name, &bytes(listing), 10).unwrap();
            std::fs::write(self.tape(name), tape).unwrap();
        }

        /// A tape with a screenshot from an earlier session.
        fn save_with_screen(&self, name: &str, listing: &str, screen: &str) {
            self.save(name, listing);
            std::fs::write(self.tape(name).with_extension("png"), png(screen.as_bytes())).unwrap();
        }

        fn run_bytes(&self, number: u32, program: &[u8], screen: &[u8]) {
            let run = self.0.join(RUNS).join(format!("{number:06}"));
            std::fs::write(run.with_extension("bin"), program).unwrap();
            std::fs::write(run.with_extension("png"), screen).unwrap();
        }

        fn run(&self, number: u32, listing: &str, screen: &str) {
            self.run_bytes(number, &bytes(listing), &png(screen.as_bytes()));
        }

        fn session(&self, in_fuse: impl FnOnce()) {
            let session = Session::start(&self.0).unwrap();
            in_fuse();
            session.finish().unwrap();
            assert!(!self.0.join(RUNS).exists());
        }

        fn has_screen(&self, name: &str, expected: Option<&str>) {
            let expected = expected.map(|screen| png(screen.as_bytes()));
            assert_eq!(of(&self.tape(name)), expected, "{name}");
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn an_opened_program_gets_the_screen_of_its_last_run() {
        let folder = Folder::new("opened");
        folder.save_with_screen("spiel.v2", CODE, "old");
        folder.save_with_screen("anderes", CHANGED, "other");
        folder.session(|| {
            folder.run(1, CODE, "first");
            folder.run(2, CODE, "last");
        });
        folder.has_screen("spiel.v2", Some("last"));
        folder.has_screen("anderes", Some("other"));
        assert!(folder.0.join("spiel.v2.png").exists());
    }

    #[test]
    fn saving_and_running_can_happen_in_either_order() {
        let folder = Folder::new("order");
        folder.session(|| {
            folder.save("vorher", CODE);
            folder.run(1, CODE, "saved, then run");
            folder.run(2, CHANGED, "run, then saved");
            folder.save("nachher", CHANGED);
        });
        folder.has_screen("vorher", Some("saved, then run"));
        folder.has_screen("nachher", Some("run, then saved"));
    }

    #[test]
    fn code_changed_after_the_run_and_saved_has_no_screenshot_until_it_runs() {
        let folder = Folder::new("changed");
        folder.save_with_screen("spiel", CODE, "old");
        folder.session(|| {
            folder.run(1, CODE, "old code");
            folder.save("spiel", CHANGED);
        });
        folder.has_screen("spiel", None);

        folder.session(|| folder.run(1, CHANGED, "new code"));
        folder.has_screen("spiel", Some("new code"));
    }

    #[test]
    fn code_never_saved_leaves_every_screenshot_as_it_is() {
        let folder = Folder::new("unsaved");
        folder.save_with_screen("spiel", CODE, "old");
        folder.session(|| folder.run(1, CHANGED, "never saved"));
        folder.has_screen("spiel", Some("old"));
    }

    #[test]
    fn a_session_without_a_run_keeps_the_screenshot_of_unchanged_code() {
        let folder = Folder::new("no-run");
        folder.save_with_screen("spiel", CODE, "old");
        folder.session(|| {});
        folder.session(|| folder.save("spiel", CODE));
        folder.has_screen("spiel", Some("old"));
    }

    #[test]
    fn runs_left_over_from_a_power_cut_are_ignored() {
        let folder = Folder::new("power-cut");
        folder.save("spiel", CODE);
        let _ = Session::start(&folder.0).unwrap();
        folder.run(1, CODE, "left over");
        folder.session(|| {});
        folder.has_screen("spiel", None);
    }

    #[test]
    fn arguments_stored_by_a_run_are_no_change() {
        let folder = Folder::new("def-fn");
        let listing = "10 DEF FN a(x)=x*2\n20 PRINT FN a(3)\n";
        folder.save("doppelt", listing);
        let mut program = bytes(listing);
        // The value of x, after the 0x0e that follows its name.
        let value = program.iter().position(|b| *b == 0x0e).unwrap() + 1;
        program[value..value + 5].copy_from_slice(&[0, 0, 3, 0, 0]);
        folder.session(|| folder.run_bytes(1, &program, &png(b"6")));
        folder.has_screen("doppelt", Some("6"));
    }

    #[test]
    fn a_damaged_run_is_ignored() {
        let folder = Folder::new("damaged-run");
        folder.save("spiel", CODE);
        folder.session(|| {
            folder.run(1, CODE, "whole");
            folder.run_bytes(2, &bytes(CODE), PNG_START);
            folder.run_bytes(3, &bytes(CODE)[..5], &png(b"half a program"));
        });
        folder.has_screen("spiel", Some("whole"));
    }

    #[test]
    fn leaves_out_a_screenshot_the_server_would_refuse() {
        let folder = Folder::new("refused-screen");
        folder.save("spiel", CODE);
        let tape = folder.tape("spiel");
        assert_eq!(of(&tape), None);

        let biggest = MAX_SIZE - PNG_START.len() - PNG_END.len();
        let whole = png(b"screen");
        for (file, is_sent) in [
            (png(&vec![0; biggest]), true),
            (png(&vec![0; biggest + 1]), false),
            (whole[..whole.len() - 1].to_vec(), false),
            (b"text".to_vec(), false),
            (Vec::new(), false),
        ] {
            std::fs::write(tape.with_extension("png"), file).unwrap();
            assert_eq!(of(&tape).is_some(), is_sent);
        }
    }
}
