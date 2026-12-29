//! The fullscreen menu shown on the Spectrum's screen. Its texts are German.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use anyhow::{Context, Result};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Margin};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, List, ListState, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};

use crate::basic::{Kind, Piece};
use crate::outbox::{Outbox, Outcome, Program};
use crate::stripes::{self, Stripes};
use crate::{basic, program_name, screenshot, settings, tape};

enum Item {
    New,
    Program {
        path: PathBuf,
        name: String,
        /// `None` without a readable BASIC program.
        listing: Option<Vec<Vec<Piece>>>,
    },
    ShutDown,
}

struct Menu {
    tapes: PathBuf,
    outbox: Arc<Outbox>,
    items: Vec<Item>,
    list: ListState,
    status: String,
    sending: bool,
    results: (Sender<String>, Receiver<String>),
}

pub fn run(tapes: PathBuf) -> Result<()> {
    std::fs::create_dir_all(&tapes)?;
    let mut menu = Menu::new(tapes)?;

    // Deliver anything that was sent while offline.
    let (outbox, results) = (menu.outbox.clone(), menu.results.0.clone());
    std::thread::spawn(move || {
        let status = report(None, &outbox.deliver());
        if !status.is_empty() {
            let _ = results.send(status);
        }
    });

    let mut terminal = ratatui::init();
    stripes::set_console_palette()?;
    let result = menu.show(&mut terminal);
    ratatui::restore();
    result
}

fn read_listing(path: &Path) -> Result<Vec<Vec<Piece>>> {
    basic::to_lines(&tape::read_program(&crate::read(path)?)?)
}

fn coloured(listing: &[Vec<Piece>]) -> Text<'static> {
    let span = |(kind, text): &Piece| Span::from(text.clone()).fg(colour(*kind));
    listing.iter().map(|line| line.iter().map(span).collect::<Line>()).collect()
}

/// The same roles have a colour of their own in Program Tracker's web app.
fn colour(kind: Kind) -> Color {
    match kind {
        Kind::Keyword => stripes::CYAN,
        Kind::String => stripes::GREEN,
        Kind::Number => stripes::YELLOW,
        Kind::LineNumber | Kind::Comment => Color::Gray,
        Kind::Plain => Color::White,
    }
}

/// Reads a tape into what is sent of it.
fn read_program(name: &str, path: &Path) -> Result<Program> {
    let bytes = tape::read_program(&crate::read(path)?)?;
    Ok(Program {
        name: name.into(),
        listing: basic::to_text(&bytes)?,
        tape: tape::self_starting(name, &bytes).context("cannot make its tape")?,
        screenshot: screenshot::of(path),
    })
}

/// Says what happened to the program just sent. Others that were waiting are
/// only mentioned when they will not be tried again.
pub fn report(sent: Option<&str>, outcomes: &[(String, Outcome)]) -> String {
    let sentences: Vec<String> = outcomes
        .iter()
        .filter(|(name, outcome)| {
            Some(name.as_str()) == sent || matches!(outcome, Outcome::Refused | Outcome::Unreadable)
        })
        .map(|(name, outcome)| match outcome {
            Outcome::Sent => format!("{name} wurde gesendet!"),
            Outcome::Refused => format!("Program Tracker nimmt {name} nicht an."),
            Outcome::Unreadable => cannot_send(name),
            Outcome::NoConnection => format!("Keine Verbindung. {name} wird später gesendet."),
            Outcome::TokenNotAccepted => {
                "Der Spectrum ist nicht mit Program Tracker verbunden. Frag einen Erwachsenen."
                    .into()
            }
            Outcome::NotSetUp(reason) => format!("Frag einen Erwachsenen: {reason}."),
            Outcome::ServerProblem(status) => {
                format!("Program Tracker hat ein Problem ({status}). {name} wird später gesendet.")
            }
        })
        .collect();
    sentences.join(" ")
}

fn cannot_send(name: &str) -> String {
    format!("Ich kann {name} nicht senden.")
}

impl Menu {
    fn new(tapes: PathBuf) -> Result<Self> {
        let mut menu = Self {
            outbox: Arc::new(Outbox::new(tapes.join(".outbox"), settings::load)),
            tapes,
            items: Vec::new(),
            list: ListState::default().with_selected(Some(0)),
            status: String::new(),
            sending: false,
            results: channel(),
        };
        menu.reload()?;
        Ok(menu)
    }

    fn show(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        loop {
            if let Ok(status) = self.results.1.try_recv() {
                self.status = status;
                self.sending = false;
            }
            terminal.draw(|frame| self.draw(frame))?;
            if !event::poll(Duration::from_millis(200))? {
                continue;
            }
            let Event::Key(key) = event::read()? else { continue };
            if key.kind != KeyEventKind::Press {
                continue;
            }
            match key.code {
                KeyCode::Up => self.list.select_previous(),
                KeyCode::Down => self.list.select_next(),
                KeyCode::Enter => self.open(terminal)?,
                KeyCode::Char('s' | 'S') => self.send(),
                // A way out for grown-ups.
                KeyCode::Char('c') if key.modifiers == KeyModifiers::CONTROL => return Ok(()),
                _ => {}
            }
        }
    }

    fn selected(&self) -> &Item {
        // The list may point past the end until it is drawn.
        let last = self.items.len() - 1;
        &self.items[self.list.selected().unwrap_or(0).min(last)]
    }

    fn open(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        let tape = match self.selected() {
            Item::New => None,
            Item::Program { path, .. } => Some(path.clone()),
            Item::ShutDown => {
                let result = Command::new("sudo").args(["-n", "systemctl", "poweroff"]).output();
                self.status = match result {
                    Ok(output) if output.status.success() => "Tschüss!".into(),
                    _ => "Ich kann den Spectrum nicht ausschalten.".into(),
                };
                return Ok(());
            }
        };
        self.status = match self.start_fuse(terminal, tape.as_deref())? {
            Ok(()) => String::new(),
            Err(_) => "Ich kann Fuse nicht starten.".into(),
        };
        self.reload()
    }

    /// Hands the screen to Fuse until it is closed.
    fn start_fuse(
        &self,
        terminal: &mut DefaultTerminal,
        tape: Option<&Path>,
    ) -> Result<std::io::Result<()>> {
        let mut fuse = crate::fuse();
        fuse.args(["--full-screen", "--no-statusbar"])
            // Tells the patched Fuse where SAVE "name" and the screens of runs go.
            .env("FUSE_SAVE_DIR", &self.tapes);
        if let Some(tape) = tape {
            fuse.arg("--tape").arg(tape);
        }
        let session = screenshot::Session::start(&self.tapes);
        ratatui::restore();
        let status = fuse.status();
        // Without a screenshot, the program can still be started and sent.
        let _ = session.and_then(screenshot::Session::finish);
        *terminal = ratatui::init();
        stripes::set_console_palette()?;
        // Keys pressed inside Fuse also reach the console; drop them.
        while event::poll(Duration::ZERO)? {
            event::read()?;
        }
        Ok(status.map(|_| ()))
    }

    fn send(&mut self) {
        let Item::Program { name, path, .. } = self.selected() else {
            self.status = "Wähle zuerst eins von deinen Programmen.".into();
            return;
        };
        if self.sending {
            return;
        }
        let name = name.clone();
        let Ok(program) = read_program(&name, path) else {
            self.status = cannot_send(&name);
            return;
        };
        self.status = format!("{name} wird gesendet ...");
        self.sending = true;
        let (outbox, results) = (self.outbox.clone(), self.results.0.clone());
        std::thread::spawn(move || {
            let _ = results.send(match outbox.send(&program) {
                Ok(outcomes) => report(Some(&name), &outcomes),
                Err(_) => cannot_send(&name),
            });
        });
    }

    fn reload(&mut self) -> Result<()> {
        let tapes = crate::tapes(&self.tapes)?;
        self.items = vec![Item::New];
        self.items.extend(tapes.into_iter().map(|path| Item::Program {
            name: program_name(&path),
            listing: read_listing(&path).ok(),
            path,
        }));
        self.items.push(Item::ShutDown);
        Ok(())
    }

    fn draw(&mut self, frame: &mut Frame) {
        let [header, main, status, help] = Layout::vertical([
            Constraint::Length(4),
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        let [left, right] =
            Layout::horizontal([Constraint::Length(30), Constraint::Fill(1)]).areas(main);

        frame.render_widget(Stripes, header);
        let title = Span::from("ZX Spectrum").bold().white();
        frame.render_widget(title, header.inner(Margin::new(2, 1)));

        let names = self.items.iter().map(|item| match item {
            Item::New => "Neues Programm",
            Item::Program { name, .. } => name,
            Item::ShutDown => "Ausschalten",
        });
        let list = List::new(names)
            .block(Block::bordered().title(" Programme "))
            .highlight_symbol("> ")
            .highlight_style(Style::new().fg(Color::Black).bg(stripes::YELLOW));
        frame.render_stateful_widget(list, left, &mut self.list);

        let (title, text) = match self.selected() {
            Item::New => ("Neues Programm", "Starte mit einem leeren Spectrum.".into()),
            Item::Program { name, listing, .. } => (
                name.as_str(),
                listing.as_deref().map_or_else(
                    || "Das Programm auf dieser Kassette kann ich nicht lesen.".into(),
                    coloured,
                ),
            ),
            Item::ShutDown => ("Ausschalten", "Schalte den Spectrum aus.".into()),
        };
        let preview = Paragraph::new(text)
            .wrap(Wrap { trim: false })
            .block(Block::bordered().title(format!(" {title} ")));
        frame.render_widget(preview, right);

        frame.render_widget(Line::from(self.status.as_str()).bold().fg(stripes::YELLOW), status);
        frame.render_widget(
            Line::from("Hoch/Runter: wählen   Enter: starten   S: senden   (F10 in Fuse: zurück)"),
            help,
        );
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    /// What the screen shows with 80 columns when this item is selected.
    fn screen(menu: &mut Menu, selected: usize) -> String {
        menu.list.select(Some(selected));
        let mut terminal = Terminal::new(TestBackend::new(80, 25)).unwrap();
        terminal.draw(|frame| menu.draw(frame)).unwrap();
        terminal.backend().to_string()
    }

    fn assert_shows(screen: &str, texts: &[&str]) {
        for text in texts {
            assert!(screen.contains(text), "{text} is not in\n{screen}");
        }
    }

    #[test]
    fn every_screen_is_german() {
        let tapes = std::env::temp_dir().join(format!("spectrum-menu-{}", std::process::id()));
        std::fs::create_dir_all(&tapes).unwrap();
        std::fs::write(tapes.join("kaputt.tap"), "x").unwrap();
        let mut menu = Menu::new(tapes.clone()).unwrap();
        std::fs::remove_dir_all(tapes).unwrap();

        let new = screen(&mut menu, 0);
        assert_shows(
            &new,
            &[" Programme ", " Neues Programm ", "Starte mit einem leeren Spectrum."],
        );
        assert_shows(
            &new,
            &["Hoch/Runter: wählen   Enter: starten   S: senden   (F10 in Fuse: zurück)"],
        );
        // Wrapped, because the listing is only as wide as the right side.
        assert_shows(&screen(&mut menu, 1), &["Das Programm auf dieser Kassette kann ich nicht"]);
        assert_shows(&screen(&mut menu, 2), &[" Ausschalten ", "Schalte den Spectrum aus."]);

        menu.list.select(Some(0));
        menu.send();
        assert_shows(&screen(&mut menu, 0), &["Wähle zuerst eins von deinen Programmen."]);
        menu.list.select(Some(1));
        menu.send();
        assert_shows(&screen(&mut menu, 1), &["Ich kann kaputt nicht senden."]);
    }

    #[test]
    fn colours_the_listing() {
        let tapes = std::env::temp_dir().join(format!("spectrum-colours-{}", std::process::id()));
        std::fs::create_dir_all(&tapes).unwrap();
        // The string is too long for one row, so it goes on in the next.
        let text = format!("10 PRINT \"{}\";a;5\n20 REM zu", "x".repeat(60));
        let program = basic::from_text(&text).unwrap();
        let tap = tape::write_tap("bunt", &program.bytes, program.first_line).unwrap();
        std::fs::write(tapes.join("bunt.tap"), tap).unwrap();
        let mut menu = Menu::new(tapes.clone()).unwrap();
        std::fs::remove_dir_all(tapes).unwrap();

        menu.list.select(Some(1));
        let mut terminal = Terminal::new(TestBackend::new(80, 25)).unwrap();
        terminal.draw(|frame| menu.draw(frame)).unwrap();
        let shown: Vec<(&str, Color)> = terminal
            .backend()
            .buffer()
            .content()
            .chunks(80)
            .skip(5) // the header and the top border
            .take(17)
            .flat_map(|row| &row[31..79])
            .filter(|cell| cell.symbol() != " ")
            .map(|cell| (cell.symbol(), cell.fg))
            .collect();

        let colours_of = |symbol: &str| -> Vec<Color> {
            let mut colours: Vec<_> =
                shown.iter().filter(|(s, _)| *s == symbol).map(|(_, colour)| *colour).collect();
            colours.dedup();
            colours
        };
        for (symbol, colour) in [
            ("1", Color::Gray),
            ("P", stripes::CYAN),
            ("x", stripes::GREEN),
            ("a", Color::White),
            ("5", stripes::YELLOW),
            ("M", stripes::CYAN),
            ("z", Color::Gray),
        ] {
            assert_eq!(colours_of(symbol), [colour], "{symbol}");
        }
        assert_eq!(shown.iter().filter(|(symbol, _)| *symbol == "x").count(), 60);
    }

    #[test]
    fn says_what_happened_in_one_german_line() {
        // As long as a name can be on the Spectrum.
        let name = "ratespiel2";
        for (outcome, expected) in [
            (Outcome::Sent, "ratespiel2 wurde gesendet!"),
            (Outcome::Refused, "Program Tracker nimmt ratespiel2 nicht an."),
            (Outcome::Unreadable, "Ich kann ratespiel2 nicht senden."),
            (Outcome::NoConnection, "Keine Verbindung. ratespiel2 wird später gesendet."),
            (
                Outcome::TokenNotAccepted,
                "Der Spectrum ist nicht mit Program Tracker verbunden. Frag einen Erwachsenen.",
            ),
            (
                Outcome::NotSetUp("PROGRAM_TRACKER_TOKEN fehlt in ~/.env".into()),
                "Frag einen Erwachsenen: PROGRAM_TRACKER_TOKEN fehlt in ~/.env.",
            ),
            (
                Outcome::ServerProblem(503),
                "Program Tracker hat ein Problem (503). ratespiel2 wird später gesendet.",
            ),
        ] {
            let sentence = report(Some(name), &[(name.into(), outcome)]);
            assert_eq!(sentence, expected);
            assert!(sentence.chars().count() <= 80, "{sentence}");
        }
    }

    #[test]
    fn mentions_others_only_when_they_are_dropped() {
        let outcomes = [
            ("eins".into(), Outcome::Refused),
            ("zwei".into(), Outcome::Unreadable),
            ("drei".into(), Outcome::Sent),
        ];
        assert_eq!(
            report(None, &outcomes),
            "Program Tracker nimmt eins nicht an. Ich kann zwei nicht senden."
        );
    }
}
