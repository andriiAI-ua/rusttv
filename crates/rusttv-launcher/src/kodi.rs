//! Kodi's own profiles (PROFILES.md § 9): when Kodi opens from the kids' or
//! the adult's Home, RustTV asks Kodi on this TV to load the profile that
//! goes with it, over Kodi's JSON-RPC. The settings (`kodi.toml` in the
//! launcher's files directory) come from the settings page in a browser.

use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::profile::write_atomic;

/// Kodi's Android package.
const PACKAGE: &str = "org.xbmc.kodi";
/// The settings file's name; there is no file while the feature is off.
const FILE: &str = "kodi.toml";
/// The name Kodi gives its first profile.
pub(crate) const MASTER: &str = "Master user";

/// Kodi's JSON-RPC on this TV. IPv6 only: on the Philips TA5 another app
/// (`org.droidtv.control4UcService`) holds 127.0.0.1:9090, and the lock code
/// must never go to it.
pub(crate) const ADDRESS: SocketAddr = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 9090);

/// Kodi's login screen (`WINDOW_LOGIN_SCREEN`). The master profile is the
/// current one there, but nobody has chosen it.
const LOGIN_SCREEN: i64 = 10029;

/// The largest answer that RustTV reads.
const MAX_ANSWER: usize = 64 * 1024;
const CONNECT_TIME: Duration = Duration::from_secs(1);
const ANSWER_TIME: Duration = Duration::from_secs(3);

/// Whether app `id` (`package/class`) is Kodi.
pub(crate) fn is_kodi(id: &str) -> bool {
    id.split('/').next() == Some(PACKAGE)
}

/// Which Kodi profile goes with which Home.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Settings {
    /// The profile for the adult's Home.
    pub adult: String,
    /// The profile for the kids' Home; it has no lock.
    pub kids: String,
    /// The lock code of the adult's profile. RustTV sends it only to
    /// [`ADDRESS`], after the peer answers as Kodi.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// Never shows the code, so a log line can't hold it.
impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Settings")
            .field("adult", &self.adult)
            .field("kids", &self.kids)
            .field("code", &self.code.as_ref().map(|_| "<hidden>"))
            .finish()
    }
}

impl Settings {
    /// Reads `kodi.toml` in `dir`; `None` while the feature is off.
    ///
    /// # Errors
    /// The file is there but can't be read: the caller can't know the kids'
    /// profile, so it must not trust Kodi's.
    pub(crate) fn load(dir: &Path) -> io::Result<Option<Self>> {
        match fs::read_to_string(dir.join(FILE)) {
            Ok(text) => toml::from_str(&text).map(Some).map_err(io::Error::other),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Writes `kodi.toml` in `dir` atomically.
    pub(crate) fn save(&self, dir: &Path) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        write_atomic(&dir.join(FILE), text.as_bytes())
    }

    /// Turns the feature off: the file goes, and the lock code with it.
    pub(crate) fn remove(dir: &Path) -> io::Result<()> {
        match fs::remove_file(dir.join(FILE)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// Why Kodi isn't known to be in the right profile. The value is the
/// `Strings.kodi-note` kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    /// Kodi's JSON-RPC didn't answer.
    NoAnswer = 0,
    /// Kodi has no profile with that name.
    NoProfile = 1,
    /// Kodi refused to load the profile: a wrong lock code.
    Refused = 2,
    /// Kodi took the request, but never said that the profile is loaded.
    NotConfirmed = 3,
    /// Kodi was opened again before RustTV asked it for anything.
    Cancelled = 4,
}

/// How long RustTV waits for Kodi.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Times {
    /// From opening Kodi to its first answers (a cold start).
    pub start: Duration,
    /// From the request to the loaded profile.
    pub load: Duration,
    /// Between two tries.
    pub poll: Duration,
}

impl Default for Times {
    fn default() -> Self {
        Self {
            start: Duration::from_secs(30),
            load: Duration::from_secs(20),
            poll: Duration::from_millis(200),
        }
    }
}

/// One change of Kodi's profile, for a worker thread.
pub(crate) struct Switch {
    pub address: SocketAddr,
    pub profile: String,
    pub code: Option<String>,
    pub times: Times,
    /// Set when Kodi was opened again: another change takes over.
    pub cancel: Arc<AtomicBool>,
}

/// One change at a time. Kodi must not get a second `Profiles.LoadProfile`
/// while it still works on the first.
static SWITCHING: Mutex<()> = Mutex::new(());

impl Switch {
    /// Waits until Kodi is in [`Self::profile`], and asks Kodi for it once
    /// if it is in another one.
    ///
    /// Once only: when Kodi 21 gets `LoadProfile` for a profile that is
    /// already loaded, it stops its network services and doesn't start them
    /// again. So a change that was asked for is always waited out.
    pub(crate) fn run(&self) -> Result<(), Failure> {
        let _one = SWITCHING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut asked = false;
        let mut failure = Failure::NoAnswer;
        let mut until = Instant::now() + self.times.start;
        loop {
            if !asked && self.cancel.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            let before = asked;
            match self.attempt(&mut asked, &mut failure) {
                Ok(true) => return Ok(()),
                Ok(false) => {}
                Err(CallError::Final(failure)) => return Err(failure),
                // Kodi starts, or restarts its services for the profile.
                Err(CallError::Io(error)) => log::debug!("Kodi: {error}"),
                Err(CallError::Refused) => log::debug!("Kodi refused a request"),
            }
            if asked && !before {
                until = Instant::now() + self.times.load;
            }
            if Instant::now() >= until {
                return Err(failure);
            }
            std::thread::sleep(self.times.poll);
        }
    }

    /// One look at Kodi: true when it is in the profile. Asks for the
    /// profile if that wasn't done yet (`asked`) and nothing plays.
    fn attempt(&self, asked: &mut bool, failure: &mut Failure) -> Result<bool, CallError> {
        let mut kodi = Client::connect(self.address)?;
        kodi.check_name()?;
        *failure = Failure::NotConfirmed;
        let here = same(&kodi.current_profile()?, &self.profile);
        if here && kodi.window()? != LOGIN_SCREEN {
            return Ok(true);
        }
        if *asked {
            return Ok(false);
        }
        if !kodi
            .profiles()?
            .iter()
            .any(|name| same(name, &self.profile))
        {
            return Err(CallError::Final(Failure::NoProfile));
        }
        // Loading a profile doesn't stop what plays: the other profile's
        // video would go on.
        if kodi.stop_players()? {
            return Ok(false);
        }
        // Before the request: an answer that gets lost doesn't mean that
        // Kodi did nothing.
        *asked = true;
        match kodi.load_profile(&self.profile, self.code.as_deref()) {
            Err(CallError::Refused) => Err(CallError::Final(Failure::Refused)),
            Err(error) => Err(error),
            Ok(()) => Ok(false),
        }
    }
}

/// Kodi compares profile names without the case of ASCII letters.
pub(crate) fn same(one: &str, other: &str) -> bool {
    one.eq_ignore_ascii_case(other)
}

enum CallError {
    Io(io::Error),
    /// Kodi answered with an error.
    Refused,
    /// No use in trying again.
    Final(Failure),
}

impl From<io::Error> for CallError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// One connection to Kodi's JSON-RPC over TCP. The messages have no
/// delimiters, and Kodi's notifications come between the answers.
struct Client {
    stream: TcpStream,
    buffer: Vec<u8>,
    id: u64,
}

impl Client {
    fn connect(address: SocketAddr) -> io::Result<Self> {
        let stream = TcpStream::connect_timeout(&address, CONNECT_TIME)?;
        stream.set_write_timeout(Some(ANSWER_TIME))?;
        Ok(Self {
            stream,
            buffer: Vec::new(),
            id: 0,
        })
    }

    fn call(&mut self, method: &str, params: &Value) -> Result<Value, CallError> {
        self.id += 1;
        let request = json!({
            "jsonrpc": "2.0", "id": self.id, "method": method, "params": params,
        });
        self.stream.write_all(request.to_string().as_bytes())?;
        let until = Instant::now() + ANSWER_TIME;
        loop {
            if let Some(mut answer) = self.take_answer()? {
                return match answer.get_mut("result") {
                    Some(result) => Ok(result.take()),
                    None => Err(CallError::Refused),
                };
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::Error::from(ErrorKind::TimedOut).into());
            }
            self.stream.set_read_timeout(Some(left))?;
            let mut chunk = [0; 4096];
            let count = self.stream.read(&mut chunk)?;
            if count == 0 {
                return Err(io::Error::from(ErrorKind::UnexpectedEof).into());
            }
            if self.buffer.len() + count > MAX_ANSWER {
                return Err(io::Error::other("too long an answer").into());
            }
            self.buffer.extend_from_slice(&chunk[..count]);
        }
    }

    /// The answer to the last request, if it is in the buffer; drops the
    /// messages before it.
    fn take_answer(&mut self) -> io::Result<Option<Value>> {
        let mut messages = serde_json::Deserializer::from_slice(&self.buffer).into_iter::<Value>();
        let mut used = 0;
        let mut answer = None;
        while answer.is_none() {
            match messages.next() {
                Some(Ok(message)) => {
                    used = messages.byte_offset();
                    answer = (message.get("id") == Some(&json!(self.id))).then_some(message);
                }
                Some(Err(error)) if !error.is_eof() => return Err(error.into()),
                // Half a message, or none.
                Some(Err(_)) | None => break,
            }
        }
        self.buffer.drain(..used);
        Ok(answer)
    }

    /// Checks that the peer is Kodi, not another app on its port.
    fn check_name(&mut self) -> Result<(), CallError> {
        let app = self.call(
            "Application.GetProperties",
            &json!({ "properties": ["name"] }),
        )?;
        if app["name"] == "Kodi" {
            Ok(())
        } else {
            Err(io::Error::other("another app on Kodi's port").into())
        }
    }

    fn current_profile(&mut self) -> Result<String, CallError> {
        let profile = self.call("Profiles.GetCurrentProfile", &json!({}))?;
        Ok(profile["label"].as_str().unwrap_or_default().to_owned())
    }

    fn profiles(&mut self) -> Result<Vec<String>, CallError> {
        let list = self.call("Profiles.GetProfiles", &json!({}))?;
        Ok(list["profiles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|profile| profile["label"].as_str().map(str::to_owned))
            .collect())
    }

    /// The id of the window that Kodi shows.
    fn window(&mut self) -> Result<i64, CallError> {
        let gui = self.call(
            "GUI.GetProperties",
            &json!({ "properties": ["currentwindow"] }),
        )?;
        Ok(gui["currentwindow"]["id"].as_i64().unwrap_or_default())
    }

    /// Stops what plays; returns whether something played.
    fn stop_players(&mut self) -> Result<bool, CallError> {
        let players = self.call("Player.GetActivePlayers", &json!({}))?;
        let ids: Vec<i64> = players
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|player| player["playerid"].as_i64())
            .collect();
        for id in &ids {
            match self.call("Player.Stop", &json!({ "playerid": id })) {
                // It ended by itself in between.
                Ok(_) | Err(CallError::Refused) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(!ids.is_empty())
    }

    fn load_profile(&mut self, profile: &str, code: Option<&str>) -> Result<(), CallError> {
        let mut params = json!({ "profile": profile, "prompt": false });
        if let Some(code) = code {
            params["password"] = json!({ "value": code, "encryption": "none" });
        }
        self.call("Profiles.LoadProfile", &params).map(drop)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Short waits, for the fake Kodi.
    pub(crate) const FAST: Times = Times {
        start: Duration::from_millis(1500),
        load: Duration::from_millis(1500),
        poll: Duration::from_millis(5),
    };

    /// A Kodi that answers as Kodi 21.2 does (checked against the real one,
    /// PROFILES.md § 9).
    #[derive(Debug, Clone)]
    pub(crate) struct FakeKodi {
        pub name: &'static str,
        pub current: String,
        pub window: i64,
        pub playing: bool,
        /// The profiles and their lock codes; the first is the master.
        pub profiles: Vec<(&'static str, Option<&'static str>)>,
        /// Takes `LoadProfile`, but never loads the profile.
        pub stuck: bool,
        /// Every request's method, and the password of a `LoadProfile`.
        pub seen: Vec<String>,
        /// The network services stopped for good.
        pub dead: bool,
    }

    impl Default for FakeKodi {
        fn default() -> Self {
            Self {
                name: "Kodi",
                current: MASTER.to_owned(),
                window: 10000,
                playing: false,
                profiles: vec![(MASTER, Some("4321")), ("Діти", None)],
                stuck: false,
                seen: Vec::new(),
                dead: false,
            }
        }
    }

    impl FakeKodi {
        /// Serves on a free port until the test ends.
        pub(crate) fn serve(self) -> (SocketAddr, Arc<Mutex<Self>>) {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let address = listener.local_addr().unwrap();
            let kodi = Arc::new(Mutex::new(self));
            let served = Arc::clone(&kodi);
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if served.lock().unwrap().dead {
                        return;
                    }
                    Self::talk(&served, stream.unwrap());
                }
            });
            (address, kodi)
        }

        fn talk(kodi: &Mutex<Self>, mut stream: TcpStream) {
            let requests =
                serde_json::Deserializer::from_reader(stream.try_clone().unwrap()).into_iter();
            for request in requests {
                let Ok(request): Result<Value, _> = request else {
                    return;
                };
                let (result, restart) = kodi.lock().unwrap().answer(&request);
                let answer = match result {
                    Some(result) => {
                        json!({ "id": request["id"], "jsonrpc": "2.0", "result": result })
                    }
                    None => json!({ "id": request["id"], "jsonrpc": "2.0",
                        "error": { "code": -32602, "message": "Invalid params." } }),
                };
                // A notification first, and the answer in two pieces.
                let text = format!(
                    r#"{{"jsonrpc":"2.0","method":"GUI.OnScreensaverDeactivated","params":{{}}}}{answer}"#
                );
                let (one, two) = text.as_bytes().split_at(text.len() - 9);
                stream.write_all(one).unwrap();
                std::thread::sleep(Duration::from_millis(1));
                stream.write_all(two).unwrap();
                if restart {
                    return;
                }
            }
        }

        /// The result (`None`: refused), and whether the services restart.
        fn answer(&mut self, request: &Value) -> (Option<Value>, bool) {
            let method = request["method"].as_str().unwrap();
            let params = &request["params"];
            let mut seen = method.to_owned();
            if let Some(code) = params["password"]["value"].as_str() {
                seen = format!("{seen} {code}");
            }
            self.seen.push(seen);
            let result = match method {
                "Application.GetProperties" => json!({ "name": self.name }),
                "Profiles.GetCurrentProfile" => json!({ "label": self.current }),
                "Profiles.GetProfiles" => json!({ "profiles": self.profiles.iter()
                    .map(|(name, _)| json!({ "label": name })).collect::<Vec<_>>() }),
                "GUI.GetProperties" => json!({ "currentwindow": { "id": self.window } }),
                "Player.GetActivePlayers" if self.playing => json!([{ "playerid": 1 }]),
                "Player.GetActivePlayers" => json!([]),
                "Player.Stop" => {
                    self.playing = false;
                    json!("OK")
                }
                "Profiles.LoadProfile" => {
                    let asked = params["profile"].as_str().unwrap();
                    let Some((name, lock)) =
                        self.profiles.iter().find(|(name, _)| same(name, asked))
                    else {
                        return (None, false);
                    };
                    if lock.is_some() && params["password"]["value"].as_str() != *lock {
                        return (None, false);
                    }
                    if self.stuck {
                        return (Some(json!("OK")), true);
                    }
                    // The trap that `Switch::run` avoids.
                    self.dead = self.current == *name && self.window != LOGIN_SCREEN;
                    self.current = (*name).to_owned();
                    self.window = 10000;
                    return (Some(json!("OK")), true);
                }
                _ => return (None, false),
            };
            (Some(result), false)
        }

        pub(crate) fn loads(kodi: &Mutex<Self>) -> Vec<String> {
            let seen = kodi.lock().unwrap().seen.clone();
            seen.into_iter()
                .filter(|seen| seen.starts_with("Profiles.LoadProfile"))
                .collect()
        }
    }

    fn switch(address: SocketAddr, profile: &str, code: Option<&str>) -> Switch {
        Switch {
            address,
            profile: profile.to_owned(),
            code: code.map(str::to_owned),
            times: FAST,
            cancel: Arc::default(),
        }
    }

    #[test]
    fn kodi_is_known_by_its_package() {
        assert!(is_kodi("org.xbmc.kodi/.Splash"));
        assert!(!is_kodi("org.xbmc.kodi.other/.Splash"));
    }

    #[test]
    fn the_file_is_there_only_while_the_feature_is_on() {
        let dir = std::env::temp_dir().join(format!("rusttv-kodi-file-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(Settings::load(&dir).unwrap(), None);
        Settings::remove(&dir).unwrap();
        let settings = Settings {
            adult: MASTER.to_owned(),
            kids: "Діти".to_owned(),
            code: Some("4321".to_owned()),
        };
        settings.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir).unwrap(), Some(settings.clone()));
        assert!(!format!("{settings:?}").contains("4321"));
        fs::write(dir.join(FILE), "adult = ").unwrap();
        assert!(Settings::load(&dir).is_err(), "damaged isn't off");
        Settings::remove(&dir).unwrap();
        assert_eq!(Settings::load(&dir).unwrap(), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_kids_profile_is_loaded_once_without_a_code() {
        let (address, kodi) = FakeKodi {
            playing: true,
            ..FakeKodi::default()
        }
        .serve();
        assert_eq!(switch(address, "Діти", None).run(), Ok(()));
        assert_eq!(switch(address, "Діти", None).run(), Ok(()), "already there");
        assert_eq!(FakeKodi::loads(&kodi), ["Profiles.LoadProfile"]);
        let kodi = kodi.lock().unwrap();
        assert!(!kodi.dead && !kodi.playing);
        assert_eq!(kodi.current, "Діти");
    }

    #[test]
    fn the_adults_profile_needs_its_code() {
        let kids = || FakeKodi {
            current: "Діти".to_owned(),
            ..FakeKodi::default()
        };
        let (address, kodi) = kids().serve();
        assert_eq!(
            switch(address, "Master User", Some("0000")).run(),
            Err(Failure::Refused)
        );
        assert_eq!(switch(address, "Master User", Some("4321")).run(), Ok(()));
        assert_eq!(kodi.lock().unwrap().current, MASTER);
        let (address, _) = kids().serve();
        assert_eq!(switch(address, MASTER, None).run(), Err(Failure::Refused));
    }

    #[test]
    fn the_login_screen_is_not_the_masters_profile() {
        let (address, kodi) = FakeKodi {
            window: LOGIN_SCREEN,
            ..FakeKodi::default()
        }
        .serve();
        assert_eq!(switch(address, MASTER, Some("4321")).run(), Ok(()));
        assert_eq!(FakeKodi::loads(&kodi), ["Profiles.LoadProfile 4321"]);
        assert!(!kodi.lock().unwrap().dead);
    }

    #[test]
    fn a_profile_that_isnt_there_or_never_loads_is_a_failure() {
        let (address, kodi) = FakeKodi::default().serve();
        assert_eq!(switch(address, "Kids", None).run(), Err(Failure::NoProfile));
        assert!(FakeKodi::loads(&kodi).is_empty());
        let (address, kodi) = FakeKodi {
            stuck: true,
            ..FakeKodi::default()
        }
        .serve();
        let mut asked = switch(address, "Діти", None);
        asked.times.load = Duration::from_millis(100);
        assert_eq!(asked.run(), Err(Failure::NotConfirmed));
        assert_eq!(FakeKodi::loads(&kodi).len(), 1, "never asked again");
    }

    #[test]
    fn another_app_on_the_port_never_gets_the_code() {
        let (address, other) = FakeKodi {
            name: "Control4",
            ..FakeKodi::default()
        }
        .serve();
        let mut asked = switch(address, "Діти", Some("4321"));
        asked.times.start = Duration::from_millis(100);
        assert_eq!(asked.run(), Err(Failure::NoAnswer));
        let seen = other.lock().unwrap().seen.clone();
        assert!(seen.iter().all(|seen| seen == "Application.GetProperties"));
    }

    #[test]
    fn nobody_answers_or_another_change_takes_over() {
        // A port that was free a moment ago.
        let address = TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap();
        let mut asked = switch(address, "Діти", None);
        asked.times.start = Duration::from_millis(50);
        assert_eq!(asked.run(), Err(Failure::NoAnswer));
        asked.cancel.store(true, Ordering::Relaxed);
        assert_eq!(asked.run(), Err(Failure::Cancelled));
    }

    /// Against a real Kodi: `RUSTTV_KODI=[::1]:9090`, with the profiles
    /// "Master user" (code 4321) and "Діти". Skipped without it.
    #[test]
    fn a_real_kodi_changes_its_profile() {
        let Ok(address) = std::env::var("RUSTTV_KODI") else {
            return;
        };
        let address = address.parse().unwrap();
        let timed = |profile: &str, code: Option<&str>| {
            let mut asked = switch(address, profile, code);
            asked.times = Times::default();
            let start = Instant::now();
            let result = asked.run();
            println!("{profile}: {result:?} after {:?}", start.elapsed());
            result
        };
        assert_eq!(timed("Діти", None), Ok(()));
        assert_eq!(timed("Діти", None), Ok(()));
        assert_eq!(timed(MASTER, Some("0000")), Err(Failure::Refused));
        assert_eq!(timed(MASTER, Some("4321")), Ok(()));
        assert_eq!(timed(MASTER, Some("4321")), Ok(()));
        assert_eq!(timed("Kids", None), Err(Failure::NoProfile));
        assert_eq!(timed("Діти", None), Ok(()));
    }
}
