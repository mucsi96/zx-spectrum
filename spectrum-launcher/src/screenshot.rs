//! Keeps the last screen of Fuse as the screenshot of a program: NAME.png next
//! to its tape. Programs work without one, so callers can ignore every failure.

use std::collections::BTreeMap;
use std::io::Result;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Where the patched Fuse writes its screen when it is closed.
const LAST_SCREEN: &str = ".last-screen.png";

const PNG_START: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The type and checksum of the last chunk, which is always empty.
const PNG_END: &[u8] = b"IEND\xaeB`\x82";
/// Program Tracker refuses a program with a bigger one.
const MAX_SIZE: usize = 200 * 1024;

/// When each tape was written.
type Tapes = BTreeMap<PathBuf, SystemTime>;

/// The time from starting Fuse until it is closed.
pub struct Session {
    folder: PathBuf,
    opened: Option<PathBuf>,
    before: Tapes,
}

impl Session {
    /// Call it before starting Fuse with the opened tape, if any.
    pub fn start(folder: &Path, opened: Option<&Path>) -> Result<Self> {
        // An older one would be taken for this session's if Fuse writes none.
        let _ = std::fs::remove_file(folder.join(LAST_SCREEN));
        Ok(Self {
            folder: folder.into(),
            opened: opened.map(Into::into),
            before: written(folder)?,
        })
    }

    /// Gives the last screen to the program it belongs to.
    pub fn finish(self) -> Result<()> {
        let last_screen = self.folder.join(LAST_SCREEN);
        match choose(&self.before, &written(&self.folder)?, self.opened.as_deref()) {
            Some(tape) => std::fs::rename(last_screen, tape.with_extension("png")),
            None => std::fs::remove_file(last_screen),
        }
    }
}

/// The screenshot to send with the program on this tape. A damaged or too big
/// one is left out, because the server would refuse the program because of it.
pub fn of(tape: &Path) -> Option<Vec<u8>> {
    let png = std::fs::read(tape.with_extension("png")).ok()?;
    let is_whole = png.starts_with(PNG_START) && png.ends_with(PNG_END);
    (is_whole && png.len() <= MAX_SIZE).then_some(png)
}

fn written(folder: &Path) -> Result<Tapes> {
    crate::tapes(folder)?
        .into_iter()
        .map(|tape| {
            let time = tape.metadata()?.modified()?;
            Ok((tape, time))
        })
        .collect()
}

/// The tape saved last between `before` and `after`, or else the opened one.
///
/// Compares the tapes with each other, not with the clock: the Pi has none of
/// its own, so while it is offline older tapes can seem to be from the future.
fn choose<'a>(before: &Tapes, after: &'a Tapes, opened: Option<&'a Path>) -> Option<&'a Path> {
    after
        .iter()
        .filter(|(tape, time)| before.get(*tape) != Some(*time))
        .max_by_key(|(_, time)| *time)
        .map(|(tape, _)| tape.as_path())
        .or(opened)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn tapes(tapes: &[(&str, u64)]) -> Tapes {
        let time = |seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        tapes.iter().map(|(name, seconds)| (name.into(), time(*seconds))).collect()
    }

    #[test]
    fn chooses_the_program_saved_last() {
        let before = tapes(&[("alt.tzx", 10), ("spiel.tzx", 20)]);
        for (after, opened, expected) in [
            // New, saved again, and several in one session.
            (tapes(&[("alt.tzx", 10), ("spiel.tzx", 20), ("neu.tzx", 30)]), None, "neu.tzx"),
            (tapes(&[("alt.tzx", 30), ("spiel.tzx", 20)]), None, "alt.tzx"),
            (tapes(&[("a.tzx", 31), ("alt.tzx", 32), ("spiel.tzx", 30)]), None, "alt.tzx"),
            // Saved under another name than the opened one.
            (
                tapes(&[("alt.tzx", 10), ("spiel.tzx", 20), ("neu.tzx", 30)]),
                Some("spiel.tzx"),
                "neu.tzx",
            ),
            // The clock is behind the older tapes.
            (tapes(&[("alt.tzx", 10), ("spiel.tzx", 20), ("neu.tzx", 5)]), None, "neu.tzx"),
        ] {
            let chosen = choose(&before, &after, opened.map(Path::new));
            assert_eq!(chosen, Some(Path::new(expected)));
        }
    }

    #[test]
    fn chooses_the_opened_program_when_none_was_saved() {
        let unchanged = tapes(&[("alt.tzx", 10), ("spiel.tzx", 20)]);
        let opened = Some(Path::new("alt.tzx"));
        assert_eq!(choose(&unchanged, &unchanged, opened), opened);
    }

    #[test]
    fn chooses_no_program_when_none_was_opened_or_saved() {
        let unchanged = tapes(&[("alt.tzx", 10)]);
        assert_eq!(choose(&unchanged, &unchanged, None), None);
    }

    /// An empty folder with one tape, `spiel.v2.tzx`.
    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("spectrum-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join("spiel.v2.tzx"), "tape").unwrap();
            Self(folder)
        }

        fn tape(&self) -> PathBuf {
            self.0.join("spiel.v2.tzx")
        }

        /// Opens the tape, or nothing, and closes Fuse, which writes this screen.
        fn session(&self, opened: Option<&Path>, screen: Option<&[u8]>) {
            let session = Session::start(&self.0, opened).unwrap();
            if let Some(screen) = screen {
                std::fs::write(self.0.join(LAST_SCREEN), screen).unwrap();
            }
            let _ = session.finish();
            assert!(!self.0.join(LAST_SCREEN).exists());
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn png(content: &[u8]) -> Vec<u8> {
        [PNG_START, content, PNG_END].concat()
    }

    #[test]
    fn keeps_the_last_screen_of_the_opened_program() {
        let folder = Folder::new("screen");
        folder.session(Some(&folder.tape()), Some(&png(b"1")));
        assert_eq!(of(&folder.tape()), Some(png(b"1")));
        assert!(folder.0.join("spiel.v2.png").exists());

        // Neither a session without a program nor a Fuse that writes no screen changes it.
        folder.session(None, Some(&png(b"2")));
        std::fs::write(folder.0.join(LAST_SCREEN), png(b"left over")).unwrap();
        folder.session(Some(&folder.tape()), None);
        assert_eq!(of(&folder.tape()), Some(png(b"1")));
    }

    #[test]
    fn leaves_out_a_screenshot_the_server_would_refuse() {
        let folder = Folder::new("refused-screen");
        assert_eq!(of(&folder.tape()), None);

        let biggest = MAX_SIZE - PNG_START.len() - PNG_END.len();
        let whole = png(b"screen");
        for (file, is_sent) in [
            (png(&vec![0; biggest]), true),
            (png(&vec![0; biggest + 1]), false),
            (whole[..whole.len() - 1].to_vec(), false),
            (b"text".to_vec(), false),
            (Vec::new(), false),
        ] {
            std::fs::write(folder.tape().with_extension("png"), file).unwrap();
            assert_eq!(of(&folder.tape()).is_some(), is_sent);
        }
    }
}
