//! The screen where he connects his LEGO Technic hubs. Its texts are German.

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::hub::{Hub, Id, Part, State};
use crate::markdown::in_console_font;
use crate::menu::ACTIVE;
use crate::stripes;

/// What he sees of the hubs.
#[derive(Default)]
pub struct TechnicHub {
    /// By its ID, so it stays selected when another one goes.
    selected: Option<Id>,
}

impl TechnicHub {
    pub fn press(&mut self, key: KeyCode, hubs: &[Hub]) {
        let index = self.locate(hubs);
        let next = match key {
            KeyCode::Left => index.saturating_sub(1),
            KeyCode::Right => index + 1,
            _ => return,
        };
        if let Some(hub) = hubs.get(next) {
            self.selected = Some(hub.id);
        }
    }

    pub fn selected<'a>(&self, hubs: &'a [Hub]) -> Option<&'a Hub> {
        hubs.get(self.locate(hubs))
    }

    /// Where the selected hub is, or the first one while it isn't there.
    fn locate(&self, hubs: &[Hub]) -> usize {
        hubs.iter().position(|hub| Some(hub.id) == self.selected).unwrap_or(0)
    }

    /// Draws the hubs side by side. Returns what the keys do.
    pub fn draw(&self, frame: &mut Frame, area: Rect, state: &State) -> String {
        let block = Block::bordered().title(" Technic Hub ");
        let [top, below] =
            Layout::vertical([Constraint::Length(3), Constraint::Length(7)]).areas(block.inner(area));
        frame.render_widget(block, area);
        let what_to_do = match state {
            State { bluetooth_works: false, .. } => {
                "Bluetooth geht gerade nicht. Frag einen Erwachsenen."
            }
            State { hubs, .. } if hubs.is_empty() => {
                "Drück auf den grünen Knopf am Hub. Dann verbinde ich ihn."
            }
            _ => "Hast du noch einen Hub? Drück auf seinen grünen Knopf.",
        };
        frame.render_widget(Paragraph::new(what_to_do).wrap(Wrap { trim: false }), top);

        let selected = self.locate(&state.hubs);
        let places = Layout::horizontal(state.hubs.iter().map(|_| Constraint::Max(40))).split(below);
        for (index, (hub, place)) in state.hubs.iter().zip(places.iter()).enumerate() {
            let border = if index == selected { ACTIVE } else { Style::new() };
            let block = Block::bordered()
                .title(format!(" {} ", in_console_font(&hub.name)))
                .border_style(border);
            frame.render_widget(Paragraph::new(describe(hub)).block(block), *place);
        }
        match state.hubs.len() {
            0 => "Esc: zurück",
            1 => "X: trennen  Esc: zurück",
            _ => "Links/Rechts: wählen  X: trennen  Esc: zurück",
        }
        .into()
    }
}

fn describe(hub: &Hub) -> Text<'static> {
    let battery = match hub.battery {
        Some(percent) => format!("Batterie: {percent} %"),
        None => "Batterie: ...".into(),
    };
    let ports = ('A'..).zip(hub.ports).map(|(port, part)| {
        let part = match part {
            Some(part) => Span::from(name(part)).fg(stripes::GREEN),
            None => Span::from("leer").fg(Color::Gray),
        };
        Line::from(vec![format!("{port}  ").into(), part])
    });
    [Line::from(battery)].into_iter().chain(ports).collect()
}

fn name(part: Part) -> &'static str {
    match part {
        Part::SmallMotor => "kleiner Motor",
        Part::MediumMotor => "mittlerer Motor",
        Part::LargeMotor => "großer Motor",
        Part::ExtraLargeMotor => "sehr großer Motor",
        Part::TrainMotor => "Zugmotor",
        Part::Light => "Licht",
        Part::ColorSensor => "Farbsensor",
        Part::DistanceSensor => "Abstandssensor",
        Part::ForceSensor => "Kraftsensor",
        Part::Unknown => "etwas Unbekanntes",
    }
}

#[cfg(test)]
pub mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    /// A connected hub without anything plugged in.
    pub fn hub(number: u8, name: &str) -> Hub {
        Hub { id: Id::new([number; 6]), name: name.into(), battery: None, ports: [None; 4] }
    }

    fn with(hubs: &[Hub]) -> State {
        State { bluetooth_works: true, hubs: hubs.into() }
    }

    /// The screen of 80 columns, and the keys below it.
    fn screen(page: &TechnicHub, state: &State) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 17)).unwrap();
        let mut keys = String::new();
        terminal.draw(|frame| keys = page.draw(frame, frame.area(), state)).unwrap();
        format!("{}{keys}", terminal.backend())
    }

    fn assert_shows(page: &TechnicHub, state: &State, texts: &[&str]) {
        let screen = screen(page, state);
        for text in texts {
            assert!(screen.contains(text), "{text} is not in\n{screen}");
        }
    }

    /// The name in the box with the highlighted border.
    fn highlighted(page: &TechnicHub, state: &State) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 17)).unwrap();
        terminal.draw(|frame| _ = page.draw(frame, frame.area(), state)).unwrap();
        // Below the border and the 3 lines of text.
        let row = &terminal.backend().buffer().content()[4 * 80..][..80];
        let text: String =
            row.iter().filter(|cell| cell.fg == stripes::YELLOW).map(|cell| cell.symbol()).collect();
        text.trim_matches(['┌', '─', '┐', ' ']).into()
    }

    #[test]
    fn says_what_to_do_without_a_hub() {
        assert_shows(
            &TechnicHub::default(),
            &with(&[]),
            &[" Technic Hub ", "Drück auf den grünen Knopf am Hub.", "Esc: zurück"],
        );
        assert!(!screen(&TechnicHub::default(), &with(&[])).contains("X: trennen"));
    }

    #[test]
    fn says_that_bluetooth_does_not_work() {
        assert_shows(
            &TechnicHub::default(),
            &State::default(),
            &["Bluetooth geht gerade nicht. Frag einen Erwachsenen.", "Esc: zurück"],
        );
    }

    #[test]
    fn shows_a_hub_and_what_is_plugged_in() {
        let page = TechnicHub::default();
        let mut kran = hub(1, "Kran – groß");
        assert_shows(&page, &with(&[kran.clone()]), &["┌ Kran - groß ─", "Batterie: ...", "A  leer"]);

        kran.battery = Some(80);
        kran.ports = [Some(Part::LargeMotor), None, Some(Part::Unknown), Some(Part::Light)];
        assert_shows(
            &page,
            &with(&[kran]),
            &[
                "Batterie: 80 %",
                "A  großer Motor",
                "B  leer",
                "C  etwas Unbekanntes",
                "D  Licht",
                "X: trennen  Esc: zurück",
            ],
        );
    }

    #[test]
    fn selects_one_of_two_hubs() {
        let mut page = TechnicHub::default();
        let both = with(&[hub(1, "Kran"), hub(2, "Bagger")]);
        assert_shows(&page, &both, &["┌ Kran ─", "┌ Bagger ─", "Links/Rechts: wählen"]);
        for (key, name) in [
            (KeyCode::Left, "Kran"),
            (KeyCode::Right, "Bagger"),
            (KeyCode::Right, "Bagger"),
            (KeyCode::Left, "Kran"),
            (KeyCode::Right, "Bagger"),
        ] {
            page.press(key, &both.hubs);
            assert_eq!(page.selected(&both.hubs).unwrap().name, name);
            assert_eq!(highlighted(&page, &both), name);
        }
        // The other one goes, and then this one too.
        assert_eq!(highlighted(&page, &with(&both.hubs[1..])), "Bagger");
        assert_eq!(highlighted(&page, &with(&both.hubs[..1])), "Kran");
        assert_eq!(page.selected(&[]), None);
    }
}
