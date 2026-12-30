//! What the Spectrum asks Program Tracker for: reading, saving and marking
//! programs, and reading messages and marking them as read.

use std::fmt::{self, Display, Formatter};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use ureq::http::Request;
use ureq::{Agent, AsSendBody};

use crate::settings::Server;

const PROGRAMS: &str = "/api/device/programs";
const FAVORITE: &str = "/api/device/programs/favorite";
const MESSAGES: &str = "/api/device/messages";
const READ: &str = "/api/device/messages/read";

/// A program to be saved under its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub name: String,
    pub listing: String,
    /// A TAP file that starts by itself.
    pub tape: Vec<u8>,
    /// A PNG the server accepts.
    pub screenshot: Option<Vec<u8>>,
}

impl Program {
    /// The request that saves it.
    fn to_json(&self) -> String {
        let mut request = serde_json::json!({
            "name": self.name,
            "language": "sinclair-basic",
            "listing": self.listing,
            "tape": STANDARD.encode(&self.tape),
        });
        if let Some(screenshot) = &self.screenshot {
            request["screenshot"] = STANDARD.encode(screenshot).into();
        }
        request.to_string()
    }
}

/// A program as Program Tracker has it, with its latest version.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct StoredProgram {
    pub id: String,
    pub name: String,
    pub favorite: bool,
    pub listing: String,
    /// A TAP file, unless the program was stored without one.
    #[serde(deserialize_with = "from_base64")]
    pub tape: Option<Vec<u8>>,
}

/// Written to him by the owner of Program Tracker.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Message {
    pub id: String,
    pub title: String,
    /// Markdown.
    pub text: String,
    pub read: bool,
}

/// Why Program Tracker did not do what it was asked.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// The program itself is wrong, for this reason. Trying again can't help.
    Refused(String),
    NoConnection,
    TokenNotAccepted,
    /// Says in German which setting is wrong.
    NotSetUp(String),
    /// The server gave an unexpected answer with this status.
    Unexpected(u16),
}

pub struct Tracker {
    /// Asked for every request, so corrected settings work without a restart.
    server: Box<dyn Fn() -> Result<Server, String> + Send + Sync>,
    agent: Agent,
}

impl Tracker {
    pub fn new(server: impl Fn() -> Result<Server, String> + Send + Sync + 'static) -> Self {
        Self { server: Box::new(server), agent: agent(true) }
    }

    /// Every program by name, favorite or not.
    pub fn programs(&self) -> Result<Vec<StoredProgram>, Problem> {
        self.read(PROGRAMS)
    }

    /// Every message with its text, newest first.
    pub fn messages(&self) -> Result<Vec<Message>, Problem> {
        self.read(MESSAGES)
    }

    /// Stores the program as the latest version of its name.
    pub fn save(&self, program: &Program) -> Result<(), Problem> {
        self.request("POST", PROGRAMS, program.to_json())?;
        Ok(())
    }

    /// Decides whether the owner of Program Tracker sees the program.
    pub fn set_favorite(&self, id: &str, favorite: bool) -> Result<(), Problem> {
        let mark = serde_json::json!({ "id": id, "favorite": favorite });
        self.request("PUT", FAVORITE, mark.to_string())?;
        Ok(())
    }

    /// Remembers that he has read this message.
    pub fn mark_read(&self, id: &str) -> Result<(), Problem> {
        let mark = serde_json::json!({ "id": id });
        self.request("PUT", READ, mark.to_string())?;
        Ok(())
    }

    fn read<T: DeserializeOwned>(&self, path: &str) -> Result<T, Problem> {
        let (status, body) = self.request("GET", path, ())?;
        serde_json::from_slice(&body).map_err(|_| Problem::Unexpected(status))
    }

    /// The status and body of a successful answer.
    fn request(
        &self,
        method: &str,
        path: &str,
        json: impl AsSendBody,
    ) -> Result<(u16, Vec<u8>), Problem> {
        let Server { origin, token } = (self.server)().map_err(Problem::NotSetUp)?;
        let request = Request::builder()
            .method(method)
            .uri(format!("{origin}{path}"))
            .header("Authorization", format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .body(json)
            .expect("the settings allow only a host name and a printable token");
        let mut response = self.agent.run(request).map_err(|_| Problem::NoConnection)?;
        let status = response.status().as_u16();
        // The connection can still fail halfway through the answer.
        let body = response.body_mut().read_to_vec().map_err(|_| Problem::NoConnection)?;
        match status {
            200 | 201 | 204 => Ok((status, body)),
            400 | 413 => Err(Problem::Refused(reason(status, &body))),
            401 => Err(Problem::TokenNotAccepted),
            _ => Err(Problem::Unexpected(status)),
        }
    }
}

/// The server says it as `{"error": "..."}`.
fn reason(status: u16, body: &[u8]) -> String {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|answer| Some(answer["error"].as_str()?.to_owned()))
        .unwrap_or_else(|| format!("status {status}"))
}

/// For the command line, so it is English.
impl Display for Problem {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self {
            Self::Refused(reason) => write!(f, "Program Tracker refused it: {reason}"),
            Self::NoConnection => write!(f, "there is no connection to Program Tracker"),
            Self::TokenNotAccepted => write!(f, "Program Tracker does not accept the device token"),
            Self::NotSetUp(reason) => write!(f, "Program Tracker is not set up: {reason}"),
            Self::Unexpected(status) => {
                write!(f, "Program Tracker gave an unexpected answer with status {status}")
            }
        }
    }
}

fn from_base64<'de, D: Deserializer<'de>>(json: D) -> Result<Option<Vec<u8>>, D::Error> {
    Option::<String>::deserialize(json)?
        .map(|encoded| STANDARD.decode(encoded).map_err(D::Error::custom))
        .transpose()
}

fn agent(https_only: bool) -> Agent {
    Agent::config_builder()
        .https_only(https_only)
        .http_status_as_error(false)
        // A redirect, for example to a sign-in page, is not the server's answer.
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

    use serde_json::json;

    use super::*;

    struct Received {
        /// The request line and headers, in lower case.
        head: String,
        /// `Null` for a request without a body.
        body: Value,
    }

    fn listener() -> (TcpListener, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        (listener, origin)
    }

    /// Talks plain HTTP, which `Tracker::new` never does.
    fn tracker(origin: String) -> Tracker {
        let server = move || Ok(Server { origin: origin.clone(), token: "secret".into() });
        Tracker { agent: agent(false), ..Tracker::new(server) }
    }

    /// A tracker whose server gives one answer, and the request it got.
    fn answering(status: u16, body: impl Into<String>) -> (Tracker, JoinHandle<Received>) {
        let (listener, origin) = listener();
        let body = body.into();
        let server = std::thread::spawn(move || {
            let mut stream = BufReader::new(listener.accept().unwrap().0);
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                assert_ne!(stream.read_line(&mut head).unwrap(), 0);
            }
            let head = head.to_lowercase();
            let length = head
                .split("content-length: ")
                .nth(1)
                .map_or(0, |rest| rest.lines().next().unwrap().parse().unwrap());
            let mut request = vec![0; length];
            stream.read_exact(&mut request).unwrap();
            // 204 has neither a body nor its length.
            let length = match status {
                204 => String::new(),
                _ => format!("Content-Length: {}\r\n", body.len()),
            };
            write!(
                stream.get_mut(),
                "HTTP/1.1 {status} X\r\nLocation: /elsewhere\r\nConnection: close\r\n{length}\r\n{body}"
            )
            .unwrap();
            Received { head, body: serde_json::from_slice(&request).unwrap_or_default() }
        });
        (tracker(origin), server)
    }

    fn program() -> Program {
        Program {
            name: "mein spiel".into(),
            listing: "10 PRINT \"ü\"\n".into(),
            tape: b"tape".into(),
            screenshot: None,
        }
    }

    /// What each request says when the server gives this answer.
    fn problems(status: u16, body: &str) -> [Problem; 5] {
        let ask = |request: fn(&Tracker) -> Option<Problem>| {
            let (tracker, server) = answering(status, body);
            let problem = request(&tracker).expect("should be a problem");
            server.join().unwrap();
            problem
        };
        [
            ask(|tracker| tracker.programs().err()),
            ask(|tracker| tracker.messages().err()),
            ask(|tracker| tracker.save(&program()).err()),
            ask(|tracker| tracker.set_favorite("7d0f", true).err()),
            ask(|tracker| tracker.mark_read("7d0f").err()),
        ]
    }

    fn assert_authorized(request: &Received, request_line: &str) {
        assert!(request.head.starts_with(&format!("{request_line} http/1.1\r\n")));
        assert!(request.head.contains("\r\nauthorization: bearer secret\r\n"));
    }

    #[test]
    fn lists_programs() {
        let answer = json!([
            {
                "id": "7d0f", "name": "ratespiel", "language": "sinclair-basic",
                "favorite": true, "listing": "10 CLS\n", "tape": "dGFwZQ==",
            },
            {
                "id": "2f5e", "name": "summe", "language": "sinclair-basic",
                "favorite": false, "listing": "10 PRINT \"ü\"\n", "tape": null,
            },
        ]);
        let (tracker, server) = answering(200, answer.to_string());
        let expected = [
            StoredProgram {
                id: "7d0f".into(),
                name: "ratespiel".into(),
                favorite: true,
                listing: "10 CLS\n".into(),
                tape: Some(b"tape".into()),
            },
            StoredProgram {
                id: "2f5e".into(),
                name: "summe".into(),
                favorite: false,
                listing: "10 PRINT \"ü\"\n".into(),
                tape: None,
            },
        ];
        assert_eq!(tracker.programs().unwrap(), expected);
        assert_authorized(&server.join().unwrap(), "get /api/device/programs");
    }

    #[test]
    fn lists_messages() {
        let answer = json!([
            {
                "id": "7d0f", "title": "Zahlen raten", "sentAt": "2026-12-30T10:00:00Z",
                "text": "Rate eine **Zahl**.", "read": false,
            },
            {
                "id": "2f5e", "title": "Summe", "sentAt": "2026-12-24T10:00:00Z",
                "text": "1+2", "read": true,
            },
        ]);
        let (tracker, server) = answering(200, answer.to_string());
        let expected = [
            ("7d0f", "Zahlen raten", "Rate eine **Zahl**.", false),
            ("2f5e", "Summe", "1+2", true),
        ]
        .map(|(id, title, text, read)| Message {
            id: id.into(),
            title: title.into(),
            text: text.into(),
            read,
        });
        assert_eq!(tracker.messages().unwrap(), expected);
        assert_authorized(&server.join().unwrap(), "get /api/device/messages");
    }

    #[test]
    fn saves_a_program() {
        // A new version, and a listing that is still the latest.
        for status in [201, 200] {
            let (tracker, server) = answering(status, "{}");
            assert_eq!(tracker.save(&program()), Ok(()));

            let request = server.join().unwrap();
            assert_authorized(&request, "post /api/device/programs");
            assert!(request.head.contains("\r\ncontent-type: application/json\r\n"));
            assert_eq!(
                request.body,
                json!({
                    "name": "mein spiel",
                    "language": "sinclair-basic",
                    "listing": "10 PRINT \"ü\"\n",
                    "tape": "dGFwZQ==",
                })
            );
        }
    }

    #[test]
    fn saves_a_screenshot() {
        let (tracker, server) = answering(201, "{}");
        let program = Program { screenshot: Some(b"png".into()), ..program() };
        assert_eq!(tracker.save(&program), Ok(()));
        assert_eq!(server.join().unwrap().body["screenshot"], "cG5n");
    }

    #[test]
    fn marks_a_program_and_removes_the_mark() {
        for favorite in [true, false] {
            let (tracker, server) = answering(204, "");
            assert_eq!(tracker.set_favorite("7d0f", favorite), Ok(()));

            let request = server.join().unwrap();
            assert_authorized(&request, "put /api/device/programs/favorite");
            assert!(request.head.contains("\r\ncontent-type: application/json\r\n"));
            assert_eq!(request.body, json!({ "id": "7d0f", "favorite": favorite }));
        }
    }

    #[test]
    fn marks_a_message_as_read() {
        let (tracker, server) = answering(204, "");
        assert_eq!(tracker.mark_read("7d0f"), Ok(()));

        let request = server.join().unwrap();
        assert_authorized(&request, "put /api/device/messages/read");
        assert_eq!(request.body, json!({ "id": "7d0f" }));
    }

    #[test]
    fn no_connection() {
        // Free again once the listener is dropped, so nobody answers.
        let tracker = tracker(listener().1);
        assert_eq!(tracker.programs(), Err(Problem::NoConnection));
        assert_eq!(tracker.save(&program()), Err(Problem::NoConnection));
        assert_eq!(tracker.set_favorite("7d0f", true), Err(Problem::NoConnection));
    }

    #[test]
    fn token_not_accepted() {
        for problem in problems(401, r#"{"error":"Unauthorized"}"#) {
            assert_eq!(problem, Problem::TokenNotAccepted);
        }
    }

    #[test]
    fn refused_with_the_reason() {
        for (status, body, reason) in [
            (400, r#"{"error":"The listing is empty"}"#, "The listing is empty"),
            (413, "", "status 413"),
        ] {
            for problem in problems(status, body) {
                assert_eq!(problem, Problem::Refused(reason.into()));
            }
        }
    }

    #[test]
    fn unexpected_status() {
        // A redirect, for example to a sign-in page, is not followed.
        for status in [302, 404, 503] {
            for problem in problems(status, "") {
                assert_eq!(problem, Problem::Unexpected(status));
            }
        }
    }

    #[test]
    fn a_list_that_makes_no_sense() {
        for body in ["<html>", r#"[{"id":"7d0f"}]"#] {
            let (tracker, _server) = answering(200, body);
            assert_eq!(tracker.programs(), Err(Problem::Unexpected(200)));
        }
    }

    #[test]
    fn not_set_up() {
        let tracker = Tracker::new(|| Err("~/.env fehlt".into()));
        assert_eq!(tracker.programs(), Err(Problem::NotSetUp("~/.env fehlt".into())));
    }

    #[test]
    fn never_sends_the_token_over_plain_http() {
        let (listener, origin) = listener();
        listener.set_nonblocking(true).unwrap();
        let server = move || Ok(Server { origin: origin.clone(), token: "secret".into() });
        let tracker = Tracker::new(server);
        assert_eq!(tracker.programs(), Err(Problem::NoConnection));
        assert_eq!(tracker.save(&program()), Err(Problem::NoConnection));
        assert_eq!(tracker.set_favorite("7d0f", true), Err(Problem::NoConnection));
        assert!(listener.accept().is_err());
    }
}
