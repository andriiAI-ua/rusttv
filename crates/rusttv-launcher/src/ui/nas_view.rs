//! The exchange with the settings page's copy on the NAS (NAS_PAGE.md § 2): the
//! TV sends its settings and takes the changes that an adult made there while
//! the TV was off. Each change goes the way of a request from the TV's own
//! page, with the same checks.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusttv_remote::hex;
use rusttv_remote::settings::{Answer, LATER, NasToken, Request};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::Controller;
use crate::nas::{self, Link, Outcome};
use crate::platform::NasRequest;

/// The most requests to the service for one reason: the state, the page and
/// the results need three. A service that never has enough stops here.
const MAX_ROUNDS: u8 = 6;

/// A request to the service on its way.
#[derive(Debug, Clone, Copy)]
struct Sent {
    /// How many of [`Exchange::outcomes`] it has.
    outcomes: usize,
    /// It has the page itself.
    page: bool,
}

/// The exchange with the service.
#[derive(Debug, Default)]
pub(super) struct Exchange {
    sent: Option<Sent>,
    /// Something changed after that request.
    again: bool,
    rounds: u8,
    /// How the changes ended; each stays until the service knows.
    outcomes: Vec<Outcome>,
    /// When the last request ended (Unix, ms), and its error, for the page.
    last: Option<(u64, &'static str)>,
}

impl Controller {
    /// The settings changed, or the service asked: the TV sends its settings
    /// and takes what waits for it. Nothing without a copy.
    pub(super) fn nas_exchange(&mut self) {
        self.nas.rounds = 0;
        self.nas_send(false);
    }

    fn nas_send(&mut self, page: bool) {
        if !self.gate.web() {
            return;
        }
        if self.nas.sent.is_some() {
            self.nas.again = true;
            return;
        }
        let Some(files) = self.files() else { return };
        let (Some(link), Some(pin)) = (Link::load(&files), &self.gate.settings().pin) else {
            return;
        };
        if self.nas.rounds >= MAX_ROUNDS {
            log::warn!("the exchange with the NAS doesn't end; it goes on later");
            return;
        }
        let pin = pin.for_nas();
        let Ok(state) = serde_json::from_str::<Value>(&self.web_state(&files)) else {
            return;
        };
        let html = rusttv_remote::settings_html();
        let sha256 = hex::encode(&Sha256::digest(html.as_bytes()));
        let body = json!({
            "v": 1,
            "state": state,
            "later": LATER,
            "pin": pin,
            "page": { "sha256": sha256, "html": if page { &*html } else { "" } },
            "results": self.nas.outcomes,
        });
        self.nas.again = false;
        self.nas.rounds += 1;
        let sent = Sent {
            outcomes: self.nas.outcomes.len(),
            page,
        };
        if self.nas_post(&link, "/tv/exchange", &body) {
            self.nas.sent = Some(sent);
        }
    }

    fn nas_post(&mut self, link: &Link, path: &str, body: &Value) -> bool {
        self.platform.ask_nas(&NasRequest {
            url: format!("{}{path}", link.url),
            token: link.token.clone(),
            ca: link.ca.clone(),
            body: body.to_string(),
        })
    }

    /// The service answered: the HTTP status and the body on the lines after
    /// it, or `tls` or `connect` and what went wrong.
    pub(super) fn nas_answered(&mut self, result: &str) {
        // Without a request: the answer to the one that ended the copy.
        let Some(sent) = self.nas.sent.take() else {
            return;
        };
        let (status, body) = result.split_once('\n').unwrap_or((result, ""));
        let answer = match status {
            "200" => serde_json::from_str::<nas::Answer>(body).map_err(|_| "nas_answer"),
            "403" => Err("nas_unknown"),
            "tls" => Err("nas_tls"),
            "connect" => Err("nas_connect"),
            _ => Err("nas_answer"),
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| {
                u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
            });
        self.nas.last = Some((now, answer.as_ref().err().copied().unwrap_or_default()));
        let answer = match answer {
            Ok(answer) => answer,
            Err(code) => {
                // The service asks again when it can be reached.
                let words = if status == "200" { "" } else { body };
                log::warn!("the exchange with the NAS failed: {code} {words}");
                return;
            }
        };
        self.nas.outcomes.drain(..sent.outcomes);
        for change in answer.changes {
            if self.nas.outcomes.iter().any(|known| known.id == change.id) {
                continue;
            }
            let error = self.nas_change(&change.request);
            log::info!(
                "a change from the NAS: {} {}",
                change.request["op"],
                error.as_deref().unwrap_or("done")
            );
            self.nas.outcomes.push(Outcome {
                id: change.id,
                error,
            });
        }
        if answer.page && !sent.page {
            self.nas_send(true);
        } else if self.nas.again || !self.nas.outcomes.is_empty() {
            self.nas_send(false);
        }
    }

    /// One change made on the NAS; returns the error's code.
    fn nas_change(&mut self, request: &Value) -> Option<String> {
        // The same checks as for the TV's own page, and only what can wait:
        // the NAS never signs in, tests or takes a secret.
        let request = Request::parse(request.to_string().as_bytes())
            .ok()
            .filter(Request::can_wait);
        let Some(request) = request else {
            return Some("bad_request".to_owned());
        };
        let answer = self.web_answer(request);
        (answer.status != 200).then(|| {
            serde_json::from_str::<Value>(&answer.json)
                .ok()
                .and_then(|json| Some(json["error"].as_str()?.to_owned()))
                .unwrap_or_else(|| "storage".to_owned())
        })
    }

    /// The service signed in with the PIN and gives its address.
    pub(super) fn nas_link(&mut self, files: &Path, link: &Link) -> Answer {
        self.nas = Exchange::default();
        match link.save(files) {
            Ok(()) => Answer::ok("{}".to_owned()),
            Err(error) => {
                log::warn!("saving the address on the NAS failed: {error}");
                Answer::refused(500, "storage")
            }
        }
    }

    /// The service asks for an exchange, which starts after the answer.
    pub(super) fn nas_ring(files: &Path, token: &NasToken) -> Answer {
        match Link::load(files) {
            // A guess of 256 random bits: the time of the comparison tells
            // nothing useful.
            Some(link) if link.token == token.0 => Answer::ok("{}".to_owned()),
            _ => Answer::refused(403, "nas_unknown"),
        }
    }

    /// No copy any more: the TV forgets the service, and the service deletes
    /// what it has.
    pub(super) fn nas_off(&mut self, files: &Path) -> Answer {
        let link = Link::load(files);
        if let Err(error) = Link::remove(files) {
            log::warn!("removing the address on the NAS failed: {error}");
            return Answer::refused(500, "storage");
        }
        self.nas = Exchange::default();
        if let Some(link) = link {
            self.nas_post(&link, "/tv/forget", &json!({}));
        }
        Answer::ok("{}".to_owned())
    }

    /// The copy for the page: its address, and the last exchange; null
    /// without a copy.
    pub(super) fn web_nas_state(&self, files: &Path) -> Value {
        let Some(link) = Link::load(files) else {
            return Value::Null;
        };
        json!({
            "url": link.url,
            "at": self.nas.last.map(|(at, _)| at),
            "error": self.nas.last.map_or("", |(_, error)| error),
        })
    }
}
