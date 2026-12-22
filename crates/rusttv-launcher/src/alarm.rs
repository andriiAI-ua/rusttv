//! Where the air alarm comes from (ALARM.md): `alarm.json` in the
//! launcher's files directory. The settings page in a browser changes it;
//! `AlarmSource` in Alarm.kt reads it, for the rocket over other apps and
//! for the dashboard app: change both together.

use std::io;
use std::path::Path;

use rusttv_remote::settings::AlarmSettings;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::screensaver::write_atomic;

const FILE: &str = "alarm.json";

/// The source with its secret. No `Debug`: a log line can't hold it.
#[derive(Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub(crate) enum Source {
    Gotify { url: String, token: String },
    Direct { key: String, region: u32 },
}

impl Source {
    /// The stored source; `None` without one.
    pub(crate) fn load(dir: &Path) -> Option<Self> {
        let text = std::fs::read(dir.join(FILE)).ok()?;
        serde_json::from_slice(&text)
            .inspect_err(|error| log::warn!("ignoring {FILE}: {error}"))
            .ok()
    }

    /// What the page asks for, with the secret the TV has when the page
    /// sends none; `None`: the TV has none for this source. A Gotify token
    /// stays with the address it was entered for.
    pub(crate) fn asked(asked: AlarmSettings, old: Option<Self>) -> Option<Self> {
        match asked {
            AlarmSettings::Gotify { url, token } => {
                let url = url.trim_end_matches('/').to_owned();
                let token = token.or_else(|| match old {
                    Some(Self::Gotify { url: of, token }) if of == url => Some(token),
                    _ => None,
                })?;
                Some(Self::Gotify { url, token })
            }
            AlarmSettings::Direct { key, region } => {
                let old = match old {
                    Some(Self::Direct { key, .. }) => Some(key),
                    _ => None,
                };
                let key = key.or(old)?;
                Some(Self::Direct { key, region })
            }
        }
    }

    pub(crate) fn save(&self, dir: &Path) -> io::Result<()> {
        let text = serde_json::to_vec(self).map_err(io::Error::other)?;
        write_atomic(&dir.join(FILE), &text)
    }

    /// Off: the secret goes with the file.
    pub(crate) fn remove(dir: &Path) -> io::Result<()> {
        match std::fs::remove_file(dir.join(FILE)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// The settings for the page, without the secret.
    pub(crate) fn for_page(&self) -> serde_json::Value {
        match self {
            Self::Gotify { url, .. } => json!({ "from": "gotify", "url": url }),
            Self::Direct { region, .. } => json!({ "from": "direct", "region": region }),
        }
    }
}
