//! The fullscreen menu shown on the Spectrum's TV.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Margin};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListState, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};

use crate::share::{Repo, Sent, program_name};
use crate::stripes::{self, Stripes};

enum Item {
    New,
    Program {
        path: PathBuf,
        name: String,
        listing: Result<String, String>,
    },
    ShutDown,
}

struct Menu {
    tapes: PathBuf,
    repo: Arc<Repo>,
    items: Vec<Item>,
    list: ListState,
    status: String,
    sending: bool,
    results: (Sender<String>, Receiver<String>),
}

pub fn run(tapes: PathBuf, repo: PathBuf) -> Result<()> {
    std::fs::create_dir_all(&tapes)?;
    let mut menu = Menu {
        tapes,
        repo: Arc::new(Repo::new(repo)),
        items: Vec::new(),
        list: ListState::default().with_selected(Some(0)),
        status: String::new(),
        sending: false,
        results: channel(),
    };
    menu.reload()?;

    // Deliver anything that was sent while offline.
    let repo = menu.repo.clone();
    std::thread::spawn(move || repo.push());

    let mut terminal = ratatui::init();
    stripes::set_console_palette()?;
    let result = menu.show(&mut terminal);
    ratatui::restore();
    result
}

impl Menu {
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
                    Ok(output) if output.status.success() => "Goodbye!".into(),
                    _ => "Could not shut down.".into(),
                };
                return Ok(());
            }
        };
        self.status = match self.start_fuse(terminal, tape.as_deref())? {
            Ok(()) => String::new(),
            Err(error) => format!("Could not start Fuse: {error}"),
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
            // Tells the patched Fuse where SAVE "name" goes.
            .env("FUSE_SAVE_DIR", &self.tapes);
        if let Some(tape) = tape {
            fuse.arg("--tape").arg(tape);
        }
        ratatui::restore();
        let status = fuse.status();
        *terminal = ratatui::init();
        stripes::set_console_palette()?;
        // Keys pressed inside Fuse also reach the console; drop them.
        while event::poll(Duration::ZERO)? {
            event::read()?;
        }
        Ok(status.map(|_| ()))
    }

    fn send(&mut self) {
        let Item::Program { name, listing, .. } = self.selected() else {
            self.status = "Choose one of your programs first.".into();
            return;
        };
        if self.sending {
            return;
        }
        let (name, listing) = match listing {
            Ok(listing) => (name.clone(), listing.clone()),
            Err(error) => {
                self.status = format!("Cannot send {name}: {error}");
                return;
            }
        };
        self.status = format!("Sending {name} ...");
        self.sending = true;
        let (repo, results) = (self.repo.clone(), self.results.0.clone());
        std::thread::spawn(move || {
            let _ = results.send(match repo.send(&name, &listing) {
                Ok(Sent::Now) => format!("{name} was sent!"),
                Ok(Sent::Later) => format!("No connection. {name} will be sent later."),
                Err(error) => format!("Could not send {name}: {error:#}"),
            });
        });
    }

    fn reload(&mut self) -> Result<()> {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(&self.tapes)?
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                // Fuse's half-written files are named .NAME.tzx.tmp
                path.extension().is_some_and(|e| e == "tzx" || e == "tap")
            })
            .collect();
        paths.sort();
        self.items = vec![Item::New];
        self.items.extend(paths.into_iter().map(|path| Item::Program {
            name: program_name(&path),
            listing: crate::listing(&path).map_err(|error| format!("{error:#}")),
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
            Item::New => "New program",
            Item::Program { name, .. } => name,
            Item::ShutDown => "Shut down",
        });
        let list = List::new(names)
            .block(Block::bordered().title(" Programs "))
            .highlight_symbol("> ")
            .highlight_style(Style::new().fg(Color::Black).bg(stripes::YELLOW));
        frame.render_stateful_widget(list, left, &mut self.list);

        let (title, text) = match self.selected() {
            Item::New => ("New program", "Start with an empty Spectrum."),
            Item::Program { name, listing, .. } => {
                (name.as_str(), listing.as_ref().unwrap_or_else(|error| error).as_str())
            }
            Item::ShutDown => ("Shut down", "Turn the Spectrum off."),
        };
        let preview = Paragraph::new(text)
            .wrap(Wrap { trim: false })
            .block(Block::bordered().title(format!(" {title} ")));
        frame.render_widget(preview, right);

        frame.render_widget(Line::from(self.status.as_str()).bold().fg(stripes::YELLOW), status);
        frame.render_widget(
            Line::from("Up/Down: choose   Enter: start   S: send   (F10 in Fuse: come back)"),
            help,
        );
    }
}
