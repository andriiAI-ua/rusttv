//! The photo screensaver's settings (SCREENSAVER.md § 3): `screensaver.json`
//! in the launcher's files directory. The settings page in a browser changes
//! them; the dream (`PhotoDream.kt`) reads them each time it starts. The
//! fields and their defaults are the dream's (`DreamConfig` in
//! `DreamPhotos.kt`): change both together.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;

/// The settings file's name in the launcher's files directory.
pub(crate) const FILE: &str = "screensaver.json";
/// The dream ignores a larger file; so does the launcher.
const MAX_FILE: u64 = 64 * 1024;

/// How the next photo comes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Animation {
    /// A fade only.
    #[default]
    Fade,
    /// A fade, then a slow pan and zoom while the photo shows.
    PanZoom,
}

/// What the screensaver shows and where it gets the photos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub interval_s: u32,
    pub animation: Animation,
    pub ambient: bool,
    pub lists: Vec<String>,
    pub clock: bool,
    pub date: bool,
    /// None writes no `weather` key: the dream reads a JSON `null` as text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weather: Option<Weather>,
    /// Without `weather`, the weather from meteo.gov.ua (§ 3a).
    pub meteo: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            interval_s: 20,
            animation: Animation::Fade,
            ambient: true,
            lists: Vec::new(),
            clock: true,
            date: true,
            weather: None,
            meteo: true,
        }
    }
}

/// Home Assistant's address, its token and the entities to show.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Weather {
    pub url: String,
    pub token: String,
    pub weather: String,
    /// None writes no `temperature` key, for the same reason as above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<String>,
}

/// Never shows the token, so a log line can't hold it.
impl std::fmt::Debug for Weather {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Weather")
            .field("url", &self.url)
            .field("token", &"<hidden>")
            .field("weather", &self.weather)
            .field("temperature", &self.temperature)
            .finish()
    }
}

impl Settings {
    /// Reads `screensaver.json` in `dir`; the defaults when it is missing,
    /// too large or not valid.
    pub(crate) fn load(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let text = match fs::metadata(&path) {
            Ok(meta) if meta.len() <= MAX_FILE => fs::read_to_string(&path),
            Ok(_) => {
                log::warn!("ignoring {}: larger than {MAX_FILE} bytes", path.display());
                return Self::default();
            }
            Err(error) => Err(error),
        };
        match text {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|error| {
                log::warn!("ignoring {}: {error}", path.display());
                Self::default()
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                log::warn!("reading {} failed: {error}", path.display());
                Self::default()
            }
        }
    }

    /// Writes `screensaver.json` in `dir` atomically: the dream never reads
    /// half a file.
    pub(crate) fn save(&self, dir: &Path) -> io::Result<()> {
        let text = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        write_atomic(&dir.join(FILE), &text)
    }

    /// The settings for the page: everything but the token, and whether
    /// there is one.
    pub(crate) fn for_page(&self) -> serde_json::Value {
        json!({
            "interval_s": self.interval_s,
            "pan_zoom": self.animation == Animation::PanZoom,
            "ambient": self.ambient,
            "lists": self.lists,
            "clock": self.clock,
            "date": self.date,
            "meteo": self.meteo,
            "weather": self.weather.as_ref().map(|weather| json!({
                "url": weather.url,
                "token": true,
                "weather": weather.weather,
                "temperature": weather.temperature,
            })),
        })
    }
}

/// Writes `path` through a `.tmp` file and a rename: a reader never gets
/// half a file.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let mut file = fs::File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&temporary, path)
}

/// RustTV's photo screensaver in `secure screensaver_components`
/// (`RUSTTV_DREAM` in rusttv-core).
pub(crate) const DREAM: &str = "ai.rusttv.launcher/.PhotoDream";

/// The same service with its class name in full.
const DREAM_LONG: &str = "ai.rusttv.launcher/ai.rusttv.launcher.PhotoDream";

/// The TV's screensaver before RustTV's, kept to put it back
/// (SCREENSAVER.md § 4a).
const BEFORE_FILE: &str = "screensaver-before.json";

/// The longest screensaver list, as in rusttv-core and `SecureSettings.kt`.
const MAX_COMPONENTS: usize = 1024;

/// Whether `components` is RustTV's photo screensaver alone.
pub(crate) fn is_ours(components: Option<&str>) -> bool {
    matches!(components, Some(DREAM | DREAM_LONG))
}

/// Whether `text` is a screensaver list that RustTV can write back: one or
/// more `package/class`, joined by `,`. The same rule as `DreamComponents`
/// in rusttv-core (the launcher doesn't depend on it) and `DREAM_LIST` in
/// `SecureSettings.kt`.
pub(crate) fn valid_components(text: &str) -> bool {
    fn segment(text: &str, first: fn(char) -> bool) -> bool {
        let mut chars = text.chars();
        chars.next().is_some_and(first) && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    }
    let component = |part: &str| {
        let Some((package, class)) = part.split_once('/') else {
            return false;
        };
        let class = class.strip_prefix('.').unwrap_or(class);
        package.contains('.')
            && package
                .split('.')
                .all(|name| segment(name, |c| c.is_ascii_alphabetic()))
            && class
                .split('.')
                .all(|name| segment(name, |c| c.is_ascii_alphabetic() || c == '_'))
    };
    !text.is_empty() && text.len() <= MAX_COMPONENTS && text.split(',').all(component)
}

/// The record in [`BEFORE_FILE`].
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Before {
    /// `None`: the setting was unset.
    components: Option<String>,
}

/// Records the TV's screensaver before RustTV's (`None`: unset).
pub(crate) fn record_before(dir: &Path, components: Option<&str>) -> io::Result<()> {
    let before = Before {
        components: components.map(str::to_owned),
    };
    let text = serde_json::to_vec(&before).map_err(io::Error::other)?;
    write_atomic(&dir.join(BEFORE_FILE), &text)
}

/// The recorded screensaver before RustTV's: `None` without a valid
/// record, `Some(None)` when the setting was unset.
pub(crate) fn before(dir: &Path) -> Option<Option<String>> {
    let text = fs::read(dir.join(BEFORE_FILE)).ok()?;
    let before: Before = serde_json::from_slice(&text).ok()?;
    match before.components {
        Some(components) if !valid_components(&components) => None,
        components => Some(components),
    }
}

/// Drops the record: the screensaver before is back.
pub(crate) fn forget_before(dir: &Path) {
    let _ = fs::remove_file(dir.join(BEFORE_FILE));
}

/// The idle time before RustTV changed it, kept to put it back
/// (SCREENSAVER.md § 4b). A file of its own: an older launcher ignores a
/// `screensaver-before.json` with a field that it doesn't know.
const TIME_FILE: &str = "screensaver-time-before.json";

/// The record in [`TIME_FILE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TimeBefore {
    /// The TV's time before RustTV's first change.
    before_ms: u32,
    /// The time RustTV set last.
    set_ms: u32,
}

/// The record, while the TV still has the time that RustTV set (`now`).
fn time_record(dir: &Path, now: u32) -> Option<TimeBefore> {
    let text = fs::read(dir.join(TIME_FILE)).ok()?;
    let record: TimeBefore = serde_json::from_slice(&text).ok()?;
    (record.set_ms == now).then_some(record)
}

/// Records the time that the TV has (`now`) before RustTV sets `next`. A
/// second change keeps the first record: it is the TV's own time.
pub(crate) fn record_time(dir: &Path, now: u32, next: u32) -> io::Result<()> {
    let record = TimeBefore {
        before_ms: time_record(dir, now).map_or(now, |record| record.before_ms),
        set_ms: next,
    };
    let text = serde_json::to_vec(&record).map_err(io::Error::other)?;
    write_atomic(&dir.join(TIME_FILE), &text)
}

/// The TV's own time to put back: `None` without a record, or when the time
/// changed since (in the TV's settings, or by another app).
pub(crate) fn time_before(dir: &Path, now: u32) -> Option<u32> {
    time_record(dir, now).map(|record| record.before_ms)
}

/// Drops the record: the TV's own time is back.
pub(crate) fn forget_time(dir: &Path) {
    let _ = fs::remove_file(dir.join(TIME_FILE));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rusttv-screensaver-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn with_weather() -> Settings {
        Settings {
            interval_s: 30,
            animation: Animation::PanZoom,
            lists: vec!["http://nas.example.lan/photos/list.json".to_owned()],
            weather: Some(Weather {
                url: "http://homeassistant.example.lan:8123".to_owned(),
                token: "secret.token".to_owned(),
                weather: "weather.home".to_owned(),
                temperature: None,
            }),
            ..Settings::default()
        }
    }

    #[test]
    fn the_file_has_the_dreams_fields() {
        let dir = temp_dir("fields");
        with_weather().save(&dir).unwrap();
        let file: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(
            file,
            json!({
                "interval_s": 30,
                "animation": "pan_zoom",
                "ambient": true,
                "lists": ["http://nas.example.lan/photos/list.json"],
                "clock": true,
                "date": true,
                "weather": {
                    "url": "http://homeassistant.example.lan:8123",
                    "token": "secret.token",
                    "weather": "weather.home",
                },
                "meteo": true,
            }),
            "no null anywhere: the dream would read \"null\" as an entity"
        );
        assert_eq!(Settings::load(&dir), with_weather());
        Settings::default().save(&dir).unwrap();
        let text = fs::read_to_string(dir.join(FILE)).unwrap();
        assert!(!text.contains("weather") && text.contains(r#""animation": "fade""#));
        assert!(!dir.join("screensaver.json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_or_bad_file_gives_the_defaults() {
        let dir = temp_dir("bad");
        assert_eq!(Settings::load(&dir), Settings::default());
        fs::write(dir.join(FILE), "{not json").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        fs::write(dir.join(FILE), r#"{"interval_s":45,"later":1}"#).unwrap();
        let partial = Settings::load(&dir);
        assert_eq!(partial.interval_s, 45, "a missing field takes its default");
        assert!(partial.ambient && partial.clock);
        fs::write(dir.join(FILE), vec![b' '; 70 * 1024]).unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_page_and_the_log_never_get_the_token() {
        let settings = with_weather();
        let page = settings.for_page().to_string();
        assert!(!page.contains("secret.token"), "{page}");
        assert!(page.contains(r#""token":true"#) && page.contains(r#""pan_zoom":true"#));
        assert!(!format!("{settings:?}").contains("secret.token"));
        assert!(
            Settings::default()
                .for_page()
                .to_string()
                .contains(r#""weather":null"#)
        );
    }

    /// The same cases as `DreamComponents` in rusttv-core.
    #[test]
    fn screensaver_lists_follow_the_cli_rule() {
        for good in [
            DREAM,
            DREAM_LONG,
            "com.google.android.apps.tv.dreamx/.service.Backdrop",
            "a.b/.One,c.d/e.f.Two",
            "a.b/_Inner",
        ] {
            assert!(valid_components(good), "{good:?}");
        }
        let long = format!("a.b/.{}", "C".repeat(MAX_COMPONENTS));
        for bad in [
            "",
            ",",
            "a.b/.One,",
            "a.b/.One, c.d/.Two",
            "a.b/.Outer$Inner",
            "a.b/.One;reboot",
            "a.b/.One\nreboot",
            "$(reboot)",
            "null",
            "ab/.One",
            "a.b/",
            "a.b/c/d",
            long.as_str(),
        ] {
            assert!(!valid_components(bad), "{bad:?}");
        }
        assert!(is_ours(Some(DREAM)) && is_ours(Some(DREAM_LONG)));
        assert!(!is_ours(None) && !is_ours(Some("a.b/.One,ai.rusttv.launcher/.PhotoDream")));
    }

    #[test]
    fn the_first_time_is_recorded_until_someone_else_changes_it() {
        let dir = temp_dir("time");
        assert_eq!(time_before(&dir, 300_000), None, "no record");
        record_time(&dir, 300_000, 60_000).unwrap();
        assert_eq!(time_before(&dir, 60_000), Some(300_000));
        record_time(&dir, 60_000, 90_000).unwrap();
        assert_eq!(time_before(&dir, 90_000), Some(300_000), "the TV's own");
        assert_eq!(time_before(&dir, 600_000), None, "changed since");
        record_time(&dir, 600_000, 60_000).unwrap();
        assert_eq!(time_before(&dir, 60_000), Some(600_000), "the new one");
        fs::write(dir.join(TIME_FILE), r#"{"before_ms":-1,"set_ms":60000}"#).unwrap();
        assert_eq!(time_before(&dir, 60_000), None, "not a time");
        forget_time(&dir);
        assert!(!dir.join(TIME_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_screensaver_before_is_recorded_until_it_is_back() {
        let dir = temp_dir("before");
        assert_eq!(before(&dir), None, "no record");
        record_before(&dir, None).unwrap();
        assert_eq!(before(&dir), Some(None), "unset");
        record_before(&dir, Some("a.b/.One")).unwrap();
        assert_eq!(before(&dir), Some(Some("a.b/.One".to_owned())));
        fs::write(dir.join(BEFORE_FILE), r#"{"components":"a.b/.One;reboot"}"#).unwrap();
        assert_eq!(before(&dir), None, "a value that breaks the rule");
        forget_before(&dir);
        assert!(!dir.join(BEFORE_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
