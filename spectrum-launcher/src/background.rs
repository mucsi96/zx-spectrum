//! Keeps what the menu shows up to date with Program Tracker, in a thread, so
//! the menu never waits for the connection.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use crate::tracker::{Problem, Tracker};

/// How long to wait after a problem before trying again.
const RETRY_AFTER: Duration = Duration::from_secs(5);

/// Decides what to ask Program Tracker next, and what its answers mean.
pub trait Remote: Default + Send + 'static {
    type Request;
    type Answer;

    fn next(&self) -> Option<Self::Request>;
    fn ask(tracker: &Tracker, request: &Self::Request) -> Self::Answer;
    fn answered(&mut self, request: Self::Request, answer: Self::Answer);
    /// Why the last request failed, if it is to be tried again.
    fn problem(&self) -> Option<&Problem>;
}

/// The state of a `Remote`, and the thread that talks to Program Tracker for it.
pub struct Shared<R> {
    remote: Mutex<R>,
    changed: Condvar,
}

impl<R: Remote> Shared<R> {
    pub fn start(tracker: Arc<Tracker>) -> Arc<Self> {
        let shared = Arc::new(Self { remote: Mutex::default(), changed: Condvar::new() });
        let worker = shared.clone();
        std::thread::spawn(move || worker.work(&tracker));
        shared
    }

    pub fn lock(&self) -> MutexGuard<'_, R> {
        self.remote.lock().unwrap()
    }

    /// Changes the state and lets the thread react to it at once.
    pub fn update<T>(&self, change: impl FnOnce(&mut R) -> T) -> T {
        let result = change(&mut self.lock());
        self.changed.notify_one();
        result
    }

    fn work(&self, tracker: &Tracker) {
        loop {
            // The state isn't locked while Program Tracker is asked.
            let request = self.next();
            let answer = R::ask(tracker, &request);
            let mut remote = self.lock();
            remote.answered(request, answer);
            if remote.problem().is_some() {
                drop(self.changed.wait_timeout(remote, RETRY_AFTER).unwrap());
            }
        }
    }

    fn next(&self) -> R::Request {
        let mut remote = self.lock();
        loop {
            if let Some(request) = remote.next() {
                return request;
            }
            remote = self.changed.wait(remote).unwrap();
        }
    }
}
