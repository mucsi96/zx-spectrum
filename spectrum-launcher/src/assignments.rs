//! The screen where he reads his assignments. Its texts are German.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::markdown::{self, in_console_font};
use crate::menu;
use crate::tracker::{Assignment, Problem};

/// Longer lines are hard to read, and the screen has room for far more.
const LONGEST_LINE: u16 = 80;
/// How many lines stay on the screen when he goes on, to find the place again.
const KEPT_LINES: usize = 2;

type Answer = Result<Vec<Assignment>, Problem>;

enum State {
    Loading(Receiver<Answer>),
    Loaded(Vec<Assignment>),
    Failed(Problem),
}

/// The assignments as they were when he opened them.
pub struct Assignments {
    state: State,
    selected: usize,
    /// The first line of the text on the screen.
    top: usize,
    /// How far one key press scrolls, known once the text is drawn.
    page: usize,
}

impl Assignments {
    /// Asks for them once, in the background. Opening them again asks again.
    pub fn load(ask: impl FnOnce() -> Answer + Send + 'static) -> Self {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            // Nobody listens anymore when he has already gone back.
            let _ = sender.send(ask());
        });
        Self { state: State::Loading(receiver), selected: 0, top: 0, page: 0 }
    }

    pub fn press(&mut self, key: KeyCode) {
        match key {
            KeyCode::Up => self.select(self.selected.saturating_sub(1)),
            KeyCode::Down => self.select(self.selected + 1),
            KeyCode::PageUp => self.top = self.top.saturating_sub(self.page),
            // Drawing stops it at the end of the text.
            KeyCode::PageDown => self.top += self.page,
            _ => {}
        }
    }

    fn select(&mut self, index: usize) {
        let State::Loaded(assignments) = &self.state else { return };
        let index = index.min(assignments.len().saturating_sub(1));
        if index != self.selected {
            self.selected = index;
            self.top = 0;
        }
    }

    /// Takes the answer once it is there.
    fn receive(&mut self) {
        let State::Loading(receiver) = &self.state else { return };
        self.state = match receiver.try_recv() {
            Ok(Ok(assignments)) => State::Loaded(assignments),
            Ok(Err(problem)) => State::Failed(problem),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => unreachable!("the thread always answers"),
        };
    }

    /// Draws the list and the selected text. Returns what the keys do.
    pub fn draw(&mut self, frame: &mut Frame, area: Rect) -> String {
        self.receive();
        let message = match &self.state {
            State::Loading(_) => "Die Aufgaben werden geladen ...".into(),
            State::Failed(problem) => explain(problem),
            State::Loaded(assignments) => match assignments.get(self.selected) {
                None => "Es gibt gerade keine Aufgaben.".into(),
                Some(assignment) => {
                    let [left, right] = menu::columns(area);
                    let titles = assignments.iter().map(|a| Line::from(in_console_font(&a.title)));
                    menu::draw_list(frame, left, " Aufgaben ", titles, self.selected);
                    (self.top, self.page) = draw_text(frame, right, assignment, self.top);
                    return "Hoch/Runter: wählen  Bild hoch/Bild runter: blättern  Esc: zurück"
                        .into();
                }
            },
        };
        let block = Block::bordered().title(" Aufgaben ");
        frame.render_widget(Paragraph::new(message).wrap(Wrap { trim: false }).block(block), area);
        "Esc: zurück".into()
    }
}

/// Draws the text from this line on, or from the last one that still fills the
/// screen. Returns that line and how far to scroll for the next page.
fn draw_text(frame: &mut Frame, area: Rect, assignment: &Assignment, top: usize) -> (usize, usize) {
    let block = Block::bordered().title(format!(" {} ", in_console_font(&assignment.title)));
    let inner = block.inner(area);
    let height = usize::from(inner.height);
    let lines = markdown::to_lines(&assignment.text, inner.width.min(LONGEST_LINE).into());
    let last_top = lines.len().saturating_sub(height);
    let top = top.min(last_top);

    let block = if top < last_top {
        block.title_bottom(" Es geht noch weiter: Bild runter ")
    } else {
        block
    };
    frame.render_widget(block, area);
    let shown = lines.into_iter().skip(top).take(height);
    frame.render_widget(Text::from_iter(shown), inner);
    (top, height.saturating_sub(KEPT_LINES).max(1))
}

/// Says why there is nothing to read. Nothing is tried again by itself here.
fn explain(problem: &Problem) -> String {
    match problem {
        Problem::NoConnection => {
            "Keine Verbindung. Ich kann gerade keine Aufgaben zeigen. Versuch es später noch einmal."
                .into()
        }
        Problem::TokenNotAccepted | Problem::NotSetUp(_) => menu::explain(problem),
        Problem::Unexpected(_) | Problem::Refused(_) => {
            "Program Tracker hat ein Problem. Versuch es später noch einmal.".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn loaded(assignments: &[(&str, &str)]) -> Assignments {
        let assignments = assignments
            .iter()
            .map(|(title, text)| Assignment { title: (*title).into(), text: (*text).into() });
        in_state(State::Loaded(assignments.collect()))
    }

    fn in_state(state: State) -> Assignments {
        Assignments { state, selected: 0, top: 0, page: 0 }
    }

    /// The screen, with room for 10 lines of text, and the keys below it.
    fn screen(assignments: &mut Assignments) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
        let mut keys = String::new();
        terminal.draw(|frame| keys = assignments.draw(frame, frame.area())).unwrap();
        assert!(keys.chars().count() <= 80, "{keys}");
        format!("{}{keys}", terminal.backend())
    }

    /// The first and last line of a text that counts its lines.
    fn shown_lines(assignments: &mut Assignments) -> (u32, u32) {
        let screen = screen(assignments);
        let mut numbers = screen
            .split(|c: char| !c.is_alphanumeric())
            .filter_map(|word| word.strip_prefix("Zeile")?.parse().ok());
        let first = numbers.next().unwrap();
        (first, numbers.last().unwrap())
    }

    fn assert_shows(assignments: &mut Assignments, texts: &[&str]) {
        let screen = screen(assignments);
        for text in texts {
            assert!(screen.contains(text), "{text} is not in\n{screen}");
        }
    }

    #[test]
    fn shows_the_selected_one() {
        let mut assignments =
            loaded(&[("„Zahlen“ – raten", "Rate **eine** Zahl."), ("Summe", "1+2")]);
        assert_shows(
            &mut assignments,
            &[
                " Aufgaben ",
                "> \"Zahlen\" - raten",
                "  Summe",
                "┌ \"Zahlen\" - raten ─",
                "Rate eine Zahl.",
                "Hoch/Runter: wählen  Bild hoch/Bild runter: blättern  Esc: zurück",
            ],
        );
        for _ in 0..2 {
            assignments.press(KeyCode::Down);
            assert_shows(&mut assignments, &["> Summe", "┌ Summe ─", "1+2"]);
        }
        for _ in 0..2 {
            assignments.press(KeyCode::Up);
            assert_shows(&mut assignments, &["> \"Zahlen\" - raten"]);
        }
    }

    #[test]
    fn scrolls_to_both_ends() {
        let text: Vec<String> = (1..=25).map(|number| format!("Zeile{number}  ")).collect();
        let mut assignments = loaded(&[("Lang", &text.join("\n")), ("Kurz", "x")]);
        let more = "Es geht noch weiter: Bild runter";
        assert_shows(&mut assignments, &[more]);
        assert_eq!(shown_lines(&mut assignments), (1, 10));
        for expected in [(9, 18), (16, 25), (16, 25)] {
            assignments.press(KeyCode::PageDown);
            assert_eq!(shown_lines(&mut assignments), expected);
        }
        assert!(!screen(&mut assignments).contains(more));
        for expected in [(8, 17), (1, 10), (1, 10)] {
            assignments.press(KeyCode::PageUp);
            assert_eq!(shown_lines(&mut assignments), expected);
        }

        // Another one starts at its beginning, but a key without effect changes nothing.
        assignments.press(KeyCode::PageDown);
        assignments.press(KeyCode::Up);
        assert_eq!(shown_lines(&mut assignments), (9, 18));
        assignments.press(KeyCode::Down);
        assert_shows(&mut assignments, &["┌ Kurz ─", "│x"]);
        assignments.press(KeyCode::Up);
        assert_eq!(shown_lines(&mut assignments), (1, 10));
    }

    #[test]
    fn says_why_there_is_nothing_to_read() {
        let back = "Esc: zurück";
        assert_shows(&mut loaded(&[]), &[" Aufgaben ", "Es gibt gerade keine Aufgaben.", back]);
        for (problem, message) in [
            (Problem::NoConnection, "Keine Verbindung. Ich kann gerade keine Aufgaben zeigen."),
            (Problem::TokenNotAccepted, "Frag einen Erwachsenen."),
            (Problem::NotSetUp("~/.env fehlt".into()), "Frag einen Erwachsenen: ~/.env fehlt."),
            (Problem::Unexpected(503), "Program Tracker hat ein Problem."),
        ] {
            let mut assignments = in_state(State::Failed(problem));
            assert_shows(&mut assignments, &[" Aufgaben ", message, back]);
            assignments.press(KeyCode::Down);
        }
    }

    #[test]
    fn loads_in_the_background() {
        let (answer, answers) = mpsc::channel();
        let mut assignments = Assignments::load(move || answers.recv().unwrap());
        assert_shows(&mut assignments, &["Die Aufgaben werden geladen ...", "Esc: zurück"]);
        assignments.press(KeyCode::Down);

        answer.send(Ok(vec![Assignment { title: "Summe".into(), text: "1+2".into() }])).unwrap();
        while matches!(assignments.state, State::Loading(_)) {
            std::thread::yield_now();
            assignments.receive();
        }
        assert_shows(&mut assignments, &["> Summe", "1+2"]);
    }
}
