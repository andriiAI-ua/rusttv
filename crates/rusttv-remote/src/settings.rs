//! The settings page in a browser (PROFILES.md § 8): its requests and the
//! launcher's answers. The listener checks each request (size, origin,
//! session) and hands it to the launcher, which owns every setting and the
//! adult PIN; it keeps only the sessions.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::sync::mpsc::Sender;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::RemoteError;

/// The page, served at `/settings`: its `<!--settings.js-->` marker becomes
/// an inline script allowed by its hash.
pub const PAGE: &str = include_str!("../page/settings.html");
/// The page's logic.
pub const SCRIPT: &str = include_str!("../page/settings.js");
/// The page behind a link of the kids' letter (PROFILES.md § 2c): its
/// `<!--more.js-->` marker becomes an inline script.
pub const MORE_PAGE: &str = include_str!("../page/more.html");
/// That page's logic.
pub const MORE_SCRIPT: &str = include_str!("../page/more.js");
/// The settings page's service worker ([`WORKER_PATH`]).
pub const WORKER: &str = include_str!("../page/settings-worker.js");
/// Where the listener serves [`WORKER`]; its `?nas=` is for the worker.
pub const WORKER_PATH: &str = "/settings-worker.js";
/// What the links of the kids' letter add, in minutes.
pub const MORE_MINUTES: [u32; 4] = [5, 15, 30, 60];
/// The last part of the link that refuses, in place of the minutes.
pub const MORE_REFUSE: &str = "no";
/// The code in those links: 128 random bits in hex.
pub const MORE_CODE_LEN: usize = 32;
/// The largest request body (a certificate chain fits).
pub const MAX_BODY: usize = 24 * 1024;
/// A session ends after this long without a request, in seconds.
pub const SESSION_IDLE: u64 = 15 * 60;
/// Sessions at once; a new one replaces the oldest.
pub const MAX_SESSIONS: usize = 4;
/// A lock of the kids' profile starts at most this many minutes later.
pub const MAX_LOCK_MINUTES: u32 = 60;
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
    /// The kids' profile: on or off, its apps and the limits of each day
    /// of the week, Monday first (none: keep them), how the signs before the
    /// end blink, from the first to the last (none: keep them), and whether
    /// SmartTube opens in place of YouTube there (none: keep it).
    Kids {
        on: bool,
        apps: Vec<String>,
        #[serde(default)]
        days: Option<[DayLimits; 7]>,
        #[serde(default)]
        signs: Option<[Blink; 3]>,
        #[serde(default)]
        smarttube: Option<bool>,
    },
    /// Lock the kids' profile in this many minutes (0: now).
    KidsLock { minutes: u32 },
    /// Open the locked kids' profile again.
    KidsUnlock {},
    /// The mail account that the kids' letters go out with (PROFILES.md
    /// § 2c); none: no letters.
    Mail {
        #[serde(default)]
        mail: Option<MailSettings>,
    },
    /// Sends a letter to see that it comes.
    MailTest {},
    /// A link of the kids' letter: this many more minutes, or none: the adult
    /// refuses. The listener makes it from the link's address. The settings
    /// page can't ask for it.
    #[serde(skip)]
    KidsMore { code: String, minutes: Option<u32> },
    /// The TV's name on the network (`<name>.local`, `<name>.lan`).
    Name { name: String },
    /// A new key and certificate signing request for `<name>.lan`.
    Csr {},
    /// The signed certificate (PEM) for the last request's key.
    Certificate { pem: String },
    /// The photo screensaver's settings (SCREENSAVER.md § 3): how each
    /// photo shows, what is over it and where the photos come from.
    Screensaver {
        interval_s: u32,
        pan_zoom: bool,
        ambient: bool,
        clock: bool,
        date: bool,
        lists: Vec<String>,
        /// The weather from Home Assistant; none: from meteo.gov.ua, or no
        /// weather.
        #[serde(default)]
        weather: Option<WeatherSettings>,
        /// Without Home Assistant, the weather from meteo.gov.ua.
        #[serde(default = "yes")]
        meteo: bool,
    },
    /// The city of the weather, by its station in [`CITIES`]; 0: the one
    /// nearest to the TV's internet address (SCREENSAVER.md § 3a).
    City { station: u32 },
    /// Where the air alarm comes from; none: no alarm (ALARM.md).
    Alarm {
        #[serde(default)]
        source: Option<AlarmSettings>,
    },
    /// Shows the red alarm's rocket on the TV, to see that it works.
    AlarmTest {},
    /// Home Assistant's values for the dashboard app; none: the app does
    /// without them (DASHBOARD.md).
    Dashboard {
        #[serde(default)]
        home: Option<HomeSettings>,
    },
    /// The rules of LocalTube TV's profiles, by the profile's id
    /// (LOCALTUBE_TV.md), and who gets each account's profile (absent: the
    /// adult).
    Localtube {
        modes: BTreeMap<String, TubeMode>,
        profiles: BTreeMap<String, TubeRules>,
    },
    /// Lets an app with a form read its settings, or takes that back with
    /// the settings (APPS.md). The certificate is the one the page showed:
    /// another app in its place doesn't get the permission.
    AppAccess {
        package: String,
        certificate: String,
        allow: bool,
    },
    /// The settings of such an app by their keys, which the launcher checks
    /// with the app's form. A key without a value: the form's default. A
    /// secret that isn't here stays; null drops it.
    App {
        package: String,
        values: BTreeMap<String, Value>,
        #[serde(default)]
        secrets: BTreeMap<String, Option<AppSecret>>,
    },
    /// Kodi's own profile follows RustTV's (PROFILES.md § 9): the profiles
    /// for the adult's and the kids' Home, and the adult's lock code (none:
    /// keep the one the TV has). Off drops all of it.
    Kodi {
        on: bool,
        #[serde(default)]
        adult: String,
        #[serde(default)]
        kids: String,
        #[serde(default)]
        code: Option<KodiCode>,
    },
    /// The TV's screensaver (SCREENSAVER.md § 4a): RustTV's photo
    /// screensaver, or the one before it back.
    Dream { on: bool },
    /// How long the TV is idle before its screensaver starts
    /// (SCREENSAVER.md § 4b).
    DreamAfter { seconds: u32 },
    /// Home's background (WALLPAPER.md); without `kids`, the kids' Home has
    /// the adult's.
    Wallpaper {
        adult: Look,
        #[serde(default)]
        kids: Option<Look>,
    },
    /// Another photo on the adult's Home, or on the kids'.
    WallpaperNext { kids: bool },
    /// The page's copy on the NAS (NAS_PAGE.md): the TV exchanges the settings
    /// with the service at `url`. The service itself asks, after it signed in
    /// with the adult PIN.
    Nas {
        url: String,
        /// What the TV and the service show to each other.
        token: NasToken,
        /// The home network's certificate authority (PEM): it signed the
        /// service's certificate.
        ca: String,
    },
    /// Ends that: the service deletes its copy.
    NasOff {},
    /// The service asks the TV to exchange now. It has no session: the token
    /// says who asks.
    NasRing { token: NasToken },
}

/// The secret that the TV and the settings service on the NAS share: 64
/// hexadecimal digits.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NasToken(pub String);

impl NasToken {
    fn valid(&self) -> bool {
        self.0.len() == 64
            && self
                .0
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }
}

/// Never shows the token, so a log line can't hold it.
impl std::fmt::Debug for NasToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NasToken(<hidden>)")
    }
}

/// The largest certificate of the home authority, PEM.
const MAX_CA: usize = 8 * 1024;

/// Whether `text` is the address of the settings service: `https://` and a
/// host, without a path.
fn is_service(text: &str) -> bool {
    is_web_url(text)
        && text
            .strip_prefix("https://")
            .is_some_and(|host| !host.contains(['/', '?', '#']))
}

/// The `op` of each request that can wait on the NAS while the TV is off
/// (NAS_PAGE.md § 3): settings that the TV saves whole, without secrets.
pub const LATER: [&str; 8] = [
    "kids",
    "screensaver",
    "city",
    "wallpaper",
    "localtube",
    "app",
    "dream",
    "dream_after",
];

/// Home's background (WALLPAPER.md § 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Look {
    /// The glow of the focused app's main colour.
    Glow {},
    /// One of [`COLOURS`], by its id.
    Colour { colour: String },
    /// A photo that covers the screen.
    Photo {
        /// [`AMBIENT_PHOTOS`], [`ALL_LISTS`], or the URL of one photo list.
        source: String,
        /// The next photo comes after this many hours; 0: only when an
        /// adult asks for it.
        hours: u32,
        dim: Dim,
        #[serde(default)]
        blur: bool,
    },
}

impl Default for Look {
    fn default() -> Self {
        Self::Glow {}
    }
}

impl Look {
    fn valid(&self) -> bool {
        match self {
            Self::Glow {} => true,
            Self::Colour { colour } => COLOURS.iter().any(|(id, ..)| id == colour),
            Self::Photo { source, hours, .. } => {
                *hours <= MAX_PHOTO_HOURS
                    && (source == AMBIENT_PHOTOS || source == ALL_LISTS || is_web_url(source))
            }
        }
    }
}

/// How bright a photo behind Home's text may be: brighter photos are made
/// darker, dark ones stay as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dim {
    Light,
    Medium,
    Strong,
}

/// [`Look::Photo`]'s source: the Chromecast Ambient photos.
pub const AMBIENT_PHOTOS: &str = "ambient";
/// [`Look::Photo`]'s source: every photo list of the screensaver.
pub const ALL_LISTS: &str = "lists";
/// The longest time between two photos: a week.
const MAX_PHOTO_HOURS: u32 = 7 * 24;

/// Home's ready backgrounds: the id, the colour of the top left corner and
/// the one of the bottom right corner. White text and the grey of the
/// captions must stay readable on each (a test checks the contrast).
pub const COLOURS: [(&str, [u8; 3], [u8; 3]); 10] = [
    ("black", [0x00, 0x00, 0x00], [0x00, 0x00, 0x00]),
    ("navy", [0x10, 0x1D, 0x33], [0x10, 0x1D, 0x33]),
    ("graphite", [0x34, 0x38, 0x42], [0x0E, 0x10, 0x14]),
    ("blue", [0x16, 0x31, 0x5C], [0x07, 0x0B, 0x18]),
    ("ocean", [0x0B, 0x40, 0x50], [0x06, 0x14, 0x20]),
    ("forest", [0x1A, 0x40, 0x2D], [0x08, 0x13, 0x0E]),
    ("violet", [0x3B, 0x24, 0x66], [0x0E, 0x0A, 0x1E]),
    ("wine", [0x5A, 0x1C, 0x30], [0x14, 0x08, 0x0D]),
    ("sunset", [0x62, 0x2B, 0x1A], [0x1F, 0x0F, 0x2E]),
    ("coffee", [0x46, 0x34, 0x2A], [0x12, 0x0D, 0x0A]),
];

fn yes() -> bool {
    true
}

/// The cities that meteo.gov.ua has a weather informer for, by station, in
/// the Ukrainian alphabet's order. The TV's list has their places too
/// (`Cities` in Cities.kt; a launcher test compares the two).
pub const CITIES: [(u32, &str); 25] = [
    (33562, "Вінниця"),
    (34504, "Дніпро"),
    (33325, "Житомир"),
    (34602, "Запоріжжя"),
    (33526, "Івано-Франківськ"),
    (33345, "Київ"),
    (33711, "Кропивницький"),
    (33187, "Луцьк"),
    (33393, "Львів"),
    (33846, "Миколаїв"),
    (33837, "Одеса"),
    (33699, "Первомайськ"),
    (33506, "Полтава"),
    (33301, "Рівне"),
    (33946, "Сімферополь"),
    (33275, "Суми"),
    (33415, "Тернопіль"),
    (33631, "Ужгород"),
    (33587, "Умань"),
    (34300, "Харків"),
    (33902, "Херсон"),
    (33429, "Хмельницький"),
    (33487, "Черкаси"),
    (33658, "Чернівці"),
    (33135, "Чернігів"),
];

/// A mail account for sending, and who gets the letters.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailSettings {
    pub server: String,
    /// 465: TLS from the start; any other: STARTTLS.
    pub port: u16,
    pub user: String,
    /// A new password; none keeps the one the TV has.
    #[serde(default)]
    pub password: Option<String>,
    pub to: String,
}

impl MailSettings {
    fn valid(&self) -> bool {
        let plain = |text: &str, max: usize| {
            !text.is_empty() && text.len() <= max && !text.chars().any(char::is_control)
        };
        is_mail_host(&self.server)
            && self.port != 0
            && plain(&self.user, MAX_ADDRESS)
            && (!self.user.contains('@') || is_address(&self.user))
            && is_address(&self.to)
            && self
                .password
                .as_ref()
                .is_none_or(|password| plain(password, MAX_TOKEN))
    }
}

/// Never shows the password, so a log line can't hold it.
impl std::fmt::Debug for MailSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailSettings")
            .field("server", &self.server)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "<hidden>"))
            .field("to", &self.to)
            .finish()
    }
}

/// The longest mail address, in bytes (RFC 5321).
const MAX_ADDRESS: usize = 254;

/// A server's name or IPv4 address.
fn is_mail_host(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 253
        && text.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// One plain mail address: it goes into the letter's head and into the
/// commands for the server as it is.
fn is_address(text: &str) -> bool {
    text.len() <= MAX_ADDRESS
        && text.split_once('@').is_some_and(|(name, host)| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&b))
                && is_mail_host(host)
        })
}

/// Where the air alarm comes from (ALARM.md).
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case", deny_unknown_fields)]
pub enum AlarmSettings {
    /// The messages of the owner's alarm service on a Gotify server.
    Gotify {
        url: String,
        /// A new client token; none keeps the one the TV has.
        #[serde(default)]
        token: Option<String>,
    },
    /// The Ukraine Alarm service itself.
    Direct {
        /// A new key; none keeps the one the TV has.
        #[serde(default)]
        key: Option<String>,
        /// The region's id in that service.
        region: u32,
    },
}

impl AlarmSettings {
    fn secret(&self) -> Option<&str> {
        match self {
            Self::Gotify { token, .. } => token.as_deref(),
            Self::Direct { key, .. } => key.as_deref(),
        }
    }

    fn valid(&self) -> bool {
        self.secret().is_none_or(is_token)
            && match self {
                Self::Gotify { url, .. } => is_web_url(url.trim_end_matches('/')),
                Self::Direct { region, .. } => (1..=99_999).contains(region),
            }
    }
}

/// Never shows the secret, so a log line can't hold it.
impl std::fmt::Debug for AlarmSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let secret = self.secret().map(|_| "<hidden>");
        match self {
            Self::Gotify { url, .. } => f
                .debug_struct("Gotify")
                .field("url", url)
                .field("token", &secret)
                .finish(),
            Self::Direct { region, .. } => f
                .debug_struct("Direct")
                .field("key", &secret)
                .field("region", region)
                .finish(),
        }
    }
}

/// Home Assistant, for the dashboard app.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HomeSettings {
    pub url: String,
    /// A new long-lived access token; none keeps the one the TV has.
    #[serde(default)]
    pub token: Option<String>,
    /// A label over the power, such as the outage queue.
    #[serde(default)]
    pub queue: String,
    #[serde(default)]
    pub entities: Entities,
}

/// The dashboard's sensors. Each value has a list: the first sensor with a
/// fresh value gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Entities {
    pub temperature: Vec<String>,
    pub humidity: Vec<String>,
    /// The air quality index.
    pub air_quality: Vec<String>,
    pub voltage: Vec<String>,
    /// The UPS: `OL` on the grid or a generator, `OB` on its battery.
    pub ups: Vec<String>,
    /// Whether the grid itself has power (`on`), not a generator.
    pub grid: Vec<String>,
    /// When the power goes off and comes back by the schedule.
    pub power_off: Vec<String>,
    pub power_on: Vec<String>,
}

/// The most sensors for one value of the dashboard.
pub const MAX_SENSORS: usize = 4;
/// The longest label over the power, in bytes.
const MAX_QUEUE: usize = 64;

impl HomeSettings {
    fn valid(&self) -> bool {
        let Entities {
            temperature,
            humidity,
            air_quality,
            voltage,
            ups,
            grid,
            power_off,
            power_on,
        } = &self.entities;
        is_web_url(self.url.trim_end_matches('/'))
            && self.token.as_deref().is_none_or(is_token)
            && self.queue.len() <= MAX_QUEUE
            && !self.queue.chars().any(char::is_control)
            && [
                temperature,
                humidity,
                air_quality,
                voltage,
                ups,
                grid,
                power_off,
                power_on,
            ]
            .iter()
            .all(|list| list.len() <= MAX_SENSORS && list.iter().all(|id| is_entity(id)))
    }
}

/// Never shows the token, so a log line can't hold it.
impl std::fmt::Debug for HomeSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HomeSettings")
            .field("url", &self.url)
            .field("token", &self.token.as_ref().map(|_| "<hidden>"))
            .field("queue", &self.queue)
            .field("entities", &self.entities)
            .finish()
    }
}

/// The id of LocalTube TV's profile without an account.
pub const TUBE_NO_ACCOUNT: &str = "none";
/// The most LocalTube TV profiles, and words, blocked and allowed channels
/// of one profile.
pub const MAX_TUBE_PROFILES: usize = 16;
pub const MAX_TUBE_LIST: usize = 100;
/// The longest blocked word, in characters.
const MAX_TUBE_WORD: usize = 60;
/// The sections of LocalTube TV's menu that a profile can hide.
pub const TUBE_SECTIONS: [&str; 15] = [
    "home",
    "shorts",
    "trending",
    "kids",
    "sports",
    "live",
    "gaming",
    "news",
    "music",
    "channels",
    "subscriptions",
    "history",
    "playlists",
    "my_videos",
    "notifications",
];
/// The heights of a picture that LocalTube TV can stop at.
pub const TUBE_HEIGHTS: [u32; 6] = [360, 480, 720, 1080, 1440, 2160];
/// LocalTube TV's playback speed, in percent.
pub const TUBE_SPEED: RangeInclusive<u32> = 25..=300;

/// YouTube's own family filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Moderate,
    Strict,
}

/// Whose session on the TV shows a LocalTube TV profile. The app reads the
/// same names in `ProfileModes.java`: change both together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TubeMode {
    Adult,
    Kids,
    Both,
    Hidden,
}

/// What one LocalTube TV profile shows (LOCALTUBE_TV.md). An ordinary
/// setting without a value is as on the TV. The app reads the same names
/// in `ProfileRules.java`: change both together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent switches, as on the page"
)]
pub struct TubeRules {
    #[serde(skip_serializing_if = "is_off")]
    pub hide_russian: bool,
    /// Also videos whose language the app can't tell.
    #[serde(skip_serializing_if = "is_off")]
    pub hide_unknown: bool,
    /// Also videos with a translated sound track; none: yes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_dubbed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<Family>,
    /// Beginnings of words that no title may have.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// Channels, as `@handle` or a `UC…` id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocked: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub allowed: Vec<String>,
    /// Only the allowed channels. Without it they pass the language filter.
    #[serde(skip_serializing_if = "is_off")]
    pub only_allowed: bool,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden_sections: BTreeSet<String>,
    #[serde(skip_serializing_if = "is_off")]
    pub hide_shorts: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autoplay: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sponsorblock: Option<bool>,
}

/// Whether a switch is off: the file leaves it out.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
fn is_off(on: &bool) -> bool {
    !*on
}

impl TubeRules {
    fn valid(&self) -> bool {
        let word = |text: &String| {
            !text.trim().is_empty()
                && text.chars().count() <= MAX_TUBE_WORD
                && !text.chars().any(char::is_control)
        };
        self.words.len() <= MAX_TUBE_LIST
            && self.words.iter().all(word)
            && [&self.blocked, &self.allowed]
                .iter()
                .all(|list| list.len() <= MAX_TUBE_LIST && list.iter().all(|key| is_channel(key)))
            && self
                .hidden_sections
                .iter()
                .all(|name| TUBE_SECTIONS.contains(&name.as_str()))
            && self
                .max_height
                .is_none_or(|height| TUBE_HEIGHTS.contains(&height))
            && self.speed.is_none_or(|speed| TUBE_SPEED.contains(&speed))
    }
}

/// Whether `text` names a YouTube channel: `@handle` (letters of any
/// language, digits and `_-.·`) or its id, `UC` and 22 characters.
pub fn is_channel(text: &str) -> bool {
    if let Some(handle) = text.strip_prefix('@') {
        let length = handle.chars().count();
        return (1..=60).contains(&length)
            && handle
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '·'));
    }
    text.len() == 24
        && text.starts_with("UC")
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// Whether `text` is the id of a LocalTube TV profile: 16 hexadecimal
/// digits, or [`TUBE_NO_ACCOUNT`].
pub fn is_tube_profile(text: &str) -> bool {
    text == TUBE_NO_ACCOUNT
        || (text.len() == 16
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// A password or a token for an app (APPS.md).
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct AppSecret(pub String);

/// Never shows the secret, so a log line can't hold it.
impl std::fmt::Debug for AppSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AppSecret(<hidden>)")
    }
}

/// The longest package name. The launcher's files have it as their name.
const MAX_PACKAGE: usize = 200;

/// Whether `text` is the name of an Android package: two or more parts of
/// ASCII letters, digits and `_`, each with a letter first. So it can be a
/// file's name, and never leads to another directory.
pub fn is_package(text: &str) -> bool {
    text.len() <= MAX_PACKAGE
        && text.contains('.')
        && text.split('.').all(|part| {
            part.starts_with(|first: char| first.is_ascii_alphabetic())
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

/// Whether `text` can go in a request's header as a token or a key.
fn is_token(text: &str) -> bool {
    !text.is_empty() && text.len() <= MAX_TOKEN && text.bytes().all(|b| b.is_ascii_graphic())
}

/// The longest Kodi profile name and lock code, in bytes.
const MAX_KODI: usize = 128;

/// A Kodi profile's lock code.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct KodiCode(pub String);

/// Never shows the code, so a log line can't hold it.
impl std::fmt::Debug for KodiCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KodiCode(<hidden>)")
    }
}

/// The idle time before the screensaver, in seconds. A shorter time would
/// start it while a person reads a menu.
pub const DREAM_AFTER_S: RangeInclusive<u32> = 60..=3600;

/// How long each photo of the screensaver shows, in seconds. The dream
/// (DreamPhotos.kt) keeps a value in the same range.
pub const SCREENSAVER_INTERVAL_S: RangeInclusive<u32> = 5..=600;
/// The most photo lists the screensaver reads.
pub const MAX_PHOTO_LISTS: usize = 8;
/// The longest URL in the screensaver's settings.
const MAX_URL: usize = 2048;
/// The longest Home Assistant token (a long-lived token has about 180
/// characters).
const MAX_TOKEN: usize = 1024;

/// Home Assistant, for the screensaver's weather.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherSettings {
    /// Home Assistant's address, e.g. `http://homeassistant.example.lan:8123`.
    pub url: String,
    /// A new long-lived access token; none keeps the one the TV has.
    #[serde(default)]
    pub token: Option<String>,
    /// A `weather.*` entity: the sky and the temperature.
    pub weather: String,
    /// A temperature sensor to show instead of the weather entity's
    /// temperature.
    #[serde(default)]
    pub temperature: Option<String>,
}

impl WeatherSettings {
    /// Whether every field has its own form.
    fn valid(&self) -> bool {
        is_web_url(self.url.trim_end_matches('/'))
            && is_entity(&self.weather)
            && self.temperature.as_deref().is_none_or(is_entity)
            && self.token.as_deref().is_none_or(is_token)
    }
}

/// Never shows the token, so a log line can't hold it.
impl std::fmt::Debug for WeatherSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WeatherSettings")
            .field("url", &self.url)
            .field("token", &self.token.as_ref().map(|_| "<hidden>"))
            .field("weather", &self.weather)
            .field("temperature", &self.temperature)
            .finish()
    }
}

/// Whether the screensaver can fetch `text`: an `http://` or `https://`
/// URL without spaces, control characters or a user name, and plain http
/// only to a name under `.lan`, as the launcher's network security
/// configuration allows (SCREENSAVER.md § 6).
pub fn is_web_url(text: &str) -> bool {
    if text.len() > MAX_URL || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let (plain, rest) = if let Some(rest) = text.strip_prefix("http://") {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix("https://") {
        (false, rest)
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return false;
    }
    // An IPv6 literal keeps its brackets: it is never a name under .lan.
    let host = match authority.strip_prefix('[') {
        Some(rest) => match rest.find(']') {
            Some(end) => &authority[..end + 2],
            None => return false,
        },
        None => authority.split(':').next().unwrap_or_default(),
    };
    !host.is_empty() && (!plain || host == "lan" || host.ends_with(".lan"))
}

/// Whether `text` is a Home Assistant entity id, `^[a-z_]+\.[a-z0-9_]+$`.
pub fn is_entity(text: &str) -> bool {
    let Some((domain, object)) = text.split_once('.') else {
        return false;
    };
    text.len() <= 255
        && !domain.is_empty()
        && domain.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        && !object.is_empty()
        && object
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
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

/// The most seconds for each sign before the end of the kids' time, from the
/// first to the last: the last one comes 15 seconds before the end.
pub const SIGN_SECONDS: [u32; 3] = [30, 30, 15];

/// A faster light can start a seizure (WCAG 2.3.1).
const MAX_BLINKS_PER_SECOND: u32 = 3;

/// How a sign before the end of the kids' time blinks (PROFILES.md § 2a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blink {
    /// How many times it goes on and off in these seconds; 0: it stays on.
    pub times: u32,
    /// For how many seconds.
    pub seconds: u32,
}

impl Blink {
    /// Whether it takes 1 to `most` seconds and isn't too fast.
    fn valid(self, most: u32) -> bool {
        (1..=most).contains(&self.seconds) && self.times <= self.seconds * MAX_BLINKS_PER_SECOND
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
            Self::Kids {
                apps, days, signs, ..
            } => {
                apps.len() <= 512
                    && apps.iter().all(|id| plain(id, 255))
                    && days.is_none_or(|days| days.iter().all(|day| day.valid()))
                    && signs.is_none_or(|signs| {
                        signs
                            .iter()
                            .zip(SIGN_SECONDS)
                            .all(|(sign, most)| sign.valid(most))
                    })
            }
            Self::KidsLock { minutes } => *minutes <= MAX_LOCK_MINUTES,
            Self::Mail { mail } => mail.as_ref().is_none_or(MailSettings::valid),
            Self::Name { name } => crate::mdns::is_host_label(name),
            Self::Certificate { pem } => pem.len() <= crate::lan::MAX_CHAIN_BYTES,
            Self::Screensaver {
                interval_s,
                lists,
                weather,
                ..
            } => {
                SCREENSAVER_INTERVAL_S.contains(interval_s)
                    && lists.len() <= MAX_PHOTO_LISTS
                    && lists.iter().all(|url| is_web_url(url))
                    && weather.as_ref().is_none_or(WeatherSettings::valid)
            }
            Self::Kodi {
                on: true,
                adult,
                kids,
                code,
            } => {
                let name = |text: &str| !text.trim().is_empty() && plain(text, MAX_KODI);
                // Kodi ignores the case of ASCII letters in the names.
                name(adult)
                    && name(kids)
                    && !adult.eq_ignore_ascii_case(kids)
                    && code
                        .as_ref()
                        .is_none_or(|code| !code.0.is_empty() && plain(&code.0, MAX_KODI))
            }
            Self::DreamAfter { seconds } => DREAM_AFTER_S.contains(seconds),
            Self::Wallpaper { adult, kids } => {
                adult.valid() && kids.as_ref().is_none_or(Look::valid)
            }
            Self::City { station } => {
                *station == 0 || CITIES.iter().any(|(known, _)| known == station)
            }
            Self::Alarm { source } => source.as_ref().is_none_or(AlarmSettings::valid),
            Self::Dashboard { home } => home.as_ref().is_none_or(HomeSettings::valid),
            Self::Nas { url, token, ca } => {
                is_service(url)
                    && token.valid()
                    && ca.len() <= MAX_CA
                    && ca.starts_with("-----BEGIN CERTIFICATE-----")
            }
            Self::NasRing { token } => token.valid(),
            Self::Localtube { modes, profiles } => {
                modes.len() <= MAX_TUBE_PROFILES
                    && modes
                        .keys()
                        .all(|id| id != TUBE_NO_ACCOUNT && is_tube_profile(id))
                    && profiles.len() <= MAX_TUBE_PROFILES
                    && profiles
                        .iter()
                        .all(|(id, rules)| is_tube_profile(id) && rules.valid())
            }
            Self::AppAccess {
                package,
                certificate,
                ..
            } => is_package(package) && plain(certificate, 64),
            // The launcher checks the values: only it knows the app's form.
            Self::App {
                package, secrets, ..
            } => {
                is_package(package)
                    && secrets
                        .values()
                        .flatten()
                        .all(|secret| !secret.0.is_empty() && plain(&secret.0, MAX_TOKEN))
            }
            Self::Logout {}
            | Self::State {}
            | Self::KidsUnlock {}
            | Self::Csr {}
            | Self::AlarmTest {}
            | Self::MailTest {}
            | Self::Dream { .. }
            | Self::WallpaperNext { .. }
            | Self::NasOff {}
            | Self::Kodi { on: false, .. } => true,
            // Only a link asks for it.
            Self::KidsMore { .. } => false,
        };
        if fine {
            Ok(request)
        } else {
            Err(RemoteError::Invalid("settings: bad field".to_owned()))
        }
    }

    /// Whether it needs a signed-in session.
    pub fn needs_session(&self) -> bool {
        !matches!(
            self,
            Self::Login { .. } | Self::Logout {} | Self::NasRing { .. }
        )
    }

    /// Whether it can come from the NAS, made while the TV was off
    /// ([`LATER`]). A secret never goes that way.
    pub fn can_wait(&self) -> bool {
        !self.carries_secret()
            && matches!(
                self,
                Self::Kids { .. }
                    | Self::Screensaver { .. }
                    | Self::City { .. }
                    | Self::Wallpaper { .. }
                    | Self::Localtube { .. }
                    | Self::App { .. }
                    | Self::Dream { .. }
                    | Self::DreamAfter { .. }
            )
    }

    /// Whether it carries a secret other than the PIN (Home Assistant's
    /// token, Kodi's lock code, the alarm's token or key, the mail password,
    /// an app's secret, the NAS's token),
    /// which the listener accepts only over TLS.
    pub fn carries_secret(&self) -> bool {
        match self {
            Self::Screensaver { weather, .. } => {
                weather.as_ref().is_some_and(|home| home.token.is_some())
            }
            Self::Dashboard { home } => home.as_ref().is_some_and(|home| home.token.is_some()),
            Self::Alarm { source } => source
                .as_ref()
                .is_some_and(|source| source.secret().is_some()),
            Self::Kodi { code, .. } => code.is_some(),
            Self::Mail { mail } => mail.as_ref().is_some_and(|mail| mail.password.is_some()),
            Self::App { secrets, .. } => secrets.values().any(Option::is_some),
            Self::Nas { .. } | Self::NasRing { .. } => true,
            _ => false,
        }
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
    fn the_nas_gives_an_https_address_a_token_and_a_certificate() {
        let parse = |text: &str| Request::parse(text.as_bytes());
        let token = "ab".repeat(32);
        let link = |url: &str, token: &str, ca: &str| {
            parse(
                &serde_json::json!({ "op": "nas", "url": url, "token": token, "ca": ca })
                    .to_string(),
            )
        };
        let ca = "-----BEGIN CERTIFICATE-----\nAA==\n-----END CERTIFICATE-----\n";
        let good = link("https://nas.example.lan:8487", &token, ca).unwrap();
        assert!(good.needs_session() && good.carries_secret() && !good.can_wait());
        assert!(!format!("{good:?}").contains(&token));
        for bad in [
            link("http://nas.example.lan:8487", &token, ca),
            link("https://nas.example.lan:8487/", &token, ca),
            link("https://nas.example.lan:8487?a=b", &token, ca),
            link("https://a@nas.example.lan", &token, ca),
            link("https://", &token, ca),
            link("https://nas.example.lan:8487", &token[1..], ca),
            link("https://nas.example.lan:8487", &token.to_uppercase(), ca),
            link("https://nas.example.lan:8487", &token, "AA=="),
            link("https://nas.example.lan:8487", &token, &ca.repeat(200)),
        ] {
            assert!(bad.is_err());
        }
        let ring = parse(&format!(r#"{{"op":"nas_ring","token":"{token}"}}"#)).unwrap();
        assert!(!ring.needs_session() && ring.carries_secret() && !ring.can_wait());
        assert!(parse(r#"{"op":"nas_off"}"#).unwrap().needs_session());
    }

    /// [`LATER`] tells the NAS what it may keep, [`Request::can_wait`] what
    /// the TV takes from it: the two must agree.
    #[test]
    fn only_whole_settings_without_secrets_can_wait() {
        let can_wait = |text: &str| Request::parse(text.as_bytes()).unwrap().can_wait();
        let saver = |weather: &str| {
            format!(
                r#"{{"op":"screensaver","interval_s":20,"pan_zoom":false,"ambient":true,"clock":true,"date":true,"lists":[]{weather}}}"#
            )
        };
        let waiting = [
            r#"{"op":"kids","on":true,"apps":[]}"#.to_owned(),
            saver(r#","weather":{"url":"http://ha.example.lan:8123","weather":"weather.home"}"#),
            r#"{"op":"city","station":33345}"#.to_owned(),
            r#"{"op":"wallpaper","adult":{"kind":"glow"}}"#.to_owned(),
            r#"{"op":"localtube","modes":{},"profiles":{}}"#.to_owned(),
            r#"{"op":"app","package":"a.b","values":{"x":1}}"#.to_owned(),
            r#"{"op":"dream","on":true}"#.to_owned(),
            r#"{"op":"dream_after","seconds":300}"#.to_owned(),
        ];
        assert_eq!(waiting.len(), LATER.len());
        for (text, op) in waiting.iter().zip(LATER) {
            assert!(can_wait(text), "{text}");
            assert!(text.starts_with(&format!(r#"{{"op":"{op}""#)), "{text}");
        }
        for text in [
            &saver(
                r#","weather":{"url":"http://ha.example.lan:8123","token":"s","weather":"weather.home"}"#,
            ),
            r#"{"op":"app","package":"a.b","values":{},"secrets":{"x":"s"}}"#,
            r#"{"op":"state"}"#,
            r#"{"op":"login","pin":"1234"}"#,
            r#"{"op":"kids_unlock"}"#,
            r#"{"op":"kids_lock","minutes":0}"#,
            r#"{"op":"kodi","on":false}"#,
            r#"{"op":"mail"}"#,
            r#"{"op":"alarm"}"#,
            r#"{"op":"dashboard"}"#,
            r#"{"op":"name","name":"tv"}"#,
            r#"{"op":"nas_off"}"#,
        ] {
            assert!(!can_wait(text), "{text}");
        }
    }

    #[test]
    fn a_lock_of_the_kids_profile_is_checked() {
        let parse = |text: &str| Request::parse(text.as_bytes());
        for (text, wanted) in [
            (
                r#"{"op":"kids_lock","minutes":0}"#,
                Request::KidsLock { minutes: 0 },
            ),
            (
                r#"{"op":"kids_lock","minutes":5}"#,
                Request::KidsLock { minutes: 5 },
            ),
            (r#"{"op":"kids_unlock"}"#, Request::KidsUnlock {}),
        ] {
            let request = parse(text).unwrap();
            assert!(
                request.needs_session() && !request.carries_secret(),
                "{text}"
            );
            assert_eq!(request, wanted);
        }
        for bad in [
            r#"{"op":"kids_lock"}"#,
            r#"{"op":"kids_lock","minutes":61}"#,
            r#"{"op":"kids_lock","minutes":-1}"#,
            r#"{"op":"kids_unlock","minutes":5}"#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn homes_background_is_checked() {
        let parse = |text: &str| Request::parse(text.as_bytes());
        for good in [
            r#"{"op":"wallpaper","adult":{"kind":"glow"}}"#,
            r#"{"op":"wallpaper","adult":{"kind":"colour","colour":"navy"},"kids":{"kind":"glow"}}"#,
            r#"{"op":"wallpaper","adult":{"kind":"photo","source":"ambient","hours":0,"dim":"medium"}}"#,
            r#"{"op":"wallpaper","adult":{"kind":"photo","source":"lists","hours":168,"dim":"light","blur":true}}"#,
            r#"{"op":"wallpaper","adult":{"kind":"photo","source":"http://nas.example.lan/photos/","hours":3,"dim":"strong"}}"#,
            r#"{"op":"wallpaper_next","kids":true}"#,
        ] {
            let request = parse(good).unwrap();
            assert!(
                request.needs_session() && !request.carries_secret(),
                "{good}"
            );
        }
        for bad in [
            r#"{"op":"wallpaper"}"#,
            r#"{"op":"wallpaper","adult":{"kind":"colour","colour":"pink"}}"#,
            r#"{"op":"wallpaper","adult":{"kind":"glow"},"kids":{"kind":"colour","colour":""}}"#,
            r#"{"op":"wallpaper","adult":{"kind":"photo","source":"ambient","hours":169,"dim":"medium"}}"#,
            r#"{"op":"wallpaper","adult":{"kind":"photo","source":"http://example.com/a","hours":3,"dim":"medium"}}"#,
            r#"{"op":"wallpaper","adult":{"kind":"photo","source":"file:///etc","hours":3,"dim":"medium"}}"#,
            r#"{"op":"wallpaper","adult":{"kind":"photo","source":"ambient","hours":3,"dim":"none"}}"#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn kodis_profiles_are_checked_and_the_code_is_a_secret() {
        let parse = |text: &str| Request::parse(text.as_bytes());
        let on =
            parse(r#"{"op":"kodi","on":true,"adult":"Master user","kids":"Діти","code":"4321"}"#)
                .unwrap();
        assert!(on.carries_secret() && on.needs_session());
        assert!(!format!("{on:?}").contains("4321"));
        let keep = parse(r#"{"op":"kodi","on":true,"adult":"Master user","kids":"Діти"}"#).unwrap();
        assert!(!keep.carries_secret());
        assert!(parse(r#"{"op":"kodi","on":false}"#).is_ok());
        for bad in [
            r#"{"op":"kodi","on":true}"#,
            r#"{"op":"kodi","on":true,"adult":"Master user","kids":" "}"#,
            r#"{"op":"kodi","on":true,"adult":"Master user","kids":"master USER"}"#,
            r#"{"op":"kodi","on":true,"adult":"Master user","kids":"a\nb"}"#,
            r#"{"op":"kodi","on":true,"adult":"Master user","kids":"Kids","code":""}"#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_alarm_and_the_dashboard_are_checked_and_keep_their_secrets() {
        let parse = |text: &str| Request::parse(text.as_bytes());
        for (secret, text) in [
            (
                true,
                r#"{"op":"alarm","source":{"from":"gotify","url":"http://gotify.example.lan","token":"Csecret"}}"#,
            ),
            (
                false,
                r#"{"op":"alarm","source":{"from":"gotify","url":"http://gotify.example.lan"}}"#,
            ),
            (
                true,
                r#"{"op":"alarm","source":{"from":"direct","key":"Csecret","region":31}}"#,
            ),
            (
                false,
                r#"{"op":"alarm","source":{"from":"direct","region":31}}"#,
            ),
            (false, r#"{"op":"alarm"}"#),
            (false, r#"{"op":"alarm_test"}"#),
            (false, r#"{"op":"dashboard"}"#),
            (
                true,
                r#"{"op":"dashboard","home":{"url":"http://ha.example.lan:8123","token":"Csecret","queue":"черга 3.2","entities":{"temperature":["sensor.a","sensor.b"],"ups":["sensor.ups_status"]}}}"#,
            ),
            (false, r#"{"op":"city","station":0}"#),
            (false, r#"{"op":"city","station":33345}"#),
        ] {
            let request = parse(text).unwrap();
            assert_eq!(request.carries_secret(), secret, "{text}");
            assert!(request.needs_session());
            assert!(!format!("{request:?}").contains("Csecret"), "{text}");
        }
        for bad in [
            r#"{"op":"alarm","source":{"from":"gotify","url":"http://192.168.1.5:8180"}}"#,
            r#"{"op":"alarm","source":{"from":"gotify","url":"http://gotify.example.lan","token":"a b"}}"#,
            r#"{"op":"alarm","source":{"from":"direct","key":"x","region":0}}"#,
            r#"{"op":"alarm","source":{"from":"direct","key":"x"}}"#,
            r#"{"op":"alarm","source":{"from":"siren"}}"#,
            r#"{"op":"dashboard","home":{"url":"http://ha.example.com"}}"#,
            r#"{"op":"dashboard","home":{"url":"http://ha.example.lan","queue":"a\nb"}}"#,
            r#"{"op":"dashboard","home":{"url":"http://ha.example.lan","entities":{"ups":["../config"]}}}"#,
            r#"{"op":"dashboard","home":{"url":"http://ha.example.lan","entities":{"ups":["a.b","a.b","a.b","a.b","a.b"]}}}"#,
            r#"{"op":"dashboard","home":{"url":"http://ha.example.lan","entities":{"fridge":["a.b"]}}}"#,
            r#"{"op":"city","station":33346}"#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn localtube_tvs_rules_are_checked_and_keep_their_names() {
        let parse = |text: &str| Request::parse(text.as_bytes());
        // The app's own test reads the same text (RemoteSettingsTest.java).
        let sample = r#"{"modes":{"0123456789abcdef":"kids","fedcba9876543210":"both"},"profiles":{"none":{"hide_russian":true},"0123456789abcdef":{"hide_russian":true,"hide_unknown":true,"hide_dubbed":false,"family":"strict","words":["зомбі"],"blocked":["@bad"],"allowed":["UCK8sQmJBp8GCxrOtXWBpyEA"],"only_allowed":true,"hidden_sections":["news","trending"],"hide_shorts":true,"search":false,"autoplay":false,"max_height":1080,"speed":125,"sponsorblock":true}}}"#;
        let request = parse(&sample.replacen('{', r#"{"op":"localtube","#, 1)).unwrap();
        assert!(request.needs_session() && !request.carries_secret());
        let Request::Localtube { modes, profiles } = &request else {
            panic!("{request:?}");
        };
        assert_eq!(modes["0123456789abcdef"], TubeMode::Kids);
        assert_eq!(profiles[TUBE_NO_ACCOUNT].hide_dubbed, None);
        assert_eq!(
            serde_json::json!({ "modes": modes, "profiles": profiles }),
            serde_json::from_str::<serde_json::Value>(sample).unwrap(),
            "the app gets the names and values of the page"
        );

        let one = |rules: &str| {
            parse(&format!(
                r#"{{"op":"localtube","modes":{{}},"profiles":{{"none":{rules}}}}}"#
            ))
        };
        for good in [
            "{}",
            r#"{"blocked":["@Канал_1","@a.b-c·d","UC__________-__________-"]}"#,
            r#"{"words":["дуже страшне"],"speed":25,"max_height":2160}"#,
        ] {
            assert!(one(good).is_ok(), "{good}");
        }
        let many = format!(r#"{{"words":{:?}}}"#, vec!["a"; MAX_TUBE_LIST + 1]);
        for bad in [
            r#"{"blocked":["bad"]}"#,
            r#"{"blocked":["@"]}"#,
            r#"{"allowed":["@a/../b"]}"#,
            r#"{"allowed":["UCshort"]}"#,
            r#"{"words":[" "]}"#,
            r#"{"words":["a
b"]}"#,
            &many,
            r#"{"hidden_sections":["settings"]}"#,
            r#"{"family":"off"}"#,
            r#"{"max_height":1081}"#,
            r#"{"speed":301}"#,
            r#"{"volume":5}"#,
        ] {
            assert!(one(bad).is_err(), "{bad}");
        }
        for bad in [
            r#"{"op":"localtube"}"#,
            r#"{"op":"localtube","profiles":{}}"#,
            r#"{"op":"localtube","kids":null,"profiles":{}}"#,
            r#"{"op":"localtube","modes":{"none":"kids"},"profiles":{}}"#,
            r#"{"op":"localtube","modes":{"../x":"kids"},"profiles":{}}"#,
            r#"{"op":"localtube","modes":{"0123456789abcdef":"all"},"profiles":{}}"#,
            r#"{"op":"localtube","modes":{},"profiles":{"../x":{}}}"#,
            r#"{"op":"localtube","modes":{},"profiles":{"0123456789ABCDEF":{}}}"#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_settings_of_apps_are_checked_and_keep_their_secrets() {
        let parse = |text: &str| Request::parse(text.as_bytes());
        for (secret, text) in [
            (
                false,
                r#"{"op":"app_access","package":"lan.example.tv","certificate":"0f","allow":true}"#,
            ),
            (
                false,
                r#"{"op":"app","package":"lan.example.tv","values":{"rotate":true,"cameras":["a"]}}"#,
            ),
            (
                true,
                r#"{"op":"app","package":"lan.example.tv","values":{},"secrets":{"token":"Csecret 1"}}"#,
            ),
            (
                false,
                r#"{"op":"app","package":"lan.example.tv","values":{},"secrets":{"token":null}}"#,
            ),
        ] {
            let request = parse(text).unwrap();
            assert_eq!(request.carries_secret(), secret, "{text}");
            assert!(request.needs_session());
            assert!(!format!("{request:?}").contains("Csecret"), "{text}");
        }
        for bad in [
            r#"{"op":"app_access","package":"lan.example.tv","allow":true}"#,
            r#"{"op":"app_access","package":"../kodi","certificate":"0f","allow":false}"#,
            r#"{"op":"app","package":"lan.example.tv"}"#,
            r#"{"op":"app","package":"lan.example.tv","values":[]}"#,
            r#"{"op":"app","package":"lan.example.tv","values":{},"secrets":{"token":""}}"#,
            r#"{"op":"app","package":"lan.example.tv","values":{},"secrets":{"token":"a\nb"}}"#,
            r#"{"op":"app","package":"lan.example.tv","values":{},"secrets":{"token":5}}"#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        for good in ["lan.example.tv", "a.b", "com.A_1.x"] {
            assert!(is_package(good), "{good}");
        }
        for bad in [
            "",
            "example",
            "lan..tv",
            ".lan.tv",
            "lan.tv.",
            "lan.1tv",
            "lan/tv.x",
            "lan.tv-report",
            "..",
            "lan.ТВ",
        ] {
            assert!(!is_package(bad), "{bad}");
        }
        assert!(!is_package(&format!("a.{}", "b".repeat(MAX_PACKAGE))));
    }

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
            br#"{"op":"kids","on":true,"apps":["a\nb"]}"#,
            br#"{"op":"kids","on":true,"apps":[],"minutes":90}"#,
            br#"{"op":"kids","on":true,"apps":[],"days":[{},{},{},{},{},{}]}"#,
            br#"{"op":"kids","on":true,"apps":[],"days":[{"minutes":1441},{},{},{},{},{},{}]}"#,
            br#"{"op":"kids","on":true,"apps":[],"days":[{},{"hours":[480,480]},{},{},{},{},{}]}"#,
            br#"{"op":"kids","on":true,"apps":[],"days":[{},{},{"hours":[480,1440]},{},{},{},{}]}"#,
            br#"{"op":"kids","on":true,"apps":[],"days":[{"limit":5},{},{},{},{},{},{}]}"#,
            br#"{"op":"kids","on":true,"every_return":true,"apps":[]}"#,
            br#"{"op":"kids","on":true,"apps":[],"signs":[{"times":5,"seconds":10},{"times":5,"seconds":10}]}"#,
            br#"{"op":"kids","on":true,"apps":[],"signs":[{"times":5,"seconds":31},{"times":5,"seconds":10},{"times":0,"seconds":15}]}"#,
            br#"{"op":"kids","on":true,"apps":[],"signs":[{"times":0,"seconds":0},{"times":5,"seconds":10},{"times":0,"seconds":15}]}"#,
            br#"{"op":"kids","on":true,"apps":[],"signs":[{"times":5,"seconds":10},{"times":31,"seconds":10},{"times":0,"seconds":15}]}"#,
            br#"{"op":"kids","on":true,"apps":[],"signs":[{"times":5,"seconds":10},{"times":5,"seconds":10},{"times":0,"seconds":16}]}"#,
            br#"{"op":"kids","on":true,"apps":[],"signs":[{"times":5},{"times":5,"seconds":10},{"times":0,"seconds":15}]}"#,
            br#"{"op":"dream"}"#,
            br#"{"op":"dream","on":true,"components":"a.b/.C"}"#,
            br#"{"op":"dream_after","seconds":59}"#,
            br#"{"op":"dream_after","seconds":3601}"#,
            br#"{"op":"dream_after","seconds":"60; reboot"}"#,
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
        let dream = Request::parse(br#"{"op":"dream","on":true}"#).unwrap();
        assert_eq!(dream, Request::Dream { on: true });
        assert!(dream.needs_session() && !dream.carries_secret());
        let after = Request::parse(br#"{"op":"dream_after","seconds":60}"#).unwrap();
        assert_eq!(after, Request::DreamAfter { seconds: 60 });
        assert!(after.needs_session());
        assert_eq!(
            Request::parse(br#"{"op":"kids","on":true,"apps":[]}"#).unwrap(),
            Request::Kids {
                on: true,
                apps: Vec::new(),
                days: None,
                signs: None,
                smarttube: None
            },
            "a page without the days and the signs: they stay as they are"
        );
        let mut days = [DayLimits::default(); 7];
        days[0].minutes = 90;
        days[6].hours = Some([1200, 420]);
        assert_eq!(
            Request::parse(
                br#"{"op":"kids","on":true,"apps":[],"smarttube":true,"signs":[{"times":90,"seconds":30},{"times":0,"seconds":1},{"times":5,"seconds":15}],"days":[{"minutes":90},{},{},{},{},{},{"minutes":0,"hours":[1200,420]}]}"#
            )
            .unwrap(),
            Request::Kids {
                on: true,
                apps: Vec::new(),
                days: Some(days),
                signs: Some([(90, 30), (0, 1), (5, 15)].map(|(times, seconds)| Blink {
                    times,
                    seconds
                })),
                smarttube: Some(true)
            },
            "Monday first; hours past midnight; the signs at their bounds"
        );
        assert!(Request::parse(&vec![b' '; MAX_BODY + 1]).is_err());
    }

    /// The mail account for the kids' letters (PROFILES.md § 2c).
    #[test]
    fn the_mail_account_is_checked() {
        let mail = |fields: &str| {
            Request::parse(format!(r#"{{"op":"mail","mail":{{{fields}}}}}"#).as_bytes())
        };
        const GOOD: &str = r#""server":"mail.example.com","port":465,"user":"tv@example.com","to":"family+tv@example.com""#;
        let kept = mail(GOOD).unwrap();
        assert!(!kept.carries_secret());
        let new = mail(&format!(r#"{GOOD},"password":"pass word 1""#)).unwrap();
        assert!(new.carries_secret());
        assert!(!format!("{new:?}").contains("pass word 1"));
        assert_eq!(
            Request::parse(br#"{"op":"mail"}"#).unwrap(),
            Request::Mail { mail: None }
        );
        assert!(
            mail(&GOOD.replacen("tv@example.com", "tv", 1)).is_ok(),
            "a login name"
        );
        for (good, bad) in [
            ("mail.example.com", "mail.example.com/x"),
            ("mail.example.com", "-mail.example.com"),
            ("mail.example.com", ""),
            ("465", "0"),
            ("465", "65536"),
            ("tv@example.com", ""),
            ("tv@example.com", "tv@"),
            ("family+tv@example.com", "family"),
            ("family+tv@example.com", "a@b.c>, <d@e.f"),
            ("family+tv@example.com", "a@b.c\\r\\nBcc: d@e.f"),
            ("family+tv@example.com", "a@b@c"),
        ] {
            let fields = GOOD.replacen(good, bad, 1);
            assert!(mail(&fields).is_err(), "{fields}");
        }
        assert!(mail(&format!(r#"{GOOD},"password":"""#)).is_err());
        assert!(mail(&format!(r#"{GOOD},"password":"a\r\nb""#)).is_err());
        assert!(
            Request::parse(br#"{"op":"kids_more","code":"00","minutes":5}"#).is_err(),
            "only a link asks for it"
        );
    }

    #[test]
    fn screensaver_settings_are_checked() {
        let request = Request::parse(
            br#"{"op":"screensaver","interval_s":30,"pan_zoom":true,"ambient":false,"clock":true,"date":false,"lists":["http://nas.example.lan/photos/list.json"],"weather":{"url":"http://homeassistant.example.lan:8123/","token":"abc.def","weather":"weather.home","temperature":"sensor.outside_2"}}"#,
        )
        .unwrap();
        assert!(request.carries_secret());
        let Request::Screensaver { weather, lists, .. } = &request else {
            panic!("{request:?}");
        };
        assert_eq!(
            lists,
            &["http://nas.example.lan/photos/list.json".to_owned()]
        );
        let weather = weather.as_ref().unwrap();
        assert_eq!(weather.token.as_deref(), Some("abc.def"));
        assert!(
            !format!("{request:?}").contains("abc.def"),
            "no token in logs"
        );

        let kept = Request::parse(
            br#"{"op":"screensaver","interval_s":5,"pan_zoom":false,"ambient":true,"clock":true,"date":true,"lists":[],"weather":{"url":"https://ha.example.com","weather":"weather.home"}}"#,
        )
        .unwrap();
        assert!(!kept.carries_secret(), "no new token: the TV keeps its own");
        assert!(
            !Request::parse(
                br#"{"op":"screensaver","interval_s":600,"pan_zoom":false,"ambient":true,"clock":true,"date":true,"lists":[]}"#
            )
            .unwrap()
            .carries_secret()
        );

        let ten = r#"["https://a.example/1","https://a.example/2","https://a.example/3","https://a.example/4","https://a.example/5","https://a.example/6","https://a.example/7","https://a.example/8","https://a.example/9"]"#;
        for bad in [
            r#""interval_s":4,"lists":[]"#.to_owned(),
            r#""interval_s":601,"lists":[]"#.to_owned(),
            format!(r#""interval_s":20,"lists":{ten}"#),
            r#""interval_s":20,"lists":["ftp://nas.example.lan/list.json"]"#.to_owned(),
            r#""interval_s":20,"lists":["http://192.168.1.10/list.json"]"#.to_owned(),
            r#""interval_s":20,"lists":["http://nas.example.com/list.json"]"#.to_owned(),
            r#""interval_s":20,"lists":["https://nas.example.lan/a b.json"]"#.to_owned(),
            r#""interval_s":20,"lists":["https://user@nas.example.lan/list.json"]"#.to_owned(),
            r#""interval_s":20,"lists":[],"weather":{"url":"http://ha.example.lan:8123","token":"a b","weather":"weather.home"}"#.to_owned(),
            r#""interval_s":20,"lists":[],"weather":{"url":"http://ha.example.lan:8123","token":"","weather":"weather.home"}"#.to_owned(),
            r#""interval_s":20,"lists":[],"weather":{"url":"http://ha.example.lan:8123","weather":"weather/../x"}"#.to_owned(),
            r#""interval_s":20,"lists":[],"weather":{"url":"http://ha.example.lan:8123","weather":"Weather.Home"}"#.to_owned(),
            r#""interval_s":20,"lists":[],"weather":{"url":"http://ha.example.lan:8123","weather":"weather.home","temperature":"sensor"}"#.to_owned(),
            r#""interval_s":20,"lists":[],"weather":{"url":"http://","weather":"weather.home"}"#.to_owned(),
            r#""interval_s":20,"lists":[],"weather":{"url":"http://ha.example.lan","weather":"weather.home","extra":1}"#.to_owned(),
        ] {
            let body = format!(
                r#"{{"op":"screensaver","pan_zoom":false,"ambient":true,"clock":true,"date":true,{bad}}}"#
            );
            assert!(Request::parse(body.as_bytes()).is_err(), "{body}");
        }
    }

    #[test]
    fn web_urls_follow_the_cleartext_rule() {
        for good in [
            "https://raw.githubusercontent.com/a/b.json",
            "https://192.168.1.10:8443/list.json",
            "http://nas.example.lan/photos/list.json",
            "http://homeassistant.example.lan:8123",
            "http://lan/x",
            "https://[fd00::1]:8443/list.json",
        ] {
            assert!(is_web_url(good), "{good}");
        }
        for bad in [
            "http://192.168.1.10/list.json",
            "http://nas.example.lan.example.com/x",
            "http://[fd00::1]/x",
            "https://",
            "file:///sdcard/list.json",
            "https://nas.example.lan/a\tb",
        ] {
            assert!(!is_web_url(bad), "{bad}");
        }
        assert!(is_entity("sensor.outside_temperature_2"));
        assert!(!is_entity("sensor.outside.temperature"));
        assert!(!is_entity(".x"));
    }
}
