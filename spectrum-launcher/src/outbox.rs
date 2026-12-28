//! Sends programs to Program Tracker. Each one waits in a folder until the
//! server has it, so nothing is lost without a connection.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ureq::Agent;

use crate::settings::Server;

const PATH: &str = "/api/device/submissions";

pub struct Program {
    pub name: String,
    pub listing: String,
    /// A TAP file that starts by itself.
    pub tape: Vec<u8>,
    /// A PNG the server accepts.
    pub screenshot: Option<Vec<u8>>,
}

/// What became of a program in the outbox.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Sent,
    /// The program itself is wrong, so it is dropped: trying again can't help.
    Refused(String),
    // It waits in the outbox after any of these.
    NoConnection,
    TokenNotAccepted,
    /// Says which setting is wrong.
    NotSetUp(String),
    /// The server answered with this unexpected status.
    ServerProblem(u16),
}

pub struct Outbox {
    dir: PathBuf,
    /// Asked for every delivery, so corrected settings work without a restart.
    server: Box<dyn Fn() -> Result<Server, String> + Send + Sync>,
    agent: Agent,
    /// Two deliveries at once could drop a program that was just replaced.
    busy: Mutex<()>,
}

impl Outbox {
    pub fn new(
        dir: PathBuf,
        server: impl Fn() -> Result<Server, String> + Send + Sync + 'static,
    ) -> Self {
        Self::with_agent(dir, server, agent(true))
    }

    fn with_agent(
        dir: PathBuf,
        server: impl Fn() -> Result<Server, String> + Send + Sync + 'static,
        agent: Agent,
    ) -> Self {
        Self { dir, server: Box::new(server), agent, busy: Mutex::new(()) }
    }

    /// Puts the program in the outbox, in place of an older one with its name,
    /// and delivers everything in there.
    pub fn send(&self, program: &Program) -> Result<Vec<(String, Outcome)>> {
        let _busy = self.busy.lock().unwrap();
        self.keep(program).with_context(|| format!("cannot write to {}", self.dir.display()))?;
        Ok(self.deliver_all())
    }

    /// Delivers what is still waiting.
    pub fn deliver(&self) -> Vec<(String, Outcome)> {
        let _busy = self.busy.lock().unwrap();
        self.deliver_all()
    }

    /// Writes the request to NAME.json. The name came from a file, so it is
    /// safe as one.
    fn keep(&self, program: &Program) -> std::io::Result<()> {
        let mut request = serde_json::json!({
            "name": program.name,
            "language": "sinclair-basic",
            "listing": program.listing,
            "tape": STANDARD.encode(&program.tape),
        });
        if let Some(screenshot) = &program.screenshot {
            request["screenshot"] = STANDARD.encode(screenshot).into();
        }
        std::fs::create_dir_all(&self.dir)?;
        // The Spectrum may be switched off at any time; never leave half a request.
        let half_written = self.dir.join(format!("{}.tmp", program.name));
        std::fs::write(&half_written, request.to_string())?;
        std::fs::rename(half_written, self.dir.join(format!("{}.json", program.name)))
    }

    fn deliver_all(&self) -> Vec<(String, Outcome)> {
        let waiting = self.waiting();
        if waiting.is_empty() {
            return Vec::new();
        }
        let server = (self.server)();
        // Set once a problem would be the same for every other program.
        let mut stopped = None;
        let mut deliver = |file: &Path| {
            if let Some(outcome) = &stopped {
                return Outcome::clone(outcome);
            }
            let outcome = match &server {
                Ok(server) => self.post(server, file),
                Err(problem) => Outcome::NotSetUp(problem.clone()),
            };
            match outcome {
                Outcome::Sent | Outcome::Refused(_) => {
                    // If this fails, it is sent again, which changes nothing.
                    let _ = std::fs::remove_file(file);
                }
                Outcome::ServerProblem(_) => {}
                Outcome::NoConnection | Outcome::TokenNotAccepted | Outcome::NotSetUp(_) => {
                    stopped = Some(outcome.clone());
                }
            }
            outcome
        };
        waiting.iter().map(|file| (crate::program_name(file), deliver(file))).collect()
    }

    fn waiting(&self) -> Vec<PathBuf> {
        // Without the folder, nothing was sent yet.
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.extension().is_some_and(|e| e == "json"))
            .collect();
        files.sort();
        files
    }

    fn post(&self, server: &Server, file: &Path) -> Outcome {
        let Ok(request) = std::fs::read(file) else {
            return Outcome::Refused("it cannot be read".into());
        };
        let response = self
            .agent
            .post(format!("{}{PATH}", server.origin))
            .header("Authorization", format!("Bearer {}", server.token))
            .content_type("application/json")
            .send(&request);
        let Ok(mut response) = response else { return Outcome::NoConnection };
        match response.status().as_u16() {
            200 | 201 => Outcome::Sent,
            400 | 413 => {
                let body = response.body_mut().read_to_vec().unwrap_or_default();
                let reason = serde_json::from_slice::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|body| Some(body.get("error")?.as_str()?.to_owned()));
                Outcome::Refused(reason.unwrap_or("Program Tracker did not accept it".into()))
            }
            401 => Outcome::TokenNotAccepted,
            status => Outcome::ServerProblem(status),
        }
    }
}

fn agent(https_only: bool) -> Agent {
    Agent::config_builder()
        .https_only(https_only)
        .http_status_as_error(false)
        // A redirect, for example to a sign-in page, would not have taken the program.
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into()
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    use super::*;

    /// An outbox in an empty folder that sends to a local port over plain HTTP,
    /// which `Outbox::new` cannot.
    struct Spectrum {
        dir: PathBuf,
        address: String,
        outbox: Outbox,
    }

    impl Spectrum {
        fn new(test: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("spectrum-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            // Free again once dropped, so nobody answers until `answer`.
            let address =
                TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
            let origin = format!("http://{address}");
            let server = move || Ok(Server { origin: origin.clone(), token: "secret".into() });
            let outbox = Outbox::with_agent(dir.clone(), server, agent(false));
            Self { dir, address, outbox }
        }

        /// Answers one request per given status and body, and returns the requests.
        fn answer(&self, answers: &'static [(u16, &str)]) -> JoinHandle<Vec<Request>> {
            let listener = TcpListener::bind(&self.address).unwrap();
            std::thread::spawn(move || {
                answers.iter().map(|answer| answer_one(&listener, *answer)).collect()
            })
        }

        fn send(&self, name: &str, listing: &str) -> Vec<(String, Outcome)> {
            let program = Program {
                name: name.into(),
                listing: listing.into(),
                tape: b"tape".into(),
                screenshot: None,
            };
            self.outbox.send(&program).unwrap()
        }

        fn waiting(&self) -> Vec<String> {
            self.outbox.waiting().iter().map(|file| crate::program_name(file)).collect()
        }
    }

    impl Drop for Spectrum {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    struct Request {
        /// The request line and headers, in lower case.
        head: String,
        body: serde_json::Value,
    }

    fn answer_one(listener: &TcpListener, (status, body): (u16, &str)) -> Request {
        let mut stream = BufReader::new(listener.accept().unwrap().0);
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            assert_ne!(stream.read_line(&mut head).unwrap(), 0);
        }
        let head = head.to_lowercase();
        let length = head.split("content-length: ").nth(1).unwrap().lines().next().unwrap();
        let mut request = vec![0; length.parse().unwrap()];
        stream.read_exact(&mut request).unwrap();
        write!(
            stream.get_mut(),
            "HTTP/1.1 {status} X\r\nLocation: /elsewhere\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        Request { head, body: serde_json::from_slice(&request).unwrap() }
    }

    fn outcome(name: &str, outcome: Outcome) -> (String, Outcome) {
        (name.into(), outcome)
    }

    #[test]
    fn sent() {
        let spectrum = Spectrum::new("sent");
        let server = spectrum.answer(&[(201, "{}"), (200, "{}")]);
        for _ in 0..2 {
            let outcomes = spectrum.send("mein spiel", "10 PRINT \"ü\"\n");
            assert_eq!(outcomes, [outcome("mein spiel", Outcome::Sent)]);
            assert!(spectrum.waiting().is_empty());
        }

        let request = &server.join().unwrap()[0];
        assert!(request.head.starts_with("post /api/device/submissions http/1.1\r\n"));
        assert!(request.head.contains("\r\nauthorization: bearer secret\r\n"));
        assert!(request.head.contains("\r\ncontent-type: application/json\r\n"));
        assert_eq!(
            request.body,
            serde_json::json!({
                "name": "mein spiel",
                "language": "sinclair-basic",
                "listing": "10 PRINT \"ü\"\n",
                "tape": "dGFwZQ==",
            })
        );
    }

    #[test]
    fn sent_with_a_screenshot() {
        let spectrum = Spectrum::new("screenshot");
        let server = spectrum.answer(&[(201, "{}")]);
        let program = Program {
            name: "spiel".into(),
            listing: "10 CLS\n".into(),
            tape: b"tape".into(),
            screenshot: Some(b"png".into()),
        };
        assert_eq!(spectrum.outbox.send(&program).unwrap(), [outcome("spiel", Outcome::Sent)]);
        assert_eq!(server.join().unwrap()[0].body["screenshot"], "cG5n");
    }

    #[test]
    fn offline_then_delivered() {
        let spectrum = Spectrum::new("offline");
        assert_eq!(spectrum.send("eins", "10 CLS\n"), [outcome("eins", Outcome::NoConnection)]);
        assert_eq!(spectrum.waiting(), ["eins"]);

        let server = spectrum.answer(&[(201, "{}"), (201, "{}")]);
        assert_eq!(
            spectrum.send("zwei", "10 CLS\n"),
            [outcome("eins", Outcome::Sent), outcome("zwei", Outcome::Sent)]
        );
        assert!(spectrum.waiting().is_empty());
        server.join().unwrap();
    }

    #[test]
    fn replaced_by_a_newer_send() {
        let spectrum = Spectrum::new("replaced");
        spectrum.send("spiel", "10 CLS\n");
        spectrum.send("spiel", "10 STOP\n");

        let server = spectrum.answer(&[(201, "{}")]);
        assert_eq!(spectrum.outbox.deliver(), [outcome("spiel", Outcome::Sent)]);
        assert_eq!(server.join().unwrap()[0].body["listing"], "10 STOP\n");
        assert!(spectrum.outbox.deliver().is_empty());
    }

    #[test]
    fn refused_as_invalid() {
        let spectrum = Spectrum::new("refused");
        let server = spectrum.answer(&[(400, r#"{"error":"The listing is empty"}"#), (413, "")]);
        let refused = |reason: &str| [outcome("spiel", Outcome::Refused(reason.into()))];
        assert_eq!(spectrum.send("spiel", ""), refused("The listing is empty"));
        assert_eq!(spectrum.send("spiel", ""), refused("Program Tracker did not accept it"));
        assert!(spectrum.waiting().is_empty());
        server.join().unwrap();
    }

    #[test]
    fn token_not_accepted() {
        let spectrum = Spectrum::new("token");
        spectrum.send("eins", "10 CLS\n");
        // One answer is enough: the other program is not tried with the same token.
        let server = spectrum.answer(&[(401, r#"{"error":"Unauthorized"}"#)]);
        assert_eq!(
            spectrum.send("zwei", "10 CLS\n"),
            [
                outcome("eins", Outcome::TokenNotAccepted),
                outcome("zwei", Outcome::TokenNotAccepted)
            ]
        );
        assert_eq!(spectrum.waiting(), ["eins", "zwei"]);
        server.join().unwrap();
    }

    #[test]
    fn other_answers_keep_the_program() {
        let spectrum = Spectrum::new("other");
        let server = spectrum.answer(&[(503, ""), (302, "")]);
        for status in [503, 302] {
            let outcomes = spectrum.send("spiel", "10 CLS\n");
            assert_eq!(outcomes, [outcome("spiel", Outcome::ServerProblem(status))]);
            assert_eq!(spectrum.waiting(), ["spiel"]);
        }
        server.join().unwrap();
    }

    #[test]
    fn waits_until_it_is_set_up() {
        let mut spectrum = Spectrum::new("setup");
        spectrum.outbox.server = Box::new(|| Err("~/.env is missing".into()));
        let not_set_up = Outcome::NotSetUp("~/.env is missing".into());
        assert_eq!(spectrum.send("spiel", "10 CLS\n"), [outcome("spiel", not_set_up)]);
        assert_eq!(spectrum.waiting(), ["spiel"]);
    }

    #[test]
    fn never_sends_the_token_over_plain_http() {
        let spectrum = Spectrum::new("https");
        let listener = TcpListener::bind(&spectrum.address).unwrap();
        listener.set_nonblocking(true).unwrap();
        let origin = format!("http://{}", spectrum.address);
        let server = move || Ok(Server { origin: origin.clone(), token: "secret".into() });
        let outbox = Outbox::new(spectrum.dir.clone(), server);
        let program = Program {
            name: "x".into(),
            listing: "10 CLS\n".into(),
            tape: Vec::new(),
            screenshot: None,
        };
        assert_eq!(outbox.send(&program).unwrap(), [outcome("x", Outcome::NoConnection)]);
        assert!(listener.accept().is_err());
    }
}
