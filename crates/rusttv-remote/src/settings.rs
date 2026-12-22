//! The settings page in a browser (PROFILES.md § 8): its requests and the
//! launcher's answers. The listener checks each request (size, origin,
//! session) and hands it to the launcher, which owns every setting and the
//! adult PIN; it keeps only the sessions.

use std::ops::RangeInclusive;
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
    /// The kids' profile: on or off, its apps and the limits of each day
    /// of the week, Monday first (none: keep them), and whether SmartTube
    /// opens in place of YouTube there (none: keep it).
    Kids {
        on: bool,
        apps: Vec<String>,
        #[serde(default)]
        days: Option<[DayLimits; 7]>,
        #[serde(default)]
        smarttube: Option<bool>,
    },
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
        /// The weather from Home Assistant; none: no weather.
        #[serde(default)]
        weather: Option<WeatherSettings>,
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
            && self.token.as_deref().is_none_or(|token| {
                !token.is_empty()
                    && token.len() <= MAX_TOKEN
                    && token.bytes().all(|b| b.is_ascii_graphic())
            })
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
            Self::Logout {}
            | Self::State {}
            | Self::Csr {}
            | Self::Dream { .. }
            | Self::Kodi { on: false, .. } => true,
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

    /// Whether it carries a secret other than the PIN (Home Assistant's
    /// token, Kodi's lock code), which the listener accepts only over TLS.
    pub fn carries_secret(&self) -> bool {
        matches!(
            self,
            Self::Screensaver {
                weather: Some(WeatherSettings { token: Some(_), .. }),
                ..
            } | Self::Kodi { code: Some(_), .. }
        )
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
                smarttube: None
            },
            "a page without the days: they stay as they are"
        );
        let mut days = [DayLimits::default(); 7];
        days[0].minutes = 90;
        days[6].hours = Some([1200, 420]);
        assert_eq!(
            Request::parse(
                br#"{"op":"kids","on":true,"apps":[],"smarttube":true,"days":[{"minutes":90},{},{},{},{},{},{"minutes":0,"hours":[1200,420]}]}"#
            )
            .unwrap(),
            Request::Kids {
                on: true,
                apps: Vec::new(),
                days: Some(days),
                smarttube: Some(true)
            },
            "Monday first; hours past midnight"
        );
        assert!(Request::parse(&vec![b' '; MAX_BODY + 1]).is_err());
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
        assert_eq!(lists, &["http://nas.example.lan/photos/list.json".to_owned()]);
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
