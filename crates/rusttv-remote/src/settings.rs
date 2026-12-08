//! The settings page in a browser (PROFILES.md § 8): its requests and the
//! launcher's answers. The listener checks each request (size, origin,
//! session) and hands it to the launcher, which owns every setting and the
//! adult PIN; it keeps only the sessions.

use std::sync::mpsc::Sender;

use serde::Deserialize;

use crate::RemoteError;

/// The page, served at `/settings`: its `<!--settings.js-->` marker becomes
/// an inline script allowed by its hash.
pub const PAGE: &str = include_str!("../page/settings.html");
/// The page's logic.
pub const SCRIPT: &str = include_str!("../page/settings.js");
/// The largest request body (a certificate chain fits).
pub const MAX_BODY: usize = 24 * 1024;
/// A session ends after this long without a request, in seconds.
pub const SESSION_IDLE: u64 = 15 * 60;
/// Sessions at once; a new one replaces the oldest.
pub const MAX_SESSIONS: usize = 4;
/// The session cookie's name.
pub const COOKIE: &str = "rusttv_settings";
/// The header every request must carry: a page on another site can't add
/// it without the browser asking first (CORS), and the listener never says
/// yes.
pub const HEADER: &str = "X-RustTV";

/// What the page asks for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Sign in with the adult PIN.
    Login { pin: String },
    /// Sign out (the listener answers it itself).
    Logout {},
    /// The settings now.
    State {},
    /// The kids' profile: on or off, when to ask, its apps and the limits
    /// of each day of the week, Monday first (none: keep them).
    Kids {
        on: bool,
        every_return: bool,
        apps: Vec<String>,
        #[serde(default)]
        days: Option<[DayLimits; 7]>,
    },
    /// The TV's name on the network (`<name>.local`, `<name>.lan`).
    Name { name: String },
    /// A new key and certificate signing request for `<name>.lan`.
    Csr {},
    /// The signed certificate (PEM) for the last request's key.
    Certificate { pem: String },
}

/// The kids' limits on one day of the week.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DayLimits {
    /// The daily limit in minutes; 0 is no limit.
    #[serde(default)]
    pub minutes: u32,
    /// The allowed hours, `[from, until]` in minutes after midnight; none
    /// is any time.
    #[serde(default)]
    pub hours: Option<[u16; 2]>,
}

impl DayLimits {
    /// Whether the limit and the hours fit in a day.
    fn valid(self) -> bool {
        // A day has 24 * 60 minutes.
        let day = 24 * 60;
        self.minutes <= u32::from(day)
            && self
                .hours
                .is_none_or(|[from, until]| from < day && until < day && from != until)
    }
}

impl Request {
    /// Parses and checks a request body.
    pub fn parse(body: &[u8]) -> Result<Self, RemoteError> {
        if body.len() > MAX_BODY {
            return Err(RemoteError::TooLong("settings request"));
        }
        let request: Self = serde_json::from_slice(body)
            .map_err(|error| RemoteError::Invalid(format!("settings: {error}")))?;
        let plain =
            |text: &str, max: usize| text.len() <= max && !text.chars().any(char::is_control);
        let fine = match &request {
            Self::Login { pin } => pin.len() == 4 && pin.bytes().all(|b| b.is_ascii_digit()),
            Self::Kids { apps, days, .. } => {
                apps.len() <= 512
                    && apps.iter().all(|id| plain(id, 255))
                    && days.is_none_or(|days| days.iter().all(|day| day.valid()))
            }
            Self::Name { name } => crate::mdns::is_host_label(name),
            Self::Certificate { pem } => pem.len() <= crate::lan::MAX_CHAIN_BYTES,
            Self::Logout {} | Self::State {} | Self::Csr {} => true,
        };
        if fine {
            Ok(request)
        } else {
            Err(RemoteError::Invalid("settings: bad field".to_owned()))
        }
    }

    /// Whether it needs a signed-in session.
    pub fn needs_session(&self) -> bool {
        !matches!(self, Self::Login { .. } | Self::Logout {})
    }
}

/// The launcher's answer: an HTTP status and a JSON body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub json: String,
}

impl Answer {
    /// 200 with this JSON.
    pub fn ok(json: String) -> Self {
        Self { status: 200, json }
    }

    /// An error the page names by `code`.
    pub fn refused(status: u16, code: &str) -> Self {
        Self {
            status,
            json: serde_json::json!({ "error": code }).to_string(),
        }
    }
}

/// Where the launcher sends its answer to one request.
#[derive(Clone)]
pub struct Reply(pub(crate) Sender<Answer>);

impl Reply {
    /// A reply and where its answer arrives (the listener's side; tests).
    pub fn channel() -> (Self, std::sync::mpsc::Receiver<Answer>) {
        let (sender, answers) = std::sync::mpsc::channel();
        (Self(sender), answers)
    }

    /// Answers the request; a listener that stopped waiting drops it.
    pub fn send(&self, answer: Answer) {
        let _ = self.0.send(answer);
    }
}

impl std::fmt::Debug for Reply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reply(..)")
    }
}

/// Replies aren't compared: two events are equal when their requests are.
impl PartialEq for Reply {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for Reply {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_checked() {
        assert_eq!(
            Request::parse(br#"{"op":"login","pin":"0420"}"#).unwrap(),
            Request::Login {
                pin: "0420".to_owned()
            }
        );
        for bad in [
            br#"{"op":"login","pin":"42"}"#.as_slice(),
            br#"{"op":"login","pin":"abcd"}"#,
            br#"{"op":"name","name":"Bad Name"}"#,
            br#"{"op":"state","extra":1}"#,
            br#"{"op":"format_tv"}"#,
            br#"{"op":"kids","on":true,"every_return":true,"apps":["a\nb"]}"#,
            br#"{"op":"kids","on":true,"every_return":true,"apps":[],"minutes":90}"#,
            br#"{"op":"kids","on":true,"every_return":true,"apps":[],"days":[{},{},{},{},{},{}]}"#,
            br#"{"op":"kids","on":true,"every_return":true,"apps":[],"days":[{"minutes":1441},{},{},{},{},{},{}]}"#,
            br#"{"op":"kids","on":true,"every_return":true,"apps":[],"days":[{},{"hours":[480,480]},{},{},{},{},{}]}"#,
            br#"{"op":"kids","on":true,"every_return":true,"apps":[],"days":[{},{},{"hours":[480,1440]},{},{},{},{}]}"#,
            br#"{"op":"kids","on":true,"every_return":true,"apps":[],"days":[{"limit":5},{},{},{},{},{},{}]}"#,
        ] {
            assert!(
                Request::parse(bad).is_err(),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        assert!(
            !Request::parse(br#"{"op":"logout"}"#)
                .unwrap()
                .needs_session()
        );
        assert!(Request::parse(br#"{"op":"csr"}"#).unwrap().needs_session());
        assert_eq!(
            Request::parse(br#"{"op":"kids","on":true,"every_return":false,"apps":[]}"#).unwrap(),
            Request::Kids {
                on: true,
                every_return: false,
                apps: Vec::new(),
                days: None
            },
            "a page without the days: they stay as they are"
        );
        let mut days = [DayLimits::default(); 7];
        days[0].minutes = 90;
        days[6].hours = Some([1200, 420]);
        assert_eq!(
            Request::parse(
                br#"{"op":"kids","on":true,"every_return":true,"apps":[],"days":[{"minutes":90},{},{},{},{},{},{"minutes":0,"hours":[1200,420]}]}"#
            )
            .unwrap(),
            Request::Kids {
                on: true,
                every_return: true,
                apps: Vec::new(),
                days: Some(days)
            },
            "Monday first; hours past midnight"
        );
        assert!(Request::parse(&vec![b' '; MAX_BODY + 1]).is_err());
    }
}
