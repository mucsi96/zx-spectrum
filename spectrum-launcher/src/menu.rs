//! The fullscreen menu shown on the Spectrum's screen. Its texts are German.

use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, List, ListState, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};

use crate::background::{Remote, Shared};
use crate::basic::{self, Kind, Piece};
use crate::hub::{self, Hubs};
use crate::inbox::{self, Inbox};
use crate::library::{Library, Mark, News};
use crate::markdown::in_console_font;
use crate::messages::Messages;
use crate::printer::Printer;
use crate::session;
use crate::stripes::{self, Stripes};
use crate::technic_hub::TechnicHub;
use crate::tracker::{Message, Problem, StoredProgram, Tracker};

/// Marks a favorite, which the menu calls shared. Hardly any console font has a star or heart.
const FAVORITE: &str = "♦ ";
/// Yellow already means selected or shared.
pub const UNREAD: Style = Style::new().fg(stripes::GREEN).add_modifier(Modifier::BOLD);
/// The border of the box that the arrow keys act on.
pub const ACTIVE: Style = Style::new().fg(stripes::YELLOW);

enum Item<'a> {
    New,
    Messages,
    TechnicHub,
    Program(&'a StoredProgram),
    ShutDown,
}

/// What is selected, also while the programs are loading and can't be shown.
#[derive(Clone, Debug, PartialEq)]
enum Selected {
    New,
    Messages,
    TechnicHub,
    /// By its ID, so it stays selected when others appear before it.
    Program(String),
    ShutDown,
}

/// What a key asks for that the menu can't do by itself.
#[derive(Debug, PartialEq)]
enum Action {
    Nothing,
    /// Start Fuse with this program, or with an empty Spectrum.
    Play(Option<StoredProgram>),
    Print(Message),
    Disconnect(hub::Id),
    /// Run this port of a hub at this speed.
    Run(hub::Id, usize, i8),
    StopAll,
    ShutDown,
    Quit,
}

struct Menu {
    selected: Selected,
    /// Shown instead of the programs while they are open.
    messages: Option<Messages>,
    /// The same for the hubs.
    technic_hub: Option<TechnicHub>,
    /// What the last key did, or what happened since.
    notice: String,
    /// He chose to switch off although programs would be lost.
    warned: bool,
}

pub fn run(tracker: Tracker) -> Result<()> {
    let tracker = Arc::new(tracker);
    let library = Shared::start(tracker.clone());
    let inbox = inbox::start(tracker);
    let hubs = Hubs::start();
    let mut terminal = ratatui::init();
    let result = stripes::set_console_palette()
        .map_err(Into::into)
        .and_then(|()| show(&mut Menu::new(), &library, &inbox, &hubs, &mut terminal));
    ratatui::restore();
    // Ctrl+C also leaves the hubs. Their thread ends with the menu, so it gets
    // a moment to stop them.
    hubs.stop_all();
    std::thread::sleep(Duration::from_millis(500));
    result
}

fn show(
    menu: &mut Menu,
    shared_library: &Shared<Library>,
    shared_inbox: &Shared<Inbox>,
    hubs: &Hubs,
    terminal: &mut DefaultTerminal,
) -> Result<()> {
    let mut printer = Printer::default();
    loop {
        if let Some(result) = printer.take_result() {
            menu.notice = printed(result);
        }
        menu.hear(hubs.take_news().into_iter().map(tell_of_hub));
        let hub_state = hubs.state();
        {
            let mut library = shared_library.lock();
            menu.hear(library.take_news().into_iter().map(tell));
            let inbox = shared_inbox.lock();
            terminal.draw(|frame| menu.draw(frame, &library, &inbox, &hub_state))?;
        }
        if !event::poll(Duration::from_millis(200))? {
            continue;
        }
        let Event::Key(key) = event::read()? else { continue };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        let action = shared_library.update(|library| {
            shared_inbox.update(|inbox| menu.press(key, library, inbox, &hub_state))
        });
        hubs.search(menu.technic_hub.is_some());
        match action {
            Action::Nothing => {}
            Action::Play(program) => {
                let not_stored = play(shared_library, terminal, program.as_ref())?;
                // Said together, because both happened while he didn't see the menu.
                let news = hubs.take_news().into_iter().map(tell_of_hub);
                menu.notice.clear();
                menu.hear(not_stored.into_iter().chain(news));
                shared_library.update(Library::reload);
                shared_inbox.update(Inbox::reload);
            }
            Action::Print(message) => menu.notice = preparing(printer.print(&message)),
            Action::Disconnect(hub) => hubs.disconnect(hub),
            Action::Run(hub, port, speed) => hubs.run(hub, port, speed),
            Action::StopAll => hubs.stop_all(),
            Action::ShutDown => menu.notice = shut_down(),
            Action::Quit => return Ok(()),
        }
    }
}

/// Hands the screen to Fuse until it is closed. Returns what he has to know.
fn play(
    library: &Shared<Library>,
    terminal: &mut DefaultTerminal,
    open: Option<&StoredProgram>,
) -> Result<Vec<String>> {
    let programs = library.lock().programs().unwrap_or_default().to_vec();
    ratatui::restore();
    let played = session::play(&programs, open, |change| {
        library.update(|library| library.store(change));
    });
    *terminal = ratatui::init();
    stripes::set_console_palette()?;
    // Keys pressed inside Fuse also reach the console; drop them.
    while event::poll(Duration::ZERO)? {
        event::read()?;
    }
    Ok(match played {
        Ok(not_basic) => not_basic.iter().map(|name| not_stored(name)).collect(),
        Err(_) => vec!["Ich kann Fuse nicht starten.".into()],
    })
}

fn not_stored(name: &str) -> String {
    format!("{name} ist kein BASIC-Programm und wurde nicht gespeichert.")
}

fn shut_down() -> String {
    let result = Command::new("sudo").args(["-n", "systemctl", "poweroff"]).output();
    match result {
        Ok(output) if output.status.success() => "Tschüss!".into(),
        _ => "Ich kann den Spectrum nicht ausschalten.".into(),
    }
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

/// Says why Program Tracker can't be used at the moment.
pub fn explain(problem: &Problem) -> String {
    match problem {
        Problem::NoConnection => {
            "Keine Verbindung. Ich kann gerade keine Programme zeigen oder speichern.".into()
        }
        Problem::TokenNotAccepted => {
            "Der Spectrum ist nicht mit Program Tracker verbunden. Frag einen Erwachsenen.".into()
        }
        Problem::NotSetUp(reason) => format!("Frag einen Erwachsenen: {reason}."),
        Problem::Unexpected(status) => {
            format!("Program Tracker hat ein Problem ({status}). Ich versuche es gleich noch einmal.")
        }
        Problem::Refused(_) => {
            "Program Tracker hat ein Problem. Ich versuche es gleich noch einmal.".into()
        }
    }
}

/// Says how it stands with his programs, as long as something is not as it should be.
fn state(library: &Library) -> Vec<String> {
    let unsaved = match library.unsaved()[..] {
        [] => None,
        [name] => Some(format!("{name} ist noch nicht gespeichert. Lass den Spectrum an!")),
        ref names => Some(format!(
            "{} Programme sind noch nicht gespeichert. Lass den Spectrum an!",
            names.len()
        )),
    };
    let problem = library.problem().map(explain);
    if unsaved.is_none() && problem.is_none() && library.programs().is_none() {
        return vec!["Die Programme werden geladen ...".into()];
    }
    problem.into_iter().chain(unsaved).collect()
}

/// Says what would be lost by switching off now.
fn warning(unsaved: &[&str]) -> String {
    let lost = match unsaved {
        [name] => format!("{name} geht"),
        names => format!("{} Programme gehen", names.len()),
    };
    format!("{lost} dann verloren! Trotzdem ausschalten? Drück noch einmal Enter.")
}

fn tell(news: News) -> String {
    match news {
        News::Refused(name) => format!("Program Tracker nimmt {name} nicht an."),
        News::Marked(Mark { name, favorite: true, .. }) => format!("{name} ist jetzt geteilt!"),
        News::Marked(Mark { name, .. }) => format!("{name} ist nicht mehr geteilt."),
        News::NotMarked(Problem::NoConnection) => {
            "Das hat nicht geklappt. Es gibt keine Verbindung.".into()
        }
        News::NotMarked(_) => "Das hat nicht geklappt. Frag einen Erwachsenen.".into(),
    }
}

fn tell_of_hub(news: hub::News) -> String {
    match news {
        hub::News::Connected(name) => format!("{} ist verbunden!", in_console_font(&name)),
        hub::News::Lost(name) => format!("{} ist nicht mehr verbunden.", in_console_font(&name)),
    }
}

fn disconnected(name: &str) -> String {
    format!("{} ist getrennt, bis du ihn aus- und wieder einschaltest.", in_console_font(name))
}

// A title can be longer than the line, so it comes last.
fn preparing(title: &str) -> String {
    format!("Ich bereite den Druck vor: {}", in_console_font(title))
}

fn printed(result: Result<String>) -> String {
    match result {
        Ok(title) => format!("Unterwegs zum Drucker: {}", in_console_font(&title)),
        Err(_) => "Das Drucken hat nicht geklappt. Frag einen Erwachsenen.".into(),
    }
}

fn items(library: &Library) -> Vec<Item<'_>> {
    let programs = library.programs().unwrap_or_default().iter().map(Item::Program);
    [Item::New, Item::Messages, Item::TechnicHub].into_iter().chain(programs).chain([Item::ShutDown]).collect()
}

impl Item<'_> {
    fn is(&self, selected: &Selected) -> bool {
        match (self, selected) {
            (Self::New, Selected::New)
            | (Self::Messages, Selected::Messages)
            | (Self::TechnicHub, Selected::TechnicHub)
            | (Self::ShutDown, Selected::ShutDown) => true,
            (Self::Program(program), Selected::Program(id)) => program.id == *id,
            _ => false,
        }
    }

    fn is_favorite(&self) -> bool {
        matches!(self, Self::Program(program) if program.favorite)
    }

    fn to_selected(&self) -> Selected {
        match self {
            Self::New => Selected::New,
            Self::Messages => Selected::Messages,
            Self::TechnicHub => Selected::TechnicHub,
            Self::Program(program) => Selected::Program(program.id.clone()),
            Self::ShutDown => Selected::ShutDown,
        }
    }
}

impl Menu {
    fn new() -> Self {
        Self {
            selected: Selected::New,
            messages: None,
            technic_hub: None,
            notice: String::new(),
            warned: false,
        }
    }

    /// Where the selected item is, or the first one while it isn't there.
    fn index(&self, items: &[Item]) -> usize {
        items.iter().position(|item| item.is(&self.selected)).unwrap_or(0)
    }

    /// Shows these sentences instead of the notice, if there are any.
    fn hear(&mut self, news: impl Iterator<Item = String>) {
        let news: Vec<_> = news.collect();
        if !news.is_empty() {
            self.notice = news.join(" ");
        }
    }

    fn press(
        &mut self,
        key: KeyEvent,
        library: &mut Library,
        inbox: &mut Inbox,
        hubs: &hub::State,
    ) -> Action {
        // A way out for grown-ups.
        if key.code == KeyCode::Char('c') && key.modifiers == KeyModifiers::CONTROL {
            return Action::Quit;
        }
        if let Some(messages) = &mut self.messages {
            match key.code {
                KeyCode::Esc => self.messages = None,
                KeyCode::Char('d' | 'D') => {
                    let message = messages.selected(inbox).cloned();
                    return message.map_or(Action::Nothing, Action::Print);
                }
                code => messages.press(code, inbox),
            }
            return Action::Nothing;
        }
        if let Some(technic_hub) = &mut self.technic_hub {
            match key.code {
                KeyCode::Esc => {
                    self.technic_hub = None;
                    return Action::StopAll;
                }
                KeyCode::Char(' ') => return Action::StopAll,
                KeyCode::Up | KeyCode::Down => {
                    let steps = if key.code == KeyCode::Up { 1 } else { -1 };
                    if let Some((hub, port, speed)) = technic_hub.drive(steps, &hubs.hubs) {
                        self.notice.clear();
                        return Action::Run(hub, port, speed);
                    }
                    // Without a hub, the page says what to do.
                    if !hubs.hubs.is_empty() {
                        self.notice = "Steck zuerst einen Motor oder ein Licht an.".into();
                    }
                }
                KeyCode::Char('x' | 'X') => {
                    if let Some(hub) = technic_hub.selected_hub(&hubs.hubs) {
                        self.notice = disconnected(&hub.name);
                        return Action::Disconnect(hub.id);
                    }
                }
                code => technic_hub.press(code, &hubs.hubs),
            }
            return Action::Nothing;
        }
        let warned = std::mem::take(&mut self.warned);
        match key.code {
            KeyCode::Up => self.step(library, |index| index.saturating_sub(1)),
            KeyCode::Down => self.step(library, |index| index + 1),
            KeyCode::Enter => return self.choose(library, inbox, warned),
            KeyCode::Char('t' | 'T') => self.toggle_favorite(library),
            _ => {}
        }
        Action::Nothing
    }

    fn step(&mut self, library: &Library, to: impl Fn(usize) -> usize) {
        let items = items(library);
        let index = to(self.index(&items)).min(items.len() - 1);
        self.selected = items[index].to_selected();
        self.notice.clear();
    }

    fn choose(&mut self, library: &Library, inbox: &mut Inbox, warned: bool) -> Action {
        let items = items(library);
        self.notice.clear();
        match items[self.index(&items)] {
            Item::New => Action::Play(None),
            Item::Messages => {
                inbox.reload();
                self.messages = Some(Messages::default());
                Action::Nothing
            }
            Item::TechnicHub => {
                self.technic_hub = Some(TechnicHub::default());
                Action::Nothing
            }
            Item::Program(program) if session::bytes_of(program).is_err() => {
                self.notice = format!("Ich kann {} nicht öffnen.", program.name);
                Action::Nothing
            }
            Item::Program(program) => Action::Play(Some(program.clone())),
            Item::ShutDown => {
                if library.unsaved().is_empty() || warned {
                    return Action::ShutDown;
                }
                self.warned = true;
                Action::Nothing
            }
        }
    }

    fn toggle_favorite(&mut self, library: &mut Library) {
        let items = items(library);
        let Item::Program(program) = items[self.index(&items)] else {
            self.notice = "Wähle zuerst eins von deinen Programmen.".into();
            return;
        };
        let mark = Mark {
            id: program.id.clone(),
            name: program.name.clone(),
            favorite: !program.favorite,
        };
        self.notice = "Einen Moment ...".into();
        library.mark(mark);
    }

    /// What the last key did, or what the next one would do.
    fn notice(&self, library: &Library) -> String {
        match library.unsaved()[..] {
            // Not kept as text, because they can be stored in the meantime.
            ref unsaved @ [_, ..] if self.warned => warning(unsaved),
            _ => self.notice.clone(),
        }
    }

    fn draw(&mut self, frame: &mut Frame, library: &Library, inbox: &Inbox, hubs: &hub::State) {
        let [header, main, status, help] = Layout::vertical([
            Constraint::Length(4),
            Constraint::Fill(1),
            // Two for the state and one for the notice.
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        frame.render_widget(Stripes, header);
        let title = Span::from("ZX Spectrum").bold().white();
        frame.render_widget(title, header.inner(Margin::new(2, 1)));

        let keys = match (&mut self.messages, &self.technic_hub) {
            (Some(messages), _) => messages.draw(frame, main, inbox),
            (_, Some(technic_hub)) => technic_hub.draw(frame, main, hubs),
            _ => self.draw_programs(frame, main, library, inbox, hubs.hubs.len()),
        };

        let lines = state(library).into_iter().chain([self.notice(library)]).map(Line::from);
        frame.render_widget(Text::from_iter(lines).bold().fg(stripes::YELLOW), status);
        frame.render_widget(Line::from(keys), help);
    }

    /// Draws the list and what is selected in it. Returns what the keys do.
    fn draw_programs(
        &self,
        frame: &mut Frame,
        area: Rect,
        library: &Library,
        inbox: &Inbox,
        connected: usize,
    ) -> String {
        let [left, right] = columns(area);
        let items = items(library);
        let index = self.index(&items);
        let mark = FAVORITE.fg(stripes::YELLOW);
        let rows = items.iter().map(|item| {
            let name = match item {
                Item::New => "Neues Programm".into(),
                Item::Messages => match inbox.unread() {
                    0 => "Nachrichten".into(),
                    unread => Span::styled(format!("Nachrichten ({unread})"), UNREAD),
                },
                Item::TechnicHub if connected == 0 => "Technic Hub".into(),
                Item::TechnicHub => format!("Technic Hub ({connected})").into(),
                Item::Program(program) => program.name.as_str().into(),
                Item::ShutDown => "Ausschalten".into(),
            };
            // As wide as the mark, so the names stay aligned.
            let before = if item.is_favorite() { mark.clone() } else { "  ".into() };
            Line::from(vec![before, name])
        });
        draw_list(frame, left, Block::bordered().title(" Programme "), rows, index);

        let (title, text) = match items[index] {
            Item::New => ("Neues Programm", "Starte mit einem leeren Spectrum.".into()),
            Item::Messages => ("Nachrichten", "Lies, was dir geschrieben wurde.".into()),
            Item::TechnicHub => ("Technic Hub", "Verbinde deinen Hub von LEGO Technic.".into()),
            Item::Program(program) => (program.name.as_str(), listing(program)),
            Item::ShutDown => ("Ausschalten", "Schalte den Spectrum aus.".into()),
        };
        let favorite = items[index].is_favorite();
        let before = if favorite { mark } else { "".into() };
        let title = Line::from(vec![" ".into(), before, title.into(), " ".into()]);
        let preview = Paragraph::new(text)
            .wrap(Wrap { trim: false })
            .block(Block::bordered().title(title));
        frame.render_widget(preview, right);

        let t = if favorite { "nicht mehr teilen" } else { "teilen" };
        format!("Hoch/Runter: wählen  Enter: starten  T: {t}  (F10 in Fuse: zurück)")
    }
}

/// The places for a list and for what is selected in it.
pub fn columns(area: Rect) -> [Rect; 2] {
    Layout::horizontal([Constraint::Length(30), Constraint::Fill(1)]).areas(area)
}

pub fn draw_list<'a>(
    frame: &mut Frame,
    area: Rect,
    block: Block,
    rows: impl IntoIterator<Item = Line<'a>>,
    selected: usize,
) {
    let list = List::new(rows)
        .block(block)
        .highlight_symbol("> ")
        // The console shows bold black as gray.
        .highlight_style(Style::new().fg(Color::Black).bg(stripes::YELLOW).not_bold());
    let mut state = ListState::default().with_selected(Some(selected));
    frame.render_stateful_widget(list, area, &mut state);
}

/// The listing in color, or without if it isn't BASIC the Spectrum knows.
fn listing(program: &StoredProgram) -> Text<'static> {
    session::bytes_of(program)
        .and_then(|bytes| basic::to_lines(&bytes))
        .map_or_else(|_| program.listing.clone().into(), |lines| coloured(&lines))
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;

    use super::*;
    use crate::library::Change;
    use crate::hub::Part;
    use crate::technic_hub::tests::{hub, port};
    use crate::tracker::Program;

    fn stored(name: &str, listing: &str) -> StoredProgram {
        StoredProgram {
            id: format!("id of {name}"),
            name: name.into(),
            favorite: false,
            listing: listing.into(),
            tape: None,
        }
    }

    fn loaded(names: &[&str]) -> Library {
        let mut library = Library::default();
        library.answer(Ok(Some(names.iter().map(|name| stored(name, "10 CLS\n")).collect())));
        library
    }

    /// A program saved in Fuse, which was closed afterwards.
    fn save(library: &mut Library, name: &str) {
        library.store(Change::Saved(Program {
            name: name.into(),
            listing: "10 CLS\n".into(),
            tape: Vec::new(),
            screenshot: None,
        }));
        library.reload();
    }

    fn press(menu: &mut Menu, library: &mut Library, code: KeyCode) -> Action {
        menu.press(code.into(), library, &mut Inbox::default(), &hub::State::default())
    }

    fn drawn(menu: &mut Menu, library: &Library) -> Buffer {
        drawn_with(menu, library, &Inbox::default())
    }

    fn drawn_with(menu: &mut Menu, library: &Library, inbox: &Inbox) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(80, 25)).unwrap();
        terminal.draw(|frame| menu.draw(frame, library, inbox, &hub::State::default())).unwrap();
        terminal.backend().buffer().clone()
    }

    /// The text and background colour of every mark on the screen.
    fn mark_colours(menu: &mut Menu, library: &Library) -> Vec<(Color, Color)> {
        let buffer = drawn(menu, library);
        let marks = buffer.content().iter().filter(|cell| cell.symbol() == "♦");
        marks.map(|cell| (cell.fg, cell.bg)).collect()
    }

    /// Checks what the screen shows with 80 columns.
    fn assert_shows(menu: &mut Menu, library: &Library, texts: &[&str]) {
        let buffer = drawn(menu, library);
        let rows: Vec<String> = buffer
            .content()
            .chunks(80)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect())
            .collect();
        let screen = rows.join("\n");
        for text in texts {
            assert!(screen.contains(text), "{text} is not in\n{screen}");
        }
    }

    #[test]
    fn every_screen_is_german() {
        let mut library = loaded(&["summe"]);
        let mut menu = Menu::new();
        assert_shows(
            &mut menu,
            &library,
            &[
                " Programme ",
                " Neues Programm ",
                "Starte mit einem leeren Spectrum.",
                "Hoch/Runter: wählen  Enter: starten  T: teilen  (F10 in Fuse: zurück)",
            ],
        );
        press(&mut menu, &mut library, KeyCode::Down);
        let shown = [">   Nachrichten", "Lies, was dir geschrieben wurde."];
        assert_shows(&mut menu, &library, &shown);
        press(&mut menu, &mut library, KeyCode::Down);
        let shown = [">   Technic Hub", "Verbinde deinen Hub von LEGO Technic."];
        assert_shows(&mut menu, &library, &shown);
        press(&mut menu, &mut library, KeyCode::Down);
        assert_shows(&mut menu, &library, &[">   summe", " summe ", "10 CLS"]);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        assert_shows(&mut menu, &library, &[">   Ausschalten", "Schalte den Spectrum aus."]);
    }

    #[test]
    fn colours_the_listing() {
        // The string is too long for one row, so it goes on in the next.
        let text = format!("10 PRINT \"{}\";a;5\n20 REM zu", "x".repeat(60));
        let mut library = Library::default();
        library.answer(Ok(Some(vec![stored("bunt", &text)])));
        let mut menu = Menu { selected: Selected::Program("id of bunt".into()), ..Menu::new() };
        let buffer = drawn(&mut menu, &library);
        let shown: Vec<(&str, Color)> = buffer
            .content()
            .chunks(80)
            .skip(5) // the header and the top border
            .take(15)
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
    fn opens_the_selected_program() {
        let mut library = loaded(&["eins", "zwei"]);
        let mut menu = Menu::new();
        assert_eq!(press(&mut menu, &mut library, KeyCode::Enter), Action::Play(None));
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        let zwei = stored("zwei", "10 CLS\n");
        assert_eq!(press(&mut menu, &mut library, KeyCode::Enter), Action::Play(Some(zwei)));
    }

    #[test]
    fn a_program_that_is_no_basic_is_shown_but_not_opened() {
        let mut library = Library::default();
        library.answer(Ok(Some(vec![stored("fremd", "print(1)")])));
        let mut menu = Menu::new();
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        assert_eq!(press(&mut menu, &mut library, KeyCode::Enter), Action::Nothing);
        assert_shows(&mut menu, &library, &["print(1)", "Ich kann fremd nicht öffnen."]);
    }

    #[test]
    fn connection_comes_back() {
        let mut library = Library::default();
        let mut menu = Menu::new();
        assert_shows(&mut menu, &library, &["Die Programme werden geladen ..."]);

        library.answer(Err(Problem::NoConnection));
        assert_shows(
            &mut menu,
            &library,
            &[
                "Keine Verbindung. Ich kann gerade keine Programme zeigen oder speichern.",
                "Neues Programm",
                "Ausschalten",
            ],
        );
        assert_eq!(press(&mut menu, &mut library, KeyCode::Enter), Action::Play(None));

        library.answer(Ok(Some(vec![stored("summe", "10 CLS\n")])));
        assert_shows(&mut menu, &library, &["summe"]);
        assert_eq!(state(&library), [""; 0]);
    }

    #[test]
    fn loading_again_never_moves_the_selection_to_switching_off() {
        let mut library = loaded(&["eins", "zwei"]);
        let mut menu = Menu::new();
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        library.reload();
        assert_shows(&mut menu, &library, &[">   Neues Programm"]);
        library.answer(Ok(Some(
            ["drei", "eins", "zwei"].map(|name| stored(name, "10 CLS\n")).into(),
        )));
        assert_shows(&mut menu, &library, &[">   zwei"]);
    }

    #[test]
    fn switching_off_too_early() {
        let mut library = loaded(&[]);
        save(&mut library, "zaehlen");
        library.answer(Err(Problem::NoConnection));
        let mut menu = Menu::new();
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        assert_shows(
            &mut menu,
            &library,
            &["Keine Verbindung.", "zaehlen ist noch nicht gespeichert. Lass den Spectrum an!"],
        );

        assert_eq!(press(&mut menu, &mut library, KeyCode::Enter), Action::Nothing);
        assert_shows(&mut menu, &library, &["zaehlen geht dann verloren!"]);
        // Another key takes it back.
        press(&mut menu, &mut library, KeyCode::Down);
        assert_eq!(press(&mut menu, &mut library, KeyCode::Enter), Action::Nothing);
        assert_eq!(press(&mut menu, &mut library, KeyCode::Enter), Action::ShutDown);
    }

    #[test]
    fn the_warning_goes_away_once_everything_is_stored() {
        let mut library = loaded(&[]);
        save(&mut library, "zaehlen");
        let mut menu = Menu::new();
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Enter);
        assert_eq!(menu.notice(&library), warning(&["zaehlen"]));
        library.answer(Ok(None));
        assert_eq!(menu.notice(&library), "");
    }

    #[test]
    fn switches_off_at_once_when_everything_is_stored() {
        let mut library = loaded(&[]);
        save(&mut library, "zaehlen");
        library.answer(Ok(None));
        let mut menu = Menu::new();
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        assert_eq!(press(&mut menu, &mut library, KeyCode::Enter), Action::ShutDown);
    }

    #[test]
    fn opens_the_messages_and_comes_back() {
        let mut library = loaded(&["summe"]);
        let mut menu = Menu::new();
        press(&mut menu, &mut library, KeyCode::Down);
        assert_eq!(press(&mut menu, &mut library, KeyCode::Enter), Action::Nothing);
        save(&mut library, "zaehlen");
        assert_shows(
            &mut menu,
            &library,
            &[" Nachrichten ", "Esc: zurück", "zaehlen ist noch nicht gespeichert."],
        );
        // The keys of the programs do nothing here.
        assert_eq!(press(&mut menu, &mut library, KeyCode::Enter), Action::Nothing);
        press(&mut menu, &mut library, KeyCode::Char('t'));
        assert_eq!(menu.notice(&library), "");

        press(&mut menu, &mut library, KeyCode::Esc);
        assert_shows(&mut menu, &library, &[" Programme ", ">   Nachrichten"]);
    }

    /// The row of the messages in the menu, and the color of its text.
    fn messages_row(menu: &mut Menu, inbox: &Inbox) -> (String, Color) {
        let buffer = drawn_with(menu, &loaded(&["summe"]), inbox);
        // Below the header, the border and "Neues Programm".
        let row = &buffer.content()[6 * 80..][..80];
        let text: String = row[1..29].iter().map(|cell| cell.symbol()).collect();
        (text.trim().into(), row[5].fg)
    }

    #[test]
    fn counts_the_unread_messages() {
        let mut library = loaded(&["summe"]);
        let mut menu = Menu::new();
        let mut press = |menu: &mut Menu, inbox: &mut Inbox, keys: &[KeyCode]| {
            for key in keys {
                assert_eq!(menu.press((*key).into(), &mut library, inbox, &hub::State::default()), Action::Nothing);
            }
        };
        let two = [("Zahlen raten", "1"), ("Summe", "1+2")];
        let mut inbox = Inbox::default();
        assert_eq!(messages_row(&mut menu, &inbox), ("Nachrichten".into(), Color::Reset));

        // They arrive while the menu is open, without a key.
        inbox.receive(&two);
        assert_eq!(messages_row(&mut menu, &inbox), ("Nachrichten (2)".into(), stripes::GREEN));

        // Opening them asks for new ones, but doesn't read one yet.
        press(&mut menu, &mut inbox, &[KeyCode::Down, KeyCode::Enter]);
        inbox.answer(Err(Problem::NoConnection));
        press(&mut menu, &mut inbox, &[KeyCode::Esc]);
        assert_eq!(messages_row(&mut menu, &inbox), (">   Nachrichten (2)".into(), Color::Black));

        // Without a connection, the number goes down at once.
        press(&mut menu, &mut inbox, &[KeyCode::Enter, KeyCode::Down, KeyCode::Right]);
        inbox.answer(Err(Problem::NoConnection));
        press(&mut menu, &mut inbox, &[KeyCode::Esc, KeyCode::Up]);
        assert_eq!(messages_row(&mut menu, &inbox), ("Nachrichten (1)".into(), stripes::GREEN));

        press(&mut menu, &mut inbox, &[KeyCode::Down, KeyCode::Enter, KeyCode::Right]);
        press(&mut menu, &mut inbox, &[KeyCode::Esc, KeyCode::Up]);
        assert_eq!(messages_row(&mut menu, &inbox), ("Nachrichten".into(), Color::Reset));
    }

    #[test]
    fn d_prints_the_selected_message() {
        let mut library = loaded(&["summe"]);
        let mut menu = Menu::new();
        let mut inbox = Inbox::default();
        let d = KeyCode::Char('d');
        let mut press = |menu: &mut Menu, inbox: &mut Inbox, key: KeyCode| {
            menu.press(key.into(), &mut library, inbox, &hub::State::default())
        };
        // There is no message among the programs, or before they are loaded.
        assert_eq!(press(&mut menu, &mut inbox, d), Action::Nothing);
        press(&mut menu, &mut inbox, KeyCode::Down);
        press(&mut menu, &mut inbox, KeyCode::Enter);
        assert_eq!(press(&mut menu, &mut inbox, d), Action::Nothing);

        inbox.receive(&[("Zahlen raten", "1"), ("Summe", "1+2")]);
        let printed = |index: usize, inbox: &Inbox| {
            Action::Print(inbox.messages().unwrap()[index].clone())
        };
        assert_eq!(press(&mut menu, &mut inbox, d), printed(0, &inbox));
        press(&mut menu, &mut inbox, KeyCode::Down);
        assert_eq!(press(&mut menu, &mut inbox, KeyCode::Char('D')), printed(1, &inbox));
        // Printing it doesn't mean that he has read it.
        assert_eq!(inbox.unread(), 2);
        press(&mut menu, &mut inbox, KeyCode::Right);
        assert_eq!(press(&mut menu, &mut inbox, d), printed(1, &inbox));
    }

    /// The whole screen with these hubs.
    fn screen_with(menu: &mut Menu, hubs: &hub::State) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 25)).unwrap();
        let (library, inbox) = (loaded(&["summe"]), Inbox::default());
        terminal.draw(|frame| menu.draw(frame, &library, &inbox, hubs)).unwrap();
        terminal.backend().to_string()
    }

    fn assert_shows_with(menu: &mut Menu, hubs: &hub::State, texts: &[&str]) {
        let screen = screen_with(menu, hubs);
        for text in texts {
            assert!(screen.contains(text), "{text} is not in\n{screen}");
        }
    }

    #[test]
    fn connects_and_disconnects_hubs() {
        let mut library = loaded(&["summe"]);
        let mut menu = Menu::new();
        let mut press = |menu: &mut Menu, hubs: &hub::State, key: KeyCode| {
            menu.press(key.into(), &mut library, &mut Inbox::default(), hubs)
        };
        let none = hub::State { bluetooth_works: true, hubs: Vec::new() };
        let both = hub::State { hubs: vec![hub(1, "Kran"), hub(2, "Bagger")], ..none.clone() };
        press(&mut menu, &none, KeyCode::Down);
        press(&mut menu, &none, KeyCode::Down);
        press(&mut menu, &none, KeyCode::Enter);
        assert!(menu.technic_hub.is_some());
        assert_eq!(press(&mut menu, &none, KeyCode::Char('x')), Action::Nothing);
        assert_shows_with(&mut menu, &none, &["Drück auf den grünen Knopf am Hub."]);

        menu.hear([hub::News::Connected("Bagger".into())].into_iter().map(tell_of_hub));
        assert_shows_with(&mut menu, &both, &["┌ Kran ─", "┌ Bagger ─", "Bagger ist verbunden!"]);
        press(&mut menu, &both, KeyCode::Right);
        let bagger = Action::Disconnect(both.hubs[1].id);
        assert_eq!(press(&mut menu, &both, KeyCode::Char('x')), bagger);
        assert_shows_with(&mut menu, &both, &["Bagger ist getrennt, bis du ihn"]);

        // They stay connected outside the page.
        press(&mut menu, &both, KeyCode::Esc);
        assert!(menu.technic_hub.is_none());
        assert_shows_with(&mut menu, &both, &[">   Technic Hub (2) "]);
        assert_shows_with(&mut menu, &none, &[">   Technic Hub  "]);
        menu.hear([hub::News::Lost("Kran".into())].into_iter().map(tell_of_hub));
        assert_shows_with(&mut menu, &none, &["Kran ist nicht mehr verbunden."]);
    }

    #[test]
    fn shows_up_to_five_hubs_in_two_rows() {
        let mut menu = Menu { technic_hub: Some(TechnicHub::default()), ..Menu::new() };
        // The longest names of parts, and the fullest battery.
        let longest = port(Part::ExtraLargeMotor, -6);
        let hubs: Vec<_> = (1..=5)
            .map(|number| hub::Hub {
                battery: Some(100),
                ports: [longest; 4],
                ..hub(number, &format!("Technic Hub {number}"))
            })
            .collect();
        let another = "Hast du noch einen Hub? Drück auf seinen grünen Knopf.";
        let full = "Mehr als fünf Hubs gehen nicht.";
        for (rows, text) in
            [(&[1][..], another), (&[3], another), (&[3, 1], another), (&[3, 2], full)]
        {
            let count = rows.iter().sum();
            let state = hub::State { bluetooth_works: true, hubs: hubs[..count].to_vec() };
            let screen = screen_with(&mut menu, &state);
            let in_rows = |text: &str| -> Vec<usize> {
                screen.lines().map(|line| line.matches(text).count()).filter(|n| *n > 0).collect()
            };
            assert_eq!(in_rows("┌ Technic Hub "), [&[1], rows].concat(), "{screen}");
            for port in ["A", "B", "C", "D"] {
                assert_eq!(in_rows(&format!("│{port} sehr großer Motor ↓6/6│")), rows, "{screen}");
            }
            assert_eq!(in_rows("└ Batterie: 100 % ─"), rows, "{screen}");
            assert_eq!(in_rows(text), [1], "{screen}");
            assert_eq!(in_rows("Die Leertaste stoppt alles."), [1], "{screen}");
        }
    }

    #[test]
    fn drives_and_stops_what_is_plugged_in() {
        let mut library = loaded(&["summe"]);
        let mut menu = Menu { technic_hub: Some(TechnicHub::default()), ..Menu::new() };
        let mut press = |menu: &mut Menu, hubs: &hub::State, key: KeyCode| {
            menu.press(key.into(), &mut library, &mut Inbox::default(), hubs)
        };
        let mut state = hub::State { bluetooth_works: true, hubs: vec![hub(1, "Kran")] };
        let id = state.hubs[0].id;
        let plug_in = "Steck zuerst einen Motor oder ein Licht an.";
        for key in [KeyCode::Up, KeyCode::Down] {
            menu.notice.clear();
            assert_eq!(press(&mut menu, &state, key), Action::Nothing);
            assert_shows_with(&mut menu, &state, &[plug_in]);
        }

        state.hubs[0].ports[1] = port(Part::LargeMotor, 0);
        assert_eq!(press(&mut menu, &state, KeyCode::Up), Action::Run(id, 1, 1));
        assert_eq!(menu.notice, "");
        assert_eq!(press(&mut menu, &state, KeyCode::Down), Action::Run(id, 1, -1));
        assert_eq!(press(&mut menu, &state, KeyCode::Char(' ')), Action::StopAll);
        assert!(menu.technic_hub.is_some());
        assert_eq!(press(&mut menu, &state, KeyCode::Esc), Action::StopAll);
        assert!(menu.technic_hub.is_none());
    }

    #[test]
    fn says_what_became_of_printing() {
        let library = loaded(&[]);
        let mut menu = Menu { messages: Some(Messages::default()), ..Menu::new() };
        // The longest title there can be; the sentence before it stays readable.
        let title = format!("„{}“", "x".repeat(98));
        for (notice, shown) in [
            (preparing(&title), "Ich bereite den Druck vor: \"xxx"),
            (printed(Ok(title.clone())), "Unterwegs zum Drucker: \"xxx"),
            (
                printed(Err(anyhow::anyhow!("lp: Error"))),
                "Das Drucken hat nicht geklappt. Frag einen Erwachsenen.",
            ),
        ] {
            menu.notice = notice;
            assert_shows(&mut menu, &library, &[shown]);
        }
    }

    #[test]
    fn t_shares_and_stops_sharing() {
        let mut library = loaded(&["zaehlen"]);
        let mut menu = Menu::new();
        press(&mut menu, &mut library, KeyCode::Char('t'));
        assert_shows(&mut menu, &library, &["Wähle zuerst eins von deinen Programmen."]);

        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        let failed = "Das hat nicht geklappt. Es gibt keine Verbindung.";
        let mut before = ">   zaehlen";
        for (answer, row, notice) in [
            (Err(Problem::NoConnection), ">   zaehlen", failed),
            (Ok(None), "> ♦ zaehlen", "zaehlen ist jetzt geteilt!"),
            (Err(Problem::NoConnection), "> ♦ zaehlen", failed),
            (Ok(None), ">   zaehlen", "zaehlen ist nicht mehr geteilt."),
        ] {
            press(&mut menu, &mut library, KeyCode::Char('t'));
            assert_shows(&mut menu, &library, &[before, "Einen Moment ..."]);
            library.answer(answer);
            menu.hear(library.take_news().into_iter().map(tell));
            assert_shows(&mut menu, &library, &[row, notice]);
            before = row;
        }
    }

    #[test]
    fn shared_programs_have_a_mark_and_names_stay_aligned() {
        let mut library = Library::default();
        let ratespiel = StoredProgram { favorite: true, ..stored("ratespiel", "10 CLS\n") };
        library.answer(Ok(Some(vec![ratespiel, stored("summe", "10 CLS\n")])));
        let mut menu = Menu::new();
        assert_shows(
            &mut menu,
            &library,
            &[
                "│>   Neues Programm ",
                "│    Nachrichten ",
                "│    Technic Hub ",
                "│  ♦ ratespiel ",
                "│    summe ",
                "│    Ausschalten ",
                "T: teilen ",
            ],
        );
        assert_eq!(mark_colours(&mut menu, &library), [(stripes::YELLOW, Color::Reset)]);

        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        press(&mut menu, &mut library, KeyCode::Down);
        assert_shows(
            &mut menu,
            &library,
            &["│> ♦ ratespiel ", "┌ ♦ ratespiel ─", "T: nicht mehr teilen ", "(F10 in Fuse: zurück)"],
        );
        // First in the title, then in the selected row.
        assert_eq!(
            mark_colours(&mut menu, &library),
            [(stripes::YELLOW, Color::Reset), (Color::Black, stripes::YELLOW)]
        );

        press(&mut menu, &mut library, KeyCode::Down);
        assert_shows(&mut menu, &library, &["│>   summe ", "┌ summe ─", "T: teilen "]);
    }

    #[test]
    fn every_sentence_fits_in_one_line() {
        // As long as a name can be on the Spectrum.
        let name = "ratespiel2";
        let mut one = loaded(&[]);
        save(&mut one, name);
        let mut many = loaded(&[]);
        for number in 10..30 {
            save(&mut many, &number.to_string());
        }
        let mark = |favorite| News::Marked(Mark { id: String::new(), name: name.into(), favorite });
        let sentences = [state(&one), state(&many)].into_iter().flatten().chain([
            explain(&Problem::NoConnection),
            explain(&Problem::TokenNotAccepted),
            explain(&Problem::Unexpected(503)),
            warning(&one.unsaved()),
            warning(&many.unsaved()),
            not_stored(name),
            tell(News::Refused(name.into())),
            // As long as LEGO allows the name of a hub to be.
            disconnected("Technic Hub 12"),
            tell(mark(true)),
            tell(mark(false)),
            tell(News::NotMarked(Problem::NoConnection)),
            tell(News::NotMarked(Problem::TokenNotAccepted)),
        ]);
        for sentence in sentences {
            assert!(sentence.chars().count() <= 80, "{sentence}");
        }
    }
}
