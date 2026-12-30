//! The screen where he reads his messages. Its texts are German.

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::background::Remote;
use crate::inbox::Inbox;
use crate::markdown::{self, in_console_font};
use crate::menu;
use crate::stripes;
use crate::tracker::{Message, Problem};

/// Longer lines are hard to read, and the screen has room for far more.
const LONGEST_LINE: u16 = 80;
/// The border of the box that the arrow keys act on.
const ACTIVE: Style = Style::new().fg(stripes::YELLOW);

/// What he sees of the messages in the inbox.
#[derive(Default)]
pub struct Messages {
    /// By its ID, so it stays selected when others arrive.
    selected: Option<String>,
    /// The arrow keys scroll the text instead of selecting in the list.
    reading: bool,
    /// The first line of the text on the screen.
    top: usize,
}

impl Messages {
    pub fn press(&mut self, key: KeyCode, inbox: &mut Inbox) {
        let messages = inbox.messages().unwrap_or_default();
        let index = self.locate(messages);
        match key {
            KeyCode::Left => self.reading = false,
            KeyCode::Right => {
                if let Some(id) = &self.selected {
                    self.reading = true;
                    inbox.mark_read(id);
                }
            }
            KeyCode::Up if self.reading => self.top = self.top.saturating_sub(1),
            // Drawing stops it at the end of the text.
            KeyCode::Down if self.reading => self.top += 1,
            KeyCode::Up => self.select(messages.get(index.saturating_sub(1))),
            KeyCode::Down => self.select(messages.get(index + 1)),
            _ => {}
        }
    }

    /// The selected message, or `None` while there are none to show.
    pub fn selected<'a>(&mut self, inbox: &'a Inbox) -> Option<&'a Message> {
        let messages = inbox.messages().unwrap_or_default();
        messages.get(self.locate(messages))
    }

    /// Where the selected message is. Without one, or when it was deleted, the
    /// first one gets selected.
    fn locate(&mut self, messages: &[Message]) -> usize {
        let is_selected = |message: &Message| self.selected.as_ref() == Some(&message.id);
        messages.iter().position(is_selected).unwrap_or_else(|| {
            *self = Self::default();
            self.select(messages.first());
            0
        })
    }

    /// Starts at the top of this message, or stays where it is without one.
    fn select(&mut self, message: Option<&Message>) {
        if let Some(message) = message.filter(|m| self.selected.as_ref() != Some(&m.id)) {
            self.selected = Some(message.id.clone());
            self.top = 0;
        }
    }

    /// Draws the list and the selected text. Returns what the keys do.
    pub fn draw(&mut self, frame: &mut Frame, area: Rect, inbox: &Inbox) -> String {
        let messages = inbox.messages().unwrap_or_default();
        let index = self.locate(messages);
        let Some(message) = messages.get(index) else {
            let block = Block::bordered().title(" Nachrichten ");
            let notice = Paragraph::new(nothing_to_read(inbox)).wrap(Wrap { trim: false });
            frame.render_widget(notice.block(block), area);
            return "Esc: zurück".into();
        };
        let [left, right] = menu::columns(area);
        let (list_border, text_border, keys) = if self.reading {
            (Style::new(), ACTIVE, "Hoch/Runter: blättern  Links: zur Liste  D: drucken  Esc: zurück")
        } else {
            (ACTIVE, Style::new(), "Hoch/Runter: wählen  Rechts: lesen  D: drucken  Esc: zurück")
        };
        let list = Block::bordered().title(" Nachrichten ").border_style(list_border);
        menu::draw_list(frame, left, list, messages.iter().map(row), index);
        let text = Block::bordered().border_style(text_border);
        self.top = draw_text(frame, right, text, message, self.top);
        keys.into()
    }
}

/// An unread message has a mark too, so color isn't the only sign.
fn row(message: &Message) -> Line<'static> {
    let title = in_console_font(&message.title);
    if message.read {
        Line::from(format!("  {title}"))
    } else {
        Line::from(format!("• {title}")).style(menu::UNREAD)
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

/// Says why there is nothing to read.
fn nothing_to_read(inbox: &Inbox) -> String {
    match (inbox.messages(), inbox.problem()) {
        (Some(_), _) => "Es gibt gerade keine Nachrichten.".into(),
        (None, None) => "Die Nachrichten werden geladen ...".into(),
        (None, Some(Problem::NoConnection)) => {
            "Keine Verbindung. Ich kann gerade keine Nachrichten zeigen.".into()
        }
        (None, Some(problem)) => menu::explain(problem),
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::{Color, Modifier};

    use super::*;

    const LIST_KEYS: &str = "Hoch/Runter: wählen  Rechts: lesen  D: drucken  Esc: zurück";
    const TEXT_KEYS: &str =
        "Hoch/Runter: blättern  Links: zur Liste  D: drucken  Esc: zurück";

    /// The screen, with room for 10 lines of text, and the keys below it.
    fn screen(messages: &mut Messages, inbox: &Inbox) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
        let mut keys = String::new();
        terminal.draw(|frame| keys = messages.draw(frame, frame.area(), inbox)).unwrap();
        assert!(keys.chars().count() <= 80, "{keys}");
        format!("{}{keys}", terminal.backend())
    }

    /// The titles of the boxes with a highlighted border.
    fn highlighted(messages: &mut Messages, inbox: &Inbox) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
        terminal.draw(|frame| _ = messages.draw(frame, frame.area(), inbox)).unwrap();
        let top_border = &terminal.backend().buffer().content()[..80];
        let highlighted = top_border.iter().filter(|cell| cell.fg == stripes::YELLOW);
        let text: String = highlighted.map(|cell| cell.symbol()).collect();
        text.split(['┌', '─', '┐']).map(str::trim).filter(|t| !t.is_empty()).map(Into::into).collect()
    }

    /// The first and last line of a text that counts its lines.
    fn shown_lines(messages: &mut Messages, inbox: &Inbox) -> (u32, u32) {
        let screen = screen(messages, inbox);
        let mut numbers = screen
            .split(|c: char| !c.is_alphanumeric())
            .filter_map(|word| word.strip_prefix("Zeile")?.parse().ok());
        let first = numbers.next().unwrap();
        (first, numbers.next_back().unwrap())
    }

    fn assert_shows(messages: &mut Messages, inbox: &Inbox, texts: &[&str]) {
        let screen = screen(messages, inbox);
        for text in texts {
            assert!(screen.contains(text), "{text} is not in\n{screen}");
        }
    }

    #[test]
    fn shows_the_selected_one() {
        let mut messages = Messages::default();
        let mut inbox = Inbox::with(&[("„Zahlen“ – raten", "Rate **eine** Zahl."), ("Summe", "1+2")]);
        assert_shows(
            &mut messages,
            &inbox,
            &[
                " Nachrichten ",
                "> • \"Zahlen\" - raten",
                "  • Summe",
                "┌ \"Zahlen\" - raten ─",
                "Rate eine Zahl.",
                LIST_KEYS,
            ],
        );
        for _ in 0..2 {
            messages.press(KeyCode::Down, &mut inbox);
            assert_shows(&mut messages, &inbox, &["> • Summe", "┌ Summe ─", "1+2"]);
        }
        for _ in 0..2 {
            messages.press(KeyCode::Up, &mut inbox);
            assert_shows(&mut messages, &inbox, &["> • \"Zahlen\" - raten"]);
        }
    }

    #[test]
    fn switches_between_list_and_text() {
        let mut messages = Messages::default();
        let mut inbox = Inbox::with(&[("Summe", "1+2"), ("Zahlen", "3")]);
        // Pressing the same key again changes nothing.
        for (key, keys, active) in [
            (KeyCode::Left, LIST_KEYS, "Nachrichten"),
            (KeyCode::Right, TEXT_KEYS, "Summe"),
            (KeyCode::Right, TEXT_KEYS, "Summe"),
            (KeyCode::Left, LIST_KEYS, "Nachrichten"),
        ] {
            messages.press(key, &mut inbox);
            assert_shows(&mut messages, &inbox, &["┌ Summe ─", "1+2", keys]);
            assert_eq!(highlighted(&mut messages, &inbox), [active], "{key}");
        }
        messages.press(KeyCode::Down, &mut inbox);
        assert_shows(&mut messages, &inbox, &["> • Zahlen", LIST_KEYS]);
    }

    #[test]
    fn scrolls_to_both_ends() {
        let text: Vec<String> = (1..=12).map(|number| format!("Zeile{number}  ")).collect();
        let mut messages = Messages::default();
        let mut inbox = Inbox::with(&[("Lang", &text.join("\n")), ("Kurz", "x")]);
        let more = "Es geht noch weiter";
        assert_shows(&mut messages, &inbox, &[more]);
        assert_eq!(shown_lines(&mut messages, &inbox), (1, 10));

        messages.press(KeyCode::Right, &mut inbox);
        for expected in [(2, 11), (3, 12), (3, 12)] {
            messages.press(KeyCode::Down, &mut inbox);
            assert_eq!(shown_lines(&mut messages, &inbox), expected);
        }
        assert!(!screen(&mut messages, &inbox).contains(more));
        for expected in [(2, 11), (1, 10), (1, 10)] {
            messages.press(KeyCode::Up, &mut inbox);
            assert_eq!(shown_lines(&mut messages, &inbox), expected);
        }
        assert_shows(&mut messages, &inbox, &[">   Lang"]);

        // Back in the list, the text stays where it is until another one is selected.
        messages.press(KeyCode::Down, &mut inbox);
        messages.press(KeyCode::Left, &mut inbox);
        messages.press(KeyCode::Up, &mut inbox);
        assert_eq!(shown_lines(&mut messages, &inbox), (2, 11));
        messages.press(KeyCode::Down, &mut inbox);
        assert_shows(&mut messages, &inbox, &["┌ Kurz ─", "│x"]);
        messages.press(KeyCode::Up, &mut inbox);
        assert_eq!(shown_lines(&mut messages, &inbox), (1, 10));
    }

    /// The titles in the list with their marks, and how each row looks.
    fn rows(messages: &mut Messages, inbox: &Inbox) -> Vec<(String, Color, bool)> {
        let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
        terminal.draw(|frame| _ = messages.draw(frame, frame.area(), inbox)).unwrap();
        let rows = terminal.backend().buffer().content().chunks(80).skip(1);
        rows.map(|row| {
            // Without the border and the ">" of the selected one.
            let title: String = row[3..29].iter().map(|cell| cell.symbol()).collect();
            (title.trim_end().into(), row[5].fg, row[5].modifier.contains(Modifier::BOLD))
        })
        .take(inbox.messages().unwrap().len())
        .collect()
    }

    fn unread_row(title: &str) -> (String, Color, bool) {
        (format!("• {title}"), stripes::GREEN, true)
    }

    #[test]
    fn marks_the_unread_ones() {
        let mut inbox = Inbox::with(&[("Zahlen", "1"), ("Mitte", "2"), ("Summe", "3")]);
        let mut messages = Messages::default();
        // The selected one is black on yellow. Bold black would be gray on the console.
        let selected = |title: &str| (title.to_owned(), Color::Black, false);
        assert_eq!(
            rows(&mut messages, &inbox),
            [selected("• Zahlen"), unread_row("Mitte"), unread_row("Summe")]
        );

        // Only passed in the list.
        messages.press(KeyCode::Down, &mut inbox);
        messages.press(KeyCode::Down, &mut inbox);
        assert_eq!(inbox.unread(), 3);
        messages.press(KeyCode::Right, &mut inbox);
        assert_eq!(inbox.unread(), 2);
        assert_eq!(
            rows(&mut messages, &inbox),
            [unread_row("Zahlen"), unread_row("Mitte"), selected("  Summe")]
        );
        messages.press(KeyCode::Left, &mut inbox);
        messages.press(KeyCode::Up, &mut inbox);
        assert_eq!(
            rows(&mut messages, &inbox),
            [unread_row("Zahlen"), selected("• Mitte"), ("  Summe".into(), Color::Reset, false)]
        );
    }

    #[test]
    fn stays_at_the_same_message_when_others_arrive() {
        let text = "Zeile1  \n".repeat(20);
        let old = [("Lang", text.as_str()), ("Summe", "1+2")];
        let mut inbox = Inbox::with(&old);
        let mut messages = Messages::default();
        // Also without a key, because he sees its text already.
        assert_shows(&mut messages, &inbox, &["> • Lang"]);
        inbox.receive(&[("Neu", "x"), old[0], old[1]]);
        assert_shows(&mut messages, &inbox, &["  • Neu", "> • Lang", "┌ Lang ─"]);

        messages.press(KeyCode::Right, &mut inbox);
        messages.press(KeyCode::Down, &mut inbox);
        inbox.answer(Ok(None));
        inbox.receive(&[("Neuer", "y"), ("Neu", "x"), old[0], old[1]]);
        assert_shows(&mut messages, &inbox, &["  • Neuer", "Lang", "┌ Lang ─", TEXT_KEYS]);
        assert_eq!(messages.top, 1);
    }

    #[test]
    fn a_deleted_message_is_no_longer_read() {
        let mut inbox = Inbox::with(&[("Zahlen", "1"), ("Summe", "1+2")]);
        let mut messages = Messages::default();
        messages.press(KeyCode::Down, &mut inbox);
        messages.press(KeyCode::Right, &mut inbox);
        inbox.answer(Ok(None));
        inbox.receive(&[("Zahlen", "1")]);
        // Back in the list, so the other one stays unread.
        assert_shows(&mut messages, &inbox, &["> • Zahlen", LIST_KEYS]);
        assert_eq!(inbox.unread(), 1);
    }

    #[test]
    fn says_why_there_is_nothing_to_read() {
        let nothing = "Es gibt gerade keine Nachrichten.";
        let mut loading = Inbox::default();
        let mut messages = Messages::default();
        assert_shows(&mut messages, &loading, &["Die Nachrichten werden geladen ..."]);
        for (problem, notice) in [
            (Problem::NoConnection, "Keine Verbindung. Ich kann gerade keine Nachrichten zeigen."),
            (Problem::TokenNotAccepted, "Frag einen Erwachsenen."),
            (Problem::NotSetUp("~/.env fehlt".into()), "Frag einen Erwachsenen: ~/.env fehlt."),
            (Problem::Unexpected(503), "Program Tracker hat ein Problem (503)."),
        ] {
            loading.answer(Err(problem));
            for key in [KeyCode::Down, KeyCode::Right] {
                messages.press(key, &mut loading);
                assert_shows(&mut messages, &loading, &[" Nachrichten ", notice, "Esc: zurück"]);
            }
        }
        // It works again by itself.
        loading.answer(Ok(Some(Vec::new())));
        assert_shows(&mut messages, &loading, &[" Nachrichten ", nothing, "Esc: zurück"]);
        loading.receive(&[("Summe", "1+2")]);
        assert_shows(&mut messages, &loading, &["> • Summe", "1+2", LIST_KEYS]);
    }

    #[test]
    fn shows_what_was_loaded_before_the_connection_was_lost() {
        let mut inbox = Inbox::with(&[("Summe", "1+2")]);
        inbox.reload();
        inbox.answer(Err(Problem::NoConnection));
        assert_shows(&mut Messages::default(), &inbox, &["> • Summe", "1+2", LIST_KEYS]);
    }
}
