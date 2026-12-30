//! The screen where he reads his messages. Its texts are German.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::markdown::{self, in_console_font};
use crate::menu;
use crate::stripes;
use crate::tracker::{Message, Problem};

/// Longer lines are hard to read, and the screen has room for far more.
const LONGEST_LINE: u16 = 80;
/// The border of the box that the arrow keys act on.
const ACTIVE: Style = Style::new().fg(stripes::YELLOW);

type Answer = Result<Vec<Message>, Problem>;

enum State {
    Loading(Receiver<Answer>),
    Loaded(Vec<Message>),
    Failed(Problem),
}

/// The messages as they were when he opened them.
pub struct Messages {
    state: State,
    selected: usize,
    /// The arrow keys scroll the text instead of selecting in the list.
    reading: bool,
    /// The first line of the text on the screen.
    top: usize,
}

impl Messages {
    /// Asks for them once, in the background. Opening them again asks again.
    pub fn load(ask: impl FnOnce() -> Answer + Send + 'static) -> Self {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            // Nobody listens anymore when he has already gone back.
            let _ = sender.send(ask());
        });
        Self { state: State::Loading(receiver), selected: 0, reading: false, top: 0 }
    }

    pub fn press(&mut self, key: KeyCode) {
        match key {
            KeyCode::Left => self.reading = false,
            KeyCode::Right => self.reading = self.has_text(),
            KeyCode::Up if self.reading => self.top = self.top.saturating_sub(1),
            // Drawing stops it at the end of the text.
            KeyCode::Down if self.reading => self.top += 1,
            KeyCode::Up => self.select(self.selected.saturating_sub(1)),
            KeyCode::Down => self.select(self.selected + 1),
            _ => {}
        }
    }

    fn has_text(&self) -> bool {
        matches!(&self.state, State::Loaded(messages) if !messages.is_empty())
    }

    fn select(&mut self, index: usize) {
        let State::Loaded(messages) = &self.state else { return };
        let index = index.min(messages.len().saturating_sub(1));
        if index != self.selected {
            self.selected = index;
            self.top = 0;
        }
    }

    /// Takes the answer once it is there.
    fn receive(&mut self) {
        let State::Loading(receiver) = &self.state else { return };
        self.state = match receiver.try_recv() {
            Ok(Ok(messages)) => State::Loaded(messages),
            Ok(Err(problem)) => State::Failed(problem),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => unreachable!("the thread always answers"),
        };
    }

    /// Draws the list and the selected text. Returns what the keys do.
    pub fn draw(&mut self, frame: &mut Frame, area: Rect) -> String {
        self.receive();
        let notice = match &self.state {
            State::Loading(_) => "Die Nachrichten werden geladen ...".into(),
            State::Failed(problem) => explain(problem),
            State::Loaded(messages) => match messages.get(self.selected) {
                None => "Es gibt gerade keine Nachrichten.".into(),
                Some(message) => {
                    let [left, right] = menu::columns(area);
                    let titles = messages.iter().map(|m| Line::from(in_console_font(&m.title)));
                    let (list_border, text_border, keys) = if self.reading {
                        (Style::new(), ACTIVE, "Hoch/Runter: blättern  Links: zur Liste  Esc: zurück")
                    } else {
                        (ACTIVE, Style::new(), "Hoch/Runter: wählen  Rechts: lesen  Esc: zurück")
                    };
                    let list = Block::bordered().title(" Nachrichten ").border_style(list_border);
                    menu::draw_list(frame, left, list, titles, self.selected);
                    let text = Block::bordered().border_style(text_border);
                    self.top = draw_text(frame, right, text, message, self.top);
                    return keys.into();
                }
            },
        };
        let block = Block::bordered().title(" Nachrichten ");
        frame.render_widget(Paragraph::new(notice).wrap(Wrap { trim: false }).block(block), area);
        "Esc: zurück".into()
    }
}

/// Draws the text from this line on, or from the last one that still fills the
/// screen. Returns that line.
fn draw_text(
    frame: &mut Frame,
    area: Rect,
    block: Block,
    message: &Message,
    top: usize,
) -> usize {
    let block = block.title(format!(" {} ", in_console_font(&message.title)));
    let inner = block.inner(area);
    let height = usize::from(inner.height);
    let lines = markdown::to_lines(&message.text, inner.width.min(LONGEST_LINE).into());
    let last_top = lines.len().saturating_sub(height);
    let top = top.min(last_top);

    let block = if top < last_top {
        block.title_bottom(" Es geht noch weiter ")
    } else {
        block
    };
    frame.render_widget(block, area);
    let shown = lines.into_iter().skip(top).take(height);
    frame.render_widget(Text::from_iter(shown), inner);
    top
}

/// Says why there is nothing to read. Nothing is tried again by itself here.
fn explain(problem: &Problem) -> String {
    match problem {
        Problem::NoConnection => {
            "Keine Verbindung. Ich kann gerade keine Nachrichten zeigen. \
             Versuch es später noch einmal."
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

    const LIST_KEYS: &str = "Hoch/Runter: wählen  Rechts: lesen  Esc: zurück";
    const TEXT_KEYS: &str = "Hoch/Runter: blättern  Links: zur Liste  Esc: zurück";

    fn loaded(messages: &[(&str, &str)]) -> Messages {
        let messages = messages
            .iter()
            .map(|(title, text)| Message { title: (*title).into(), text: (*text).into() });
        in_state(State::Loaded(messages.collect()))
    }

    fn in_state(state: State) -> Messages {
        Messages { state, selected: 0, reading: false, top: 0 }
    }

    /// The screen, with room for 10 lines of text, and the keys below it.
    fn screen(messages: &mut Messages) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
        let mut keys = String::new();
        terminal.draw(|frame| keys = messages.draw(frame, frame.area())).unwrap();
        assert!(keys.chars().count() <= 80, "{keys}");
        format!("{}{keys}", terminal.backend())
    }

    /// The titles of the boxes with a highlighted border.
    fn highlighted(messages: &mut Messages) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
        terminal.draw(|frame| _ = messages.draw(frame, frame.area())).unwrap();
        let top_border = &terminal.backend().buffer().content()[..80];
        let highlighted = top_border.iter().filter(|cell| cell.fg == stripes::YELLOW);
        let text: String = highlighted.map(|cell| cell.symbol()).collect();
        text.split(['┌', '─', '┐']).map(str::trim).filter(|t| !t.is_empty()).map(Into::into).collect()
    }

    /// The first and last line of a text that counts its lines.
    fn shown_lines(messages: &mut Messages) -> (u32, u32) {
        let screen = screen(messages);
        let mut numbers = screen
            .split(|c: char| !c.is_alphanumeric())
            .filter_map(|word| word.strip_prefix("Zeile")?.parse().ok());
        let first = numbers.next().unwrap();
        (first, numbers.last().unwrap())
    }

    fn assert_shows(messages: &mut Messages, texts: &[&str]) {
        let screen = screen(messages);
        for text in texts {
            assert!(screen.contains(text), "{text} is not in\n{screen}");
        }
    }

    #[test]
    fn shows_the_selected_one() {
        let mut messages =
            loaded(&[("„Zahlen“ – raten", "Rate **eine** Zahl."), ("Summe", "1+2")]);
        assert_shows(
            &mut messages,
            &[
                " Nachrichten ",
                "> \"Zahlen\" - raten",
                "  Summe",
                "┌ \"Zahlen\" - raten ─",
                "Rate eine Zahl.",
                LIST_KEYS,
            ],
        );
        for _ in 0..2 {
            messages.press(KeyCode::Down);
            assert_shows(&mut messages, &["> Summe", "┌ Summe ─", "1+2"]);
        }
        for _ in 0..2 {
            messages.press(KeyCode::Up);
            assert_shows(&mut messages, &["> \"Zahlen\" - raten"]);
        }
    }

    #[test]
    fn switches_between_list_and_text() {
        let mut messages = loaded(&[("Summe", "1+2"), ("Zahlen", "3")]);
        // Pressing the same key again changes nothing.
        for (key, keys, active) in [
            (KeyCode::Left, LIST_KEYS, "Nachrichten"),
            (KeyCode::Right, TEXT_KEYS, "Summe"),
            (KeyCode::Right, TEXT_KEYS, "Summe"),
            (KeyCode::Left, LIST_KEYS, "Nachrichten"),
        ] {
            messages.press(key);
            assert_shows(&mut messages, &["> Summe", "1+2", keys]);
            assert_eq!(highlighted(&mut messages), [active], "{key}");
        }
        messages.press(KeyCode::Down);
        assert_shows(&mut messages, &["> Zahlen", LIST_KEYS]);
    }

    #[test]
    fn scrolls_to_both_ends() {
        let text: Vec<String> = (1..=12).map(|number| format!("Zeile{number}  ")).collect();
        let mut messages = loaded(&[("Lang", &text.join("\n")), ("Kurz", "x")]);
        let more = "Es geht noch weiter";
        assert_shows(&mut messages, &[more]);
        assert_eq!(shown_lines(&mut messages), (1, 10));

        messages.press(KeyCode::Right);
        for expected in [(2, 11), (3, 12), (3, 12)] {
            messages.press(KeyCode::Down);
            assert_eq!(shown_lines(&mut messages), expected);
        }
        assert!(!screen(&mut messages).contains(more));
        for expected in [(2, 11), (1, 10), (1, 10)] {
            messages.press(KeyCode::Up);
            assert_eq!(shown_lines(&mut messages), expected);
        }
        assert_shows(&mut messages, &["> Lang"]);

        // Back in the list, the text stays where it is until another one is selected.
        messages.press(KeyCode::Down);
        messages.press(KeyCode::Left);
        messages.press(KeyCode::Up);
        assert_eq!(shown_lines(&mut messages), (2, 11));
        messages.press(KeyCode::Down);
        assert_shows(&mut messages, &["┌ Kurz ─", "│x"]);
        messages.press(KeyCode::Up);
        assert_eq!(shown_lines(&mut messages), (1, 10));
    }

    #[test]
    fn says_why_there_is_nothing_to_read() {
        let back = "Esc: zurück";
        let nothing = "Es gibt gerade keine Nachrichten.";
        assert_shows(&mut loaded(&[]), &[" Nachrichten ", nothing, back]);
        for (problem, notice) in [
            (Problem::NoConnection, "Keine Verbindung. Ich kann gerade keine Nachrichten zeigen."),
            (Problem::TokenNotAccepted, "Frag einen Erwachsenen."),
            (Problem::NotSetUp("~/.env fehlt".into()), "Frag einen Erwachsenen: ~/.env fehlt."),
            (Problem::Unexpected(503), "Program Tracker hat ein Problem."),
        ] {
            let mut messages = in_state(State::Failed(problem));
            assert_shows(&mut messages, &[" Nachrichten ", notice, back]);
            messages.press(KeyCode::Down);
            messages.press(KeyCode::Right);
            assert_shows(&mut messages, &[notice, back]);
        }
    }

    #[test]
    fn loads_in_the_background() {
        let (answer, answers) = mpsc::channel();
        let mut messages = Messages::load(move || answers.recv().unwrap());
        assert_shows(&mut messages, &["Die Nachrichten werden geladen ...", "Esc: zurück"]);
        messages.press(KeyCode::Down);
        messages.press(KeyCode::Right);

        answer.send(Ok(vec![Message { title: "Summe".into(), text: "1+2".into() }])).unwrap();
        while matches!(messages.state, State::Loading(_)) {
            std::thread::yield_now();
            messages.receive();
        }
        assert_shows(&mut messages, &["> Summe", "1+2", LIST_KEYS]);
    }
}
