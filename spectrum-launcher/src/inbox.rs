//! The messages in Program Tracker as the menu knows them, and which of them he
//! has read. What he read without a connection is only in memory, so it is
//! unread again if the Spectrum is switched off before the connection is back.

use std::sync::Arc;
use std::time::Duration;

use crate::background::{Remote, Shared};
use crate::tracker::{Message, Problem, Tracker};

/// How often to look for new messages.
const RELOAD_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// The ID of a message he has read.
    MarkRead(String),
    Load,
}

pub type Answer = Result<Option<Vec<Message>>, Problem>;

#[derive(Default)]
pub struct Inbox {
    /// `None` until they are loaded. Kept when loading them again fails.
    messages: Option<Vec<Message>>,
    is_up_to_date: bool,
    /// The IDs of those he read that Program Tracker doesn't know about yet.
    waiting: Vec<String>,
    problem: Option<Problem>,
}

/// Loads the messages now and again every minute.
pub fn start(tracker: Arc<Tracker>) -> Arc<Shared<Inbox>> {
    let shared = Shared::<Inbox>::start(tracker);
    let inbox = shared.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(RELOAD_EVERY);
            inbox.update(Inbox::reload);
        }
    });
    shared
}

impl Inbox {
    /// Every message, newest first, or `None` while there are none to show.
    pub fn messages(&self) -> Option<&[Message]> {
        self.messages.as_deref()
    }

    pub fn unread(&self) -> usize {
        self.messages.iter().flatten().filter(|message| !message.read).count()
    }

    /// Loads the messages again. Until then, those from before are shown.
    pub fn reload(&mut self) {
        self.is_up_to_date = false;
    }

    /// Counts at once, and is told to Program Tracker as soon as possible.
    pub fn mark_read(&mut self, id: &str) {
        let mut unread = self.messages.iter_mut().flatten().filter(|message| !message.read);
        if let Some(message) = unread.find(|message| message.id == id) {
            message.read = true;
            self.waiting.push(id.into());
        }
    }
}

impl Remote for Inbox {
    type Request = Request;
    type Answer = Answer;

    fn next(&self) -> Option<Request> {
        if let Some(id) = self.waiting.first() {
            return Some(Request::MarkRead(id.clone()));
        }
        (!self.is_up_to_date).then_some(Request::Load)
    }

    fn ask(tracker: &Tracker, request: &Request) -> Answer {
        match request {
            Request::MarkRead(id) => tracker.mark_read(id).map(|()| None),
            Request::Load => tracker.messages().map(Some),
        }
    }

    fn answered(&mut self, request: Request, answer: Answer) {
        match (request, answer) {
            // Trying a refused one again can't help, and would hold up the others.
            (Request::MarkRead(id), Ok(_) | Err(Problem::Refused(_))) => {
                self.waiting.retain(|waiting| *waiting != id);
                self.problem = None;
            }
            (Request::Load, Ok(mut messages)) => {
                // He can have read one since the request.
                for message in messages.iter_mut().flatten() {
                    message.read |= self.waiting.contains(&message.id);
                }
                self.messages = messages;
                self.is_up_to_date = true;
                self.problem = None;
            }
            (_, Err(problem)) => self.problem = Some(problem),
        }
    }

    fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }
}

/// Lets the tests of the screens bring an inbox into a state.
#[cfg(test)]
impl Inbox {
    /// Gives this answer to the next request.
    pub fn answer(&mut self, answer: Answer) {
        let request = self.next().expect("there should be a request");
        self.answered(request, answer);
    }

    /// Unread messages with these titles, which are their IDs too, and texts.
    pub fn with(messages: &[(&str, &str)]) -> Self {
        let mut inbox = Self::default();
        inbox.receive(messages);
        inbox
    }

    /// Loads these messages.
    pub fn receive(&mut self, messages: &[(&str, &str)]) {
        self.reload();
        let messages = messages.iter().map(|(title, text)| Message {
            id: (*title).into(),
            title: (*title).into(),
            text: (*text).into(),
            read: false,
        });
        self.answer(Ok(Some(messages.collect())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: [(&str, &str); 2] = [("Zahlen raten", "1"), ("Summe", "2")];

    fn unread(inbox: &Inbox) -> Vec<&str> {
        let messages = inbox.messages().unwrap().iter();
        messages.filter(|message| !message.read).map(|message| message.id.as_str()).collect()
    }

    #[test]
    fn loads_until_it_works() {
        let mut inbox = Inbox::default();
        for problem in [Problem::NoConnection, Problem::TokenNotAccepted] {
            assert_eq!(inbox.next(), Some(Request::Load));
            inbox.answer(Err(problem.clone()));
            assert_eq!(inbox.messages(), None);
            assert_eq!(inbox.problem(), Some(&problem));
        }
        inbox.answer(Ok(Some(Vec::new())));
        assert_eq!(inbox.messages(), Some(&[][..]));
        assert_eq!(inbox.problem(), None);
        assert_eq!(inbox.next(), None);
    }

    #[test]
    fn marks_each_message_once() {
        let mut inbox = Inbox::with(&TWO);
        assert_eq!(inbox.unread(), 2);
        for _ in 0..2 {
            inbox.mark_read("Summe");
            assert_eq!(unread(&inbox), ["Zahlen raten"]);
            assert_eq!(inbox.unread(), 1);
        }
        assert_eq!(inbox.next(), Some(Request::MarkRead("Summe".into())));
        inbox.answer(Ok(None));
        assert_eq!(inbox.next(), None);
        assert_eq!(unread(&inbox), ["Zahlen raten"]);

        // It was read before, so there is nothing to tell.
        inbox.mark_read("Summe");
        assert_eq!(inbox.next(), None);
    }

    #[test]
    fn read_without_a_connection() {
        let mut inbox = Inbox::with(&TWO);
        inbox.reload();
        inbox.answer(Err(Problem::NoConnection));
        for id in ["Summe", "Zahlen raten"] {
            inbox.mark_read(id);
            inbox.answer(Err(Problem::NoConnection));
        }
        assert_eq!(inbox.unread(), 0);

        // Program Tracker hears of both before it is asked for the list.
        for id in ["Summe", "Zahlen raten"] {
            assert_eq!(inbox.next(), Some(Request::MarkRead(id.into())));
            inbox.answer(Ok(None));
            assert_eq!(inbox.problem(), None);
        }
        assert_eq!(inbox.next(), Some(Request::Load));
        assert_eq!(inbox.unread(), 0);
    }

    #[test]
    fn a_list_from_before_he_read_does_not_make_it_unread() {
        let mut inbox = Inbox::with(&TWO);
        inbox.reload();
        let request = inbox.next().unwrap();
        inbox.mark_read("Summe");
        let old = Inbox::with(&TWO).messages;
        inbox.answered(request, Ok(old));
        assert_eq!(unread(&inbox), ["Zahlen raten"]);
        assert_eq!(inbox.next(), Some(Request::MarkRead("Summe".into())));
    }

    #[test]
    fn a_refused_mark_does_not_hold_up_the_others() {
        let mut inbox = Inbox::with(&TWO);
        inbox.mark_read("Summe");
        inbox.mark_read("Zahlen raten");
        inbox.answer(Err(Problem::Refused("no such thing".into())));
        assert_eq!(inbox.problem(), None);
        assert_eq!(inbox.next(), Some(Request::MarkRead("Zahlen raten".into())));
    }
}
