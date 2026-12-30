//! The programs in Program Tracker as the menu knows them, and everything that
//! still has to be stored there. It is only in memory, so what is not stored yet
//! is lost when the Spectrum is switched off.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use crate::tracker::{Problem, Program, StoredProgram, Tracker};

/// How long to wait after a problem before trying again.
const RETRY_AFTER: Duration = Duration::from_secs(5);

/// Something to store. Both are the same request.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// He saved this program.
    Saved(Program),
    /// Only the screen is new, so nothing he wrote depends on it.
    Screen(Program),
}

impl Change {
    fn program(&self) -> &Program {
        match self {
            Self::Saved(program) | Self::Screen(program) => program,
        }
    }
}

/// The favorite mark a program shall have.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: String,
    pub name: String,
    pub favorite: bool,
}

/// What happened in the background, for the menu to tell once.
#[derive(Debug, PartialEq)]
pub enum News {
    /// Program Tracker will never take this program.
    Refused(String),
    Marked(Mark),
    NotMarked(Problem),
}

#[derive(Clone, Debug, PartialEq)]
enum Request {
    Mark(Mark),
    Store(Change),
    Load,
}

type Answer = Result<Option<Vec<StoredProgram>>, Problem>;

/// Decides what to ask Program Tracker next, and what its answers mean.
#[derive(Default)]
pub struct Library {
    /// `None` until they are loaded.
    programs: Option<Vec<StoredProgram>>,
    /// In the order they happened.
    waiting: VecDeque<Change>,
    mark: Option<Mark>,
    problem: Option<Problem>,
    news: Vec<News>,
}

impl Library {
    /// Every program by name, or `None` while they can't be shown.
    pub fn programs(&self) -> Option<&[StoredProgram]> {
        self.programs.as_deref()
    }

    /// Why nothing can be loaded or stored at the moment. It is tried again.
    pub fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }

    /// The names of the programs he saved that are not stored yet.
    pub fn unsaved(&self) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        for change in &self.waiting {
            if let Change::Saved(program) = change {
                if !names.contains(&program.name.as_str()) {
                    names.push(&program.name);
                }
            }
        }
        names
    }

    pub fn take_news(&mut self) -> Vec<News> {
        std::mem::take(&mut self.news)
    }

    pub fn store(&mut self, change: Change) {
        self.waiting.push_back(change);
    }

    /// Loads the programs again, once everything is stored.
    pub fn reload(&mut self) {
        self.programs = None;
    }

    pub fn mark(&mut self, mark: Mark) {
        self.mark = Some(mark);
    }

    fn next(&self) -> Option<Request> {
        if let Some(mark) = &self.mark {
            return Some(Request::Mark(mark.clone()));
        }
        if let Some(change) = self.waiting.front() {
            return Some(Request::Store(change.clone()));
        }
        self.programs.is_none().then_some(Request::Load)
    }

    fn answered(&mut self, request: Request, answer: Answer) {
        match (request, answer) {
            // Asked once. He can press the key again.
            (Request::Mark(mark), answer) => {
                self.mark = None;
                self.news.push(match answer {
                    Ok(_) => {
                        let programs = self.programs.iter_mut().flatten();
                        for program in programs.filter(|program| program.id == mark.id) {
                            program.favorite = mark.favorite;
                        }
                        News::Marked(mark)
                    }
                    Err(problem) => News::NotMarked(problem),
                });
            }
            (Request::Store(_), Ok(_)) => {
                self.waiting.pop_front();
                self.problem = None;
            }
            // Trying again can't help, and would hold up the others.
            (Request::Store(change), Err(Problem::Refused(_))) => {
                self.waiting.pop_front();
                self.problem = None;
                self.news.push(News::Refused(change.program().name.clone()));
            }
            (Request::Load, Ok(programs)) => {
                self.problem = None;
                // With a change since the request, the list is already old.
                if self.waiting.is_empty() {
                    self.programs = programs;
                }
            }
            (Request::Store(_) | Request::Load, Err(problem)) => self.problem = Some(problem),
        }
    }
}

/// The library, kept up to date by a thread that talks to Program Tracker.
pub struct Shared {
    library: Mutex<Library>,
    changed: Condvar,
}

impl Shared {
    pub fn start(tracker: Arc<Tracker>) -> Arc<Self> {
        let shared = Arc::new(Self { library: Mutex::default(), changed: Condvar::new() });
        let worker = shared.clone();
        std::thread::spawn(move || worker.work(&tracker));
        shared
    }

    pub fn lock(&self) -> MutexGuard<'_, Library> {
        self.library.lock().unwrap()
    }

    /// Changes the library and lets the thread react to it at once.
    pub fn update<T>(&self, change: impl FnOnce(&mut Library) -> T) -> T {
        let result = change(&mut self.lock());
        self.changed.notify_one();
        result
    }

    fn work(&self, tracker: &Tracker) {
        loop {
            // The library isn't locked while Program Tracker is asked.
            let request = self.next();
            let answer = ask(tracker, &request);
            let mut library = self.lock();
            library.answered(request, answer);
            if library.problem.is_some() {
                drop(self.changed.wait_timeout(library, RETRY_AFTER).unwrap());
            }
        }
    }

    fn next(&self) -> Request {
        let mut library = self.lock();
        loop {
            if let Some(request) = library.next() {
                return request;
            }
            library = self.changed.wait(library).unwrap();
        }
    }
}

fn ask(tracker: &Tracker, request: &Request) -> Answer {
    match request {
        Request::Mark(mark) => tracker.set_favorite(&mark.id, mark.favorite).map(|()| None),
        Request::Store(change) => tracker.save(change.program()).map(|()| None),
        Request::Load => tracker.programs().map(Some),
    }
}

/// Lets the tests of the menu bring a library into a state.
#[cfg(test)]
impl Library {
    /// Gives this answer to a request to load, or to store if something waits.
    pub fn answer(&mut self, answer: Answer) {
        let request = self.next().expect("there should be a request");
        self.answered(request, answer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(name: &str) -> Program {
        Program {
            name: name.into(),
            listing: "10 CLS\n".into(),
            tape: b"tape".into(),
            screenshot: None,
        }
    }

    fn saved(name: &str) -> Change {
        Change::Saved(program(name))
    }

    fn stored(name: &str) -> StoredProgram {
        StoredProgram {
            id: format!("id of {name}"),
            name: name.into(),
            favorite: false,
            listing: "10 CLS\n".into(),
            tape: None,
        }
    }

    fn loaded(names: &[&str]) -> Library {
        let mut library = Library::default();
        library.answer(Ok(Some(names.iter().map(|name| stored(name)).collect())));
        library
    }

    #[test]
    fn loads_until_it_works() {
        let mut library = Library::default();
        for problem in [Problem::NoConnection, Problem::TokenNotAccepted] {
            assert_eq!(library.next(), Some(Request::Load));
            library.answer(Err(problem.clone()));
            assert_eq!(library.programs(), None);
            assert_eq!(library.problem(), Some(&problem));
        }
        library.answer(Ok(Some(vec![stored("summe")])));
        assert_eq!(library.programs(), Some(&[stored("summe")][..]));
        assert_eq!(library.problem(), None);
        assert_eq!(library.next(), None);
    }

    #[test]
    fn saves_wait_and_then_go_out_in_order() {
        let mut library = loaded(&[]);
        library.store(saved("eins"));
        library.answer(Err(Problem::NoConnection));
        library.store(saved("zwei"));
        library.store(saved("eins"));
        library.reload();
        assert_eq!(library.unsaved(), ["eins", "zwei"]);

        for (expected, unsaved) in
            [("eins", &["zwei", "eins"][..]), ("zwei", &["eins"]), ("eins", &[])]
        {
            assert_eq!(library.next(), Some(Request::Store(saved(expected))));
            library.answer(Ok(None));
            assert_eq!(library.unsaved(), unsaved);
            assert_eq!(library.problem(), None);
        }
        assert_eq!(library.next(), Some(Request::Load));
    }

    #[test]
    fn a_refused_program_does_not_hold_up_the_others() {
        let mut library = loaded(&[]);
        library.store(saved("leer"));
        library.store(saved("gut"));
        library.answer(Err(Problem::Refused("The listing is empty".into())));
        assert_eq!(library.take_news(), [News::Refused("leer".into())]);
        assert_eq!(library.take_news(), []);
        assert_eq!(library.next(), Some(Request::Store(saved("gut"))));
    }

    #[test]
    fn only_a_screen_is_no_unsaved_program() {
        let mut library = loaded(&[]);
        library.store(Change::Screen(program("spiel")));
        assert!(library.unsaved().is_empty());
        assert_eq!(library.next(), Some(Request::Store(Change::Screen(program("spiel")))));
    }

    #[test]
    fn a_list_from_before_a_save_is_loaded_again() {
        let mut library = Library::default();
        let request = library.next().unwrap();
        library.store(saved("neu"));
        library.answered(request, Ok(Some(Vec::new())));
        assert_eq!(library.programs(), None);
        library.answer(Ok(None));
        assert_eq!(library.next(), Some(Request::Load));
    }

    #[test]
    fn marks_once() {
        let mut library = loaded(&["eins", "zwei"]);
        let mark = Mark { id: "id of zwei".into(), name: "zwei".into(), favorite: true };
        library.mark(mark.clone());
        library.answer(Err(Problem::NoConnection));
        assert_eq!(library.take_news(), [News::NotMarked(Problem::NoConnection)]);
        assert_eq!(library.programs(), loaded(&["eins", "zwei"]).programs());
        assert_eq!(library.next(), None);

        library.mark(mark.clone());
        library.answer(Ok(None));
        assert_eq!(library.take_news(), [News::Marked(mark)]);
        let favorites: Vec<_> = library.programs().unwrap().iter().map(|p| p.favorite).collect();
        assert_eq!(favorites, [false, true]);
    }
}
