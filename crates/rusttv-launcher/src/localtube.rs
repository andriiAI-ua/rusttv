//! LocalTube TV's settings (LOCALTUBE_TV.md), in the launcher's files
//! directory: the rules of its profiles, changed on the settings page in a
//! browser, and whether the kids' session is in use. The app gets them from
//! the launcher (`SettingsProvider.kt`) and sends the list of its profiles,
//! which the provider keeps in a third file: change both together.

use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::path::Path;

use rusttv_remote::settings::{TUBE_NO_ACCOUNT, TubeMode, TubeRules};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::screensaver::write_atomic;

/// The rules, as the app reads them.
const FILE: &str = "localtube.json";
/// What the app said about its profiles last.
const REPORT: &str = "localtube-profiles.json";
/// This file is there while the kids' session is in use.
const KIDS: &str = "localtube-kids";
/// The app's package.
pub(crate) const PACKAGE: &str = "lan.localtube.tv";

/// Whose session shows each account's profile (absent: the adult's), and
/// the rules by the profile's id.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Settings {
    #[serde(default)]
    pub modes: BTreeMap<String, TubeMode>,
    #[serde(default)]
    pub profiles: BTreeMap<String, TubeRules>,
}

/// The file before [`Settings::modes`]: the kids had one profile.
#[derive(Deserialize)]
struct OneKidsProfile {
    kids: String,
}

impl Settings {
    /// The stored settings; the defaults (no rules) without a readable file.
    fn load(dir: &Path) -> Self {
        let Some(value) = read::<serde_json::Value>(&dir.join(FILE)) else {
            return Self::default();
        };
        let earlier = OneKidsProfile::deserialize(&value).ok();
        let new = value.get("modes").is_some();
        let mut settings: Self = serde_json::from_value(value)
            .inspect_err(|error| log::warn!("ignoring {FILE}: {error}"))
            .unwrap_or_default();
        // The app reads an earlier file in the same way (ProfileModes.java).
        if let Some(earlier) = earlier.filter(|old| !new && old.kids != TUBE_NO_ACCOUNT) {
            settings.modes.insert(earlier.kids, TubeMode::Kids);
        }
        settings
    }

    /// Writes the settings for the app.
    pub(crate) fn save(&self, dir: &Path) -> io::Result<()> {
        let text = serde_json::to_vec(self).map_err(io::Error::other)?;
        write_atomic(&dir.join(FILE), &text)
    }
}

/// A profile of the app: an account that is signed in there.
#[derive(Serialize, Deserialize)]
struct Profile {
    id: String,
    name: String,
    /// Tells apart two accounts with one name.
    #[serde(default)]
    detail: String,
    /// The app shows this profile now.
    #[serde(default)]
    selected: bool,
}

/// A YouTube channel that the app found.
#[derive(Serialize, Deserialize)]
struct Channel {
    id: String,
    name: String,
}

/// What the app says about itself. It is another app: only these fields
/// go to the page.
#[derive(Serialize, Deserialize)]
struct Report {
    /// 2: the app knows [`Settings::modes`].
    #[serde(default)]
    version: u32,
    #[serde(default)]
    app: String,
    #[serde(default)]
    profiles: Vec<Profile>,
    /// The channels of the rules; null: YouTube has no such channel.
    #[serde(default)]
    channels: BTreeMap<String, Option<Channel>>,
}

fn read<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    let text = std::fs::read(path).ok()?;
    serde_json::from_slice(&text)
        .inspect_err(|error| log::warn!("ignoring {}: {error}", path.display()))
        .ok()
}

/// The settings and the app's last report (null before the first one), for
/// the page.
pub(crate) fn for_page(dir: &Path) -> serde_json::Value {
    let report: Option<Report> = read(&dir.join(REPORT));
    json!({ "settings": Settings::load(dir), "report": report })
}

/// Records whether the kids' session is in use, for the app. Returns
/// whether that changed.
pub(crate) fn set_kids(dir: &Path, kids: bool) -> io::Result<bool> {
    let path = dir.join(KIDS);
    if path.exists() == kids {
        return Ok(false);
    }
    if kids {
        write_atomic(&path, b"")?;
    } else {
        match std::fs::remove_file(&path) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(true)
}
