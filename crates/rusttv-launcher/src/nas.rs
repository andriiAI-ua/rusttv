//! The settings page's copy on the NAS (NAS_PAGE.md): where the service is, and
//! what it answers to an exchange. The service itself gives its address after
//! it signed in with the adult PIN (`nas.toml` in the launcher's files
//! directory).

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::profile::write_atomic;

/// The file's name; there is no file while there is no copy.
const FILE: &str = "nas.toml";

/// The service that keeps the copy.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Link {
    /// `https://<host>[:port]`.
    pub url: String,
    /// What the TV and the service show to each other.
    pub token: String,
    /// The certificate authority that signed the service's certificate, PEM.
    /// The TV trusts it for this address only.
    pub ca: String,
}

/// Never shows the token, so a log line can't hold it.
impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

impl Link {
    /// Reads `nas.toml` in `dir`; `None` without a copy.
    pub(crate) fn load(dir: &Path) -> Option<Self> {
        let text = match fs::read_to_string(dir.join(FILE)) {
            Ok(text) => text,
            Err(error) => {
                if error.kind() != ErrorKind::NotFound {
                    log::warn!("reading {FILE} failed: {error}");
                }
                return None;
            }
        };
        toml::from_str(&text)
            .map_err(|error| log::warn!("{FILE} is damaged: {}", error.message()))
            .ok()
    }

    /// Writes `nas.toml` in `dir` atomically.
    pub(crate) fn save(&self, dir: &Path) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        write_atomic(&dir.join(FILE), text.as_bytes())
    }

    /// Ends the copy: the file goes, and the token with it.
    pub(crate) fn remove(dir: &Path) -> io::Result<()> {
        match fs::remove_file(dir.join(FILE)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// The service's answer to an exchange.
#[derive(Debug, Deserialize)]
pub(crate) struct Answer {
    /// The changes made while the TV was off, oldest first.
    pub changes: Vec<Change>,
    /// The service doesn't have this version of the page.
    pub page: bool,
}

/// One change: a request as the settings page sends it.
#[derive(Debug, Deserialize)]
pub(crate) struct Change {
    pub id: String,
    pub request: Value,
}

/// How a change ended on the TV; no error: the TV has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Outcome {
    pub id: String,
    pub error: Option<String>,
}
