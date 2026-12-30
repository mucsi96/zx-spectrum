//! Prints messages on the default printer, in a thread, so the menu stays usable.

use std::io::Write;
use std::process::{Command, Stdio};
use std::thread::JoinHandle;

use anyhow::{Context, Result, ensure};

use crate::page;
use crate::tracker::Message;

/// Prints one message at a time.
pub struct Printer {
    /// The command that turns HTML into a PDF.
    weasyprint: Vec<String>,
    /// The command that hands a PDF to CUPS, which waits for a printer that is off.
    lp: Vec<String>,
    job: Option<Job>,
}

struct Job {
    title: String,
    thread: JoinHandle<Result<()>>,
}

impl Default for Printer {
    fn default() -> Self {
        let weasyprint = ["weasyprint", "-", "-"].map(Into::into).into();
        Self { weasyprint, lp: vec!["lp".into()], job: None }
    }
}

impl Printer {
    /// Starts to print this message, unless another one is still being prepared.
    /// Returns the title of the one being prepared.
    pub fn print(&mut self, message: &Message) -> &str {
        let job = self.job.get_or_insert_with(|| {
            let (weasyprint, lp) = (self.weasyprint.clone(), self.lp.clone());
            let Message { title, text, .. } = message.clone();
            Job {
                title: title.clone(),
                thread: std::thread::spawn(move || {
                    // Kept in memory, so nothing is printed when only a part is ready.
                    let pdf = pipe(&weasyprint, page::to_html(&title, &text).as_bytes())?;
                    pipe(&lp, &pdf).map(drop)
                }),
            }
        });
        &job.title
    }

    /// Tells once how it ended: the title of what is on its way to the printer,
    /// or why it isn't.
    pub fn take_result(&mut self) -> Option<Result<String>> {
        let job = self.job.take_if(|job| job.thread.is_finished())?;
        let result = job.thread.join().expect("printing doesn't panic");
        Some(result.map(|()| job.title))
    }
}

/// Runs a command with this input and returns its output. What it complains
/// about is dropped, because it would appear in the middle of the menu.
fn pipe(command: &[String], input: &[u8]) -> Result<Vec<u8>> {
    let name = &command[0];
    let mut child = Command::new(name)
        .args(&command[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("cannot start {name}"))?;
    let written = child.stdin.take().expect("it is piped").write_all(input);
    let output = child.wait_with_output()?;
    ensure!(output.status.success(), "{name} stopped with {}", output.status);
    written.with_context(|| format!("{name} did not read everything"))?;
    Ok(output.stdout)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use super::*;

    /// A printer with stand-ins for WeasyPrint and `lp`, which are shell scripts
    /// that run in a folder of their own.
    struct Test {
        printer: Printer,
        folder: PathBuf,
    }

    impl Test {
        fn new(name: &str, weasyprint: &str, lp: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("spectrum-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir(&folder).unwrap();
            let stand_in = |script: &str| {
                let script = format!("cd '{}' && {script}", folder.display());
                vec!["sh".into(), "-c".into(), script]
            };
            let printer =
                Printer { weasyprint: stand_in(weasyprint), lp: stand_in(lp), job: None };
            Self { printer, folder }
        }

        fn print(&mut self, title: &str) -> String {
            let message = Message {
                id: title.into(),
                title: title.into(),
                text: "Rate **eine** Zahl.".into(),
                read: true,
            };
            self.printer.print(&message).into()
        }

        /// The title of the printed one, or `None` if it didn't work.
        fn result(&mut self) -> Option<String> {
            let start = Instant::now();
            loop {
                if let Some(result) = self.printer.take_result() {
                    return result.ok();
                }
                assert!(start.elapsed() < Duration::from_secs(10), "it is never printed");
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        /// What `lp` got, if the stand-in writes it down.
        fn printed(&self) -> Option<String> {
            std::fs::read_to_string(self.folder.join("printed")).ok()
        }
    }

    impl Drop for Test {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    #[test]
    fn prints_the_page() {
        let mut test = Test::new("print", "echo PDF && cat", "cat >> printed");
        assert!(test.printer.take_result().is_none());
        assert_eq!(test.print("Zahlen raten"), "Zahlen raten");
        assert_eq!(test.result().as_deref(), Some("Zahlen raten"));
        let page = page::to_html("Zahlen raten", "Rate **eine** Zahl.");
        assert_eq!(test.printed(), Some(format!("PDF\n{page}")));
        assert!(test.printer.take_result().is_none());
    }

    #[test]
    fn pressed_twice() {
        let wait = "cat > /dev/null && while [ ! -e go ]; do sleep 0.01; done && echo page";
        let mut test = Test::new("twice", wait, "cat >> printed");
        test.print("Summe");
        // Also when another one is selected meanwhile.
        for title in ["Summe", "Zahlen raten"] {
            assert_eq!(test.print(title), "Summe");
        }
        std::fs::write(test.folder.join("go"), "").unwrap();
        assert_eq!(test.result().as_deref(), Some("Summe"));
        assert_eq!(test.printed().as_deref(), Some("page\n"));

        // Once it is on its way, the next one can be printed.
        assert_eq!(test.print("Zahlen raten"), "Zahlen raten");
        assert_eq!(test.result().as_deref(), Some("Zahlen raten"));
        assert_eq!(test.printed().as_deref(), Some("page\npage\n"));
    }

    #[test]
    fn no_printer_is_set_up() {
        // Like the real one, it stops without reading the page.
        let lp = "echo 'lp: Error - No default destination available.' >&2; exit 1";
        let mut test = Test::new("no-printer", "cat", lp);
        for _ in 0..2 {
            test.print("Summe");
            assert_eq!(test.result(), None);
        }
    }

    #[test]
    fn prints_nothing_without_a_whole_page() {
        let mut test = Test::new("no-page", "cat && exit 1", "cat >> printed");
        test.print("Summe");
        assert_eq!(test.result(), None);
        assert_eq!(test.printed(), None);
    }

    #[test]
    fn weasyprint_is_not_installed() {
        let mut test = Test::new("not-installed", "", "cat >> printed");
        test.printer.weasyprint = vec!["spectrum-no-such-program".into()];
        test.print("Summe");
        assert_eq!(test.result(), None);
        assert_eq!(test.printed(), None);
    }
}
