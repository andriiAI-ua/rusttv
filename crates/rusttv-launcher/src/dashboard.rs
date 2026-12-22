//! The dashboard app's settings (DASHBOARD.md): `dashboard.json` in the
//! launcher's files directory. The settings page in a browser changes them;
//! the app gets them from the launcher (`SettingsProvider.kt`) and reads
//! them in `Settings.kt`: change both together.

use std::io;
use std::path::Path;

use rusttv_remote::settings::{Entities, HomeSettings};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::screensaver::write_atomic;

const FILE: &str = "dashboard.json";
/// The app's package.
pub(crate) const PACKAGE: &str = "ai.rusttv.dashboard";

/// Home Assistant's address, its token and the sensors to show. No `Debug`:
/// a log line can't hold the token.
#[derive(Serialize, Deserialize)]
pub(crate) struct Home {
    pub url: String,
    token: String,
    #[serde(default)]
    queue: String,
    #[serde(default)]
    entities: Entities,
}

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    home: Option<Home>,
}

impl Home {
    /// The stored settings; `None`: the app does without Home Assistant.
    pub(crate) fn load(dir: &Path) -> Option<Self> {
        let text = std::fs::read(dir.join(FILE)).ok()?;
        serde_json::from_slice::<Settings>(&text)
            .inspect_err(|error| log::warn!("ignoring {FILE}: {error}"))
            .ok()?
            .home
    }

    /// What the page asks for. Without a new token, `known` gives the
    /// tokens that the TV has, each with the address it was entered for;
    /// `None`: no token for this address.
    pub(crate) fn asked(asked: HomeSettings, known: Vec<(String, String)>) -> Option<Self> {
        let url = asked.url.trim_end_matches('/').to_owned();
        let token = asked.token.or_else(|| {
            known
                .into_iter()
                .find(|(of, _)| *of == url)
                .map(|(_, token)| token)
        })?;
        Some(Self {
            url,
            token,
            queue: asked.queue,
            entities: asked.entities,
        })
    }

    /// Writes the settings; `None` drops the token with them.
    pub(crate) fn save(home: Option<Self>, dir: &Path) -> io::Result<()> {
        let text = serde_json::to_vec(&Settings { home }).map_err(io::Error::other)?;
        write_atomic(&dir.join(FILE), &text)
    }

    /// The address and its token.
    pub(crate) fn token(self) -> (String, String) {
        (self.url, self.token)
    }

    /// The settings for the page, without the token.
    pub(crate) fn for_page(&self) -> serde_json::Value {
        json!({ "url": self.url, "queue": self.queue, "entities": self.entities })
    }
}
