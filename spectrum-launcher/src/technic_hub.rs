//! The screen where he connects and drives his LEGO Technic hubs. Its texts are German.

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::hub::{Hub, Id, MAX_HUBS, Part, Port, State, TOP_SPEED};
use crate::markdown::in_console_font;
use crate::menu::ACTIVE;
use crate::stripes;

/// As wide as the longest part with its speed, so three fit side by side.
const BOX_WIDTH: u16 = 26;
/// The four ports and the border.
const BOX_HEIGHT: u16 = 6;
const BOXES_PER_ROW: usize = 3;

/// What he sees of the hubs.
#[derive(Default)]
pub struct TechnicHub {
    selected: Option<Place>,
}

/// What Left and Right select.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    /// By its ID, so it stays selected when another one goes.
    hub: Id,
    /// `None` for a hub with nothing plugged in.
    port: Option<usize>,
}

impl TechnicHub {
    pub fn press(&mut self, key: KeyCode, hubs: &[Hub]) {
        let places = places(hubs);
        let index = self.locate(&places);
        let next = match key {
            KeyCode::Left => index.saturating_sub(1),
            KeyCode::Right => index + 1,
            _ => return,
        };
        if let Some(place) = places.get(next) {
            self.selected = Some(*place);
        }
    }

    /// The hub, port and new speed after this many steps up, or down if it is
    /// negative. `None` if nothing is plugged in.
    pub fn drive(&mut self, steps: i8, hubs: &[Hub]) -> Option<(Id, usize, i8)> {
        let place = self.selected(&places(hubs))?;
        // Keeps it selected when something is plugged in before it.
        self.selected = Some(place);
        let hub = hubs.iter().find(|hub| hub.id == place.hub)?;
        let index = place.port?;
        let speed = (hub.ports[index]?.speed + steps).clamp(-TOP_SPEED, TOP_SPEED);
        Some((hub.id, index, speed))
    }

    pub fn selected_hub<'a>(&self, hubs: &'a [Hub]) -> Option<&'a Hub> {
        let place = self.selected(&places(hubs))?;
        hubs.iter().find(|hub| hub.id == place.hub)
    }

    fn selected(&self, places: &[Place]) -> Option<Place> {
        places.get(self.locate(places)).copied()
    }

    /// Where the selection is. If its port is empty by now, the next one of the
    /// hub or else the last one. Without the hub, the first place of all.
    fn locate(&self, places: &[Place]) -> usize {
        let Some(selected) = self.selected else { return 0 };
        let of_hub = |place: &Place| place.hub == selected.hub;
        places
            .iter()
            .position(|place| of_hub(place) && place.port >= selected.port)
            .or_else(|| places.iter().rposition(of_hub))
            .unwrap_or(0)
    }

    /// Draws the hubs in rows. Returns what the keys do.
    pub fn draw(&self, frame: &mut Frame, area: Rect, state: &State) -> String {
        let block = Block::bordered().title(" Technic Hub ");
        let [top, below] =
            Layout::vertical([Constraint::Length(3), Constraint::Fill(1)]).areas(block.inner(area));
        frame.render_widget(block, area);
        let what_to_do = match state {
            State { bluetooth_works: false, .. } => {
                "Bluetooth geht gerade nicht. Frag einen Erwachsenen."
            }
            State { hubs, .. } if hubs.is_empty() => {
                "Drück auf den grünen Knopf am Hub. Dann verbinde ich ihn."
            }
            State { hubs, .. } if hubs.len() >= MAX_HUBS => "Mehr als fünf Hubs gehen nicht.",
            _ => "Hast du noch einen Hub? Drück auf seinen grünen Knopf.",
        };
        let can_drive = state.hubs.iter().any(|hub| hub.ports.iter().any(Option::is_some));
        let how_to_stop = can_drive.then_some("Die Leertaste stoppt alles.");
        let text = Text::from_iter([what_to_do].into_iter().chain(how_to_stop));
        frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), top);

        let places = places(&state.hubs);
        let selected = self.selected(&places);
        let rows = Layout::vertical([Constraint::Length(BOX_HEIGHT); MAX_HUBS.div_ceil(BOXES_PER_ROW)])
            .split(below);
        let boxes = rows.iter().flat_map(|row| {
            Layout::horizontal([Constraint::Length(BOX_WIDTH); BOXES_PER_ROW])
                .areas::<BOXES_PER_ROW>(*row)
        });
        for (hub, area) in state.hubs.iter().zip(boxes) {
            let selected = selected.filter(|place| place.hub == hub.id);
            let block = Block::bordered()
                .title(format!(" {} ", in_console_font(&hub.name)))
                .title_bottom(format!(" {} ", battery(hub)))
                .border_style(if selected.is_some() { ACTIVE } else { Style::new() });
            let ports = describe(hub, selected.and_then(|place| place.port));
            frame.render_widget(Paragraph::new(ports).block(block), area);
        }
        [
            (places.len() > 1, "Links/Rechts: wählen"),
            (can_drive, "Hoch/Runter: Tempo"),
            (!places.is_empty(), "X: trennen"),
            (true, "Esc: zurück"),
        ]
        .into_iter()
        .filter_map(|(possible, key)| possible.then_some(key))
        .collect::<Vec<_>>()
        .join("  ")
    }
}

/// Everything that can be selected, in order.
fn places(hubs: &[Hub]) -> Vec<Place> {
    hubs.iter()
        .flat_map(|hub| {
            let used = (0..hub.ports.len()).filter(|port| hub.ports[*port].is_some());
            let mut ports: Vec<_> = used.map(Some).collect();
            if ports.is_empty() {
                ports.push(None);
            }
            ports.into_iter().map(|port| Place { hub: hub.id, port })
        })
        .collect()
}

fn battery(hub: &Hub) -> String {
    match hub.battery {
        Some(percent) => format!("Batterie: {percent} %"),
        None => "Batterie: ...".into(),
    }
}

fn describe(hub: &Hub, selected: Option<usize>) -> Text<'static> {
    let ports = ('A'..).zip(hub.ports).enumerate().map(|(index, (letter, port))| match port {
        Some(port) if selected == Some(index) => {
            let text = format!("{letter} {}{}", name(port.part), speed(port));
            Line::from(text.fg(Color::Black).bg(stripes::YELLOW))
        }
        Some(port) => Line::from(vec![
            format!("{letter} ").into(),
            name(port.part).fg(stripes::GREEN),
            speed(port).into(),
        ]),
        None => Line::from(vec![format!("{letter} ").into(), "leer".fg(Color::Gray)]),
    });
    ports.collect()
}

/// Which way and how fast it runs, if it does. The arrow is the key for that way.
fn speed(port: Port) -> String {
    match port.speed {
        0 => String::new(),
        up @ 1.. => format!(" ↑{up}/{TOP_SPEED}"),
        down => format!(" ↓{}/{TOP_SPEED}", -down),
    }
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

    pub fn port(part: Part, speed: i8) -> Option<Port> {
        Some(Port { part, speed })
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
        assert_shows(&page, &with(&[kran.clone()]), &["┌ Kran - groß ─", "Batterie: ...", "A leer"]);

        kran.battery = Some(80);
        kran.ports = [port(Part::LargeMotor, 0), None, port(Part::Unknown, 0), port(Part::Light, 0)];
        assert_shows(
            &page,
            &with(&[kran]),
            &[
                "Batterie: 80 %",
                "A großer Motor ",
                "B leer",
                "C etwas Unbekanntes ",
                "D Licht ",
                "Die Leertaste stoppt alles.",
                "Links/Rechts: wählen  Hoch/Runter: Tempo  X: trennen  Esc: zurück",
            ],
        );
    }

    #[test]
    fn shows_which_way_and_how_fast_every_port_runs() {
        let mut kran = hub(1, "Kran");
        kran.ports = [
            port(Part::LargeMotor, 3),
            port(Part::ExtraLargeMotor, -6),
            port(Part::Light, 0),
            port(Part::Unknown, 1),
        ];
        // As many of the longest names as fit side by side.
        let hubs = [kran.clone(), Hub { id: Id::new([2; 6]), ..kran.clone() }, hub(3, "Bagger")];
        let texts = [
            "│A großer Motor ↑3/6 ",
            "│B sehr großer Motor ↓6/6│",
            "│C Licht   ",
            "│D etwas Unbekanntes ↑1/6│",
        ];
        assert_shows(&TechnicHub::default(), &with(&hubs), &texts);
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
            assert_eq!(page.selected_hub(&both.hubs).unwrap().name, name);
            assert_eq!(highlighted(&page, &both), name);
        }
        // The other one goes, and then this one too.
        assert_eq!(highlighted(&page, &with(&both.hubs[1..])), "Bagger");
        assert_eq!(highlighted(&page, &with(&both.hubs[..1])), "Kran");
        assert_eq!(page.selected_hub(&[]), None);
    }

    /// Hub 1 with motors on A and C, hub 2 with nothing, and hub 3 with one on B.
    fn three_hubs() -> [Hub; 3] {
        let motor = port(Part::LargeMotor, 0);
        [
            Hub { ports: [motor, None, motor, None], ..hub(1, "Kran") },
            hub(2, "Bagger"),
            Hub { ports: [None, motor, None, None], ..hub(3, "Lkw") },
        ]
    }

    /// The number of the selected hub and its port.
    fn selected(page: &TechnicHub, hubs: &[Hub]) -> Option<(u8, Option<usize>)> {
        page.selected(&places(hubs)).map(|place| (place.hub.0[0], place.port))
    }

    #[test]
    fn chooses_a_port_with_something_plugged_in() {
        use KeyCode::{Left, Right};
        let hubs = three_hubs();
        let mut page = TechnicHub::default();
        assert_eq!(selected(&page, &hubs), Some((1, Some(0))));
        for (key, place) in [
            (Left, (1, Some(0))),
            // B is empty.
            (Right, (1, Some(2))),
            (Right, (2, None)),
            (Right, (3, Some(1))),
            (Right, (3, Some(1))),
            (Left, (2, None)),
            (Left, (1, Some(2))),
            (Left, (1, Some(0))),
        ] {
            page.press(key, &hubs);
            assert_eq!(selected(&page, &hubs), Some(place), "{key}");
        }
        page.press(Right, &[]);
        assert_eq!(selected(&page, &[]), None);
    }

    #[test]
    fn chooses_another_port_when_something_changes() {
        let motor = port(Part::LargeMotor, 0);
        let [a, b, c, d] = [0, 1, 2, 3].map(Some);
        for (before, ports, after) in [
            // Unplugged: the next one, the one before, or the whole hub.
            (c, [motor, None, None, motor], d),
            (c, [motor, motor, None, None], b),
            (a, [None, None, motor, motor], c),
            (c, [None; 4], None),
            // Plugged in: it stays, unless nothing was there.
            (c, [motor; 4], c),
            (None, [None, motor, None, motor], b),
        ] {
            let page = TechnicHub { selected: Some(Place { hub: Id::new([2; 6]), port: before }) };
            let [first, ..] = three_hubs();
            let hubs = [first, Hub { ports, ..hub(2, "Bagger") }];
            assert_eq!(selected(&page, &hubs), Some((2, after)), "{before:?} {ports:?}");
        }
    }

    #[test]
    fn highlights_the_selected_port() {
        let hubs = with(&three_hubs());
        let mut page = TechnicHub::default();
        for row in ["A großer Motor", "C großer Motor", "", "B großer Motor"] {
            let mut terminal = Terminal::new(TestBackend::new(80, 17)).unwrap();
            terminal.draw(|frame| _ = page.draw(frame, frame.area(), &hubs)).unwrap();
            let cells = terminal.backend().buffer().content().iter();
            let text: String =
                cells.filter(|cell| cell.bg == stripes::YELLOW).map(|cell| cell.symbol()).collect();
            assert_eq!(text, row);
            page.press(KeyCode::Right, &hubs.hubs);
        }
    }

    #[test]
    fn changes_the_speed_step_by_step() {
        for (before, steps, after) in [
            (0, 1, 1),
            (1, 1, 2),
            (2, 1, 3),
            (3, 1, 4),
            (4, 1, 5),
            (5, 1, 6),
            (6, 1, 6),
            (0, -1, -1),
            (-1, -1, -2),
            (-2, -1, -3),
            (-3, -1, -4),
            (-4, -1, -5),
            (-5, -1, -6),
            (-6, -1, -6),
            // Slower, and the other way only after a stop.
            (6, -1, 5),
            (1, -1, 0),
            (-6, 1, -5),
            (-1, 1, 0),
        ] {
            let mut hubs = three_hubs();
            hubs[0].ports[0] = port(Part::LargeMotor, before);
            let driven = TechnicHub::default().drive(steps, &hubs);
            assert_eq!(driven, Some((hubs[0].id, 0, after)), "{before} {steps}");
        }
    }

    #[test]
    fn drives_only_what_is_plugged_in() {
        let mut page = TechnicHub::default();
        assert_eq!(page.drive(1, &[]), None);
        assert_eq!(page.drive(1, &[hub(1, "Kran")]), None);
        // What he drives stays selected when a motor is plugged in before it.
        let motor = port(Part::LargeMotor, 0);
        let mut kran = Hub { ports: [None, None, motor, None], ..hub(1, "Kran") };
        assert_eq!(page.drive(1, &[kran.clone()]), Some((kran.id, 2, 1)));
        kran.ports[0] = motor;
        assert_eq!(page.drive(1, &[kran.clone()]), Some((kran.id, 2, 1)));
    }
}
