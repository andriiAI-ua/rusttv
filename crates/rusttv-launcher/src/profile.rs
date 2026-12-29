//! Profiles and the adult PIN (PROFILES.md): the stored choices, the PIN
//! and recovery code check, the lockout after wrong entries, and the gate
//! (choose a profile, type the PIN). No UI or platform code: ui/gate_view.rs
//! draws the gate and routes keys to it.
//!
//! The PIN and the recovery code are kept only as salted PBKDF2-HMAC-SHA256
//! hashes, in the launcher's private files and never in History, so they
//! don't leave the TV with a history sync.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use hmac::{Hmac, KeyInit, Mac};
use rusttv_history::stage::Moment;
use rusttv_remote::settings::Blink;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::model::Input;
use crate::review::Arrow;

/// Digits in the adult PIN.
pub(crate) const PIN_LENGTH: usize = 4;

/// Digits in the recovery code.
pub(crate) const RECOVERY_LENGTH: usize = 12;

/// PBKDF2 rounds for a new hash. A 4-digit PIN can't resist a search of
/// its hash, so the private files are the real guard; this makes each
/// guess cost about 20–40 ms on a TV.
const ROUNDS: u32 = 20_000;

/// Random bytes in a salt.
const SALT_BYTES: usize = 16;

/// Wrong entries in a row before the gate locks.
pub(crate) const WRONG_TRIES: u32 = 5;

/// The first lockout; each further one doubles, up to [`LONGEST_LOCKOUT_MS`].
const FIRST_LOCKOUT_MS: u64 = 60 * 1000;

/// The longest lockout.
const LONGEST_LOCKOUT_MS: u64 = 24 * 60 * 60 * 1000;

/// How long a PIN reset asked for from the computer stays open (TV uptime).
pub(crate) const RESET_VALID_MS: u64 = 15 * 60 * 1000;

/// The profiles' settings, next to `order.toml`.
const SETTINGS_FILE: &str = "profiles.toml";

/// The lockout state.
const LOCKOUT_FILE: &str = "pin-lockout.toml";

/// A PIN reset the computer asked for (the history door writes it).
pub(crate) const RESET_FILE: &str = "pin-reset.toml";

/// Today's time in the kids' profile (PROFILES.md § 2a).
const TIME_FILE: &str = "kids-time.toml";

/// The longest daily limit, in minutes.
pub(crate) const MAX_KIDS_MINUTES: u32 = 24 * 60;

/// Every day until an adult sets the days on the browser page (owner
/// decision 2026-12-22): 1 hour, from 8:00 to 20:00.
pub(crate) const DEFAULT_KIDS_DAY: KidsDay = KidsDay {
    minutes: 60,
    hours: Some(Hours::new(8 * 60, 20 * 60)),
};

/// How the signs before the end blink until an adult sets them on the browser
/// page, for [`KidsWarning::ALL`]: a second for each blink, and a countdown
/// that doesn't blink.
const DEFAULT_SIGNS: [Blink; 3] = [
    Blink {
        times: 30,
        seconds: 30,
    },
    Blink {
        times: 15,
        seconds: 15,
    },
    Blink {
        times: 0,
        seconds: 15,
    },
];

/// What the adult PIN adds when the kids' time is up, in minutes.
pub(crate) const MORE_MINUTES: [u32; 2] = [15, 30];

/// When an adult's lock of the kids' profile ends by itself: 5:00 in the
/// morning, so a lock late in the evening holds past midnight.
const LOCK_ENDS_MS: i64 = 5 * 60 * 60 * 1000;

/// Counted time is written to [`TIME_FILE`] at least this often.
const SAVE_EVERY_MS: u64 = 60 * 1000;

/// Milliseconds in a day.
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// The kids' allowed hours, in minutes after local midnight. An `until`
/// before the `from` runs past midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Hours {
    pub from: u16,
    pub until: u16,
}

impl Hours {
    pub(crate) const fn new(from: u16, until: u16) -> Self {
        Self { from, until }
    }

    /// Whether both ends are inside a day and differ.
    pub fn valid(self) -> bool {
        self.from < 24 * 60 && self.until < 24 * 60 && self.from != self.until
    }

    /// Milliseconds from `ms` after local midnight to the end of the hours;
    /// 0 outside them.
    pub fn left_ms(self, ms: u64) -> u64 {
        let from = u64::from(self.from) * 60_000;
        let until = u64::from(self.until) * 60_000;
        let ms = ms % DAY_MS;
        if from <= until {
            if (from..until).contains(&ms) {
                until - ms
            } else {
                0
            }
        } else if ms >= from {
            DAY_MS - ms + until
        } else {
            until.saturating_sub(ms)
        }
    }
}

/// One day's limits for the kids.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct KidsDay {
    /// The daily limit in minutes; 0 is no limit.
    #[serde(default)]
    pub minutes: u32,
    /// The allowed hours; `None` is any time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hours: Option<Hours>,
}

impl KidsDay {
    /// Whether the day has a limit or hours.
    pub fn limited(self) -> bool {
        self.minutes > 0 || self.hours.is_some()
    }

    /// The day within the bounds: a limit up to [`MAX_KIDS_MINUTES`], and
    /// hours only when they are valid.
    fn checked(self) -> Self {
        Self {
            minutes: self.minutes.min(MAX_KIDS_MINUTES),
            hours: self.hours.filter(|hours| hours.valid()),
        }
    }
}

/// The TV's local clock: the day (days since 1970-01-01 in the local time
/// zone) and the time of day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct LocalTime {
    pub day: i64,
    /// Milliseconds after local midnight.
    pub ms: u64,
}

impl LocalTime {
    /// The day of the week: 0 is Monday, 6 is Sunday.
    pub fn weekday(self) -> usize {
        // 1970-01-01 was a Thursday.
        usize::try_from((self.day + 3).rem_euclid(7)).unwrap_or(0)
    }

    /// Milliseconds since 1970-01-01 in the TV's local time.
    pub fn absolute(self) -> i64 {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        self.day
            .saturating_mul(DAY)
            .saturating_add(i64::try_from(self.ms).unwrap_or(0))
    }

    /// From Unix milliseconds and the time zone's offset from UTC.
    pub fn new(unix_ms: i64, offset_secs: i32) -> Self {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        let local = unix_ms.saturating_add(i64::from(offset_secs) * 1000);
        Self {
            day: local.div_euclid(DAY),
            ms: u64::try_from(local.rem_euclid(DAY)).unwrap_or(0),
        }
    }
}

/// An adult's lock of the kids' profile, from the settings page (PROFILES.md
/// § 2b): both ends as [`LocalTime::absolute`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KidsLock {
    from_ms: i64,
    until_ms: i64,
}

impl KidsLock {
    /// A lock that starts `minutes` after `now`.
    fn after(minutes: u32, now: LocalTime) -> Self {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        let from_ms = now
            .absolute()
            .saturating_add(i64::from(minutes).saturating_mul(60_000));
        let morning = from_ms - from_ms.rem_euclid(DAY) + LOCK_ENDS_MS;
        Self {
            from_ms,
            until_ms: if morning > from_ms {
                morning
            } else {
                morning + DAY
            },
        }
    }

    /// The time until it starts; 0 while it holds, `None` after its end.
    fn left_ms(self, now: LocalTime) -> Option<u64> {
        let now = now.absolute();
        (now < self.until_ms).then(|| u64::try_from(self.from_ms - now).unwrap_or(0))
    }
}

/// Today's time in the kids' profile (`kids-time.toml`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KidsTime {
    /// The local day it is for; another day starts from nothing.
    day: i64,
    /// Time used today within the limit and the hours, or on a day without
    /// them.
    used_ms: u64,
    /// Time used today of what an adult added.
    #[serde(default)]
    extra_ms: u64,
    /// Time an adult added and not used yet.
    more_ms: u64,
    /// An adult's lock. It doesn't end with the day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lock: Option<KidsLock>,
}

impl KidsTime {
    fn read(dir: &Path) -> Self {
        fs::read_to_string(dir.join(TIME_FILE))
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// This time on `day`.
    fn on(self, day: i64) -> Self {
        if self.day == day {
            self
        } else {
            Self {
                day,
                lock: self.lock,
                ..Self::default()
            }
        }
    }
}

/// How the TV says that the kids' time ends soon, from the first sign to the
/// last (owner decision 2026-12-28).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum KidsWarning {
    /// 5 minutes: a yellow lock.
    Yellow,
    /// 1 minute: a red lock.
    Red,
    /// 15 seconds: a countdown.
    Countdown,
}

impl KidsWarning {
    const ALL: [Self; 3] = [Self::Yellow, Self::Red, Self::Countdown];

    /// It shows when this much time is left.
    pub const fn left_ms(self) -> u64 {
        match self {
            Self::Yellow => 5 * 60_000,
            Self::Red => 60_000,
            Self::Countdown => 15_000,
        }
    }

    /// The sign for `left` milliseconds; `None` while more is left.
    fn at(left: u64) -> Option<Self> {
        Self::ALL
            .into_iter()
            .rev()
            .find(|warning| left <= warning.left_ms())
    }
}

/// What counting the kids' time found ([`Gate::count_kids`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KidsClock {
    /// Time is left, or nothing ends today.
    Running,
    /// The time ends soon: show this sign (once).
    Warn(KidsWarning),
    /// The time is up: the session closed.
    Over,
}

/// The stored choices (`profiles.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    /// The kids' profile is on: the profile choice shows first.
    #[serde(default)]
    pub kids: bool,
    /// Apps the kids' profile shows (component names).
    #[serde(default)]
    pub kids_apps: BTreeSet<String>,
    /// "Ask on every return to Home" of older versions. The profile now
    /// stays until the launcher starts again or the TV sleeps (PROFILES.md
    /// § 1), so the key is read and dropped.
    #[serde(default, rename = "every_return", skip_serializing)]
    pub _every_return: Dropped,
    /// The adult PIN; `None` while PIN protection is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<Secret>,
    /// The recovery code, set with the PIN.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<Secret>,
    /// The TV's name on the network: `<name>.local` (mDNS) and the
    /// certificate's `<name>.lan` (PROFILES.md § 8).
    #[serde(default = "default_name")]
    pub network_name: String,
    /// The settings page in a browser is on (it needs the PIN).
    #[serde(default)]
    pub web: bool,
    /// An adult set every day to no limit and any time. Without this mark
    /// such days are from a version that had no default, so
    /// [`Settings::load`] gives them [`DEFAULT_KIDS_DAY`]. It is written
    /// only while it is on: an older version can't read a file with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kids_unlimited: bool,
    /// In the kids' profile SmartTube opens in place of YouTube
    /// (PROFILES.md § 11). Written only while it is on, as
    /// `kids_unlimited`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kids_smarttube: bool,
    /// How the signs before the end blink, for [`KidsWarning::ALL`]
    /// (PROFILES.md § 2a). Written only when they aren't the default, as
    /// `kids_unlimited`.
    #[serde(default = "default_signs", skip_serializing_if = "is_default_signs")]
    pub kids_signs: [Blink; 3],
    /// The kids' limit and hours for each day of the week, Monday first
    /// (PROFILES.md § 2a).
    #[serde(default)]
    pub kids_days: [KidsDay; 7],
}

/// A key that an older version wrote. Any value is read and dropped, so
/// the old file loads with `deny_unknown_fields`; saving leaves it out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Dropped;

impl<'de> Deserialize<'de> for Dropped {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        serde::de::IgnoredAny::deserialize(deserializer)?;
        Ok(Self)
    }
}

/// The network name until the person picks one.
pub(crate) const DEFAULT_NAME: &str = "rusttv";

fn default_name() -> String {
    DEFAULT_NAME.to_owned()
}

fn default_signs() -> [Blink; 3] {
    DEFAULT_SIGNS
}

fn is_default_signs(signs: &[Blink; 3]) -> bool {
    *signs == DEFAULT_SIGNS
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            kids: false,
            kids_apps: BTreeSet::new(),
            _every_return: Dropped,
            pin: None,
            recovery: None,
            network_name: default_name(),
            web: false,
            kids_unlimited: false,
            kids_smarttube: false,
            kids_signs: DEFAULT_SIGNS,
            kids_days: [DEFAULT_KIDS_DAY; 7],
        }
    }
}

impl Settings {
    /// Reads `profiles.toml` in `dir`. A missing file is the default (no
    /// profiles, no PIN). A file that can't be read or parsed is kept as
    /// `.bak` and the default is used, as for `order.toml`; only the
    /// launcher can write the file (private storage).
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(SETTINGS_FILE);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Self::default(),
            Err(error) => {
                log::warn!("reading {} failed: {error}", path.display());
                set_aside(&path);
                return Self::default();
            }
        };
        let mut settings: Self = toml::from_str(&text).unwrap_or_else(|error| {
            log::warn!("ignoring {}: {error}", path.display());
            set_aside(&path);
            Self::default()
        });
        if !settings.kids_unlimited && !settings.kids_limited() {
            settings.kids_days = [DEFAULT_KIDS_DAY; 7];
        }
        settings
    }

    /// Writes `profiles.toml` in `dir` atomically.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        write_atomic(&dir.join(SETTINGS_FILE), text.as_bytes())
    }

    /// Whether the gate guards Home: the kids' profile or a PIN is on.
    pub fn guarded(&self) -> bool {
        self.kids || self.pin.is_some()
    }

    /// The kids' limits on `weekday` (0 is Monday).
    pub fn kids_day(&self, weekday: usize) -> KidsDay {
        self.kids_days.get(weekday).copied().unwrap_or_default()
    }

    /// How the sign for `warning` blinks.
    pub fn kids_sign(&self, warning: KidsWarning) -> Blink {
        let [yellow, red, countdown] = self.kids_signs;
        match warning {
            KidsWarning::Yellow => yellow,
            KidsWarning::Red => red,
            KidsWarning::Countdown => countdown,
        }
    }

    /// Whether any day has a limit or hours.
    pub fn kids_limited(&self) -> bool {
        self.kids_days.iter().any(|day| day.limited())
    }
}

fn set_aside(path: &Path) {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".bak");
    if let Err(error) = fs::rename(path, PathBuf::from(backup)) {
        log::warn!("keeping {} failed: {error}", path.display());
    }
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let mut file = fs::File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&temporary, path)
}

/// A salted PBKDF2-HMAC-SHA256 hash of a PIN or recovery code.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Secret {
    /// The salt, hex.
    salt: String,
    /// The hash, hex.
    hash: String,
    /// PBKDF2 rounds.
    rounds: u32,
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never log a hash.
        f.write_str("Secret(..)")
    }
}

impl Secret {
    /// The hash for the settings page's copy on the NAS, which checks the same
    /// PIN while the TV is off (NAS_PAGE.md § 5).
    pub fn for_nas(&self) -> serde_json::Value {
        serde_json::json!({ "salt": self.salt, "hash": self.hash, "rounds": self.rounds })
    }

    /// Hashes `digits` with a new random salt; `None` if the OS has no
    /// random source.
    pub fn new(digits: &str) -> Option<Self> {
        let mut salt = [0; SALT_BYTES];
        getrandom::fill(&mut salt).ok()?;
        Some(Self::with_salt(digits, &salt, ROUNDS))
    }

    fn with_salt(digits: &str, salt: &[u8], rounds: u32) -> Self {
        Self {
            salt: hex(salt),
            hash: hex(&pbkdf2(digits.as_bytes(), salt, rounds)),
            rounds,
        }
    }

    /// Whether `digits` match, compared in constant time.
    pub fn matches(&self, digits: &str) -> bool {
        let (Some(salt), Some(stored)) = (unhex(&self.salt), unhex(&self.hash)) else {
            return false;
        };
        let rounds = self.rounds.clamp(1, 10 * ROUNDS);
        let made = pbkdf2(digits.as_bytes(), &salt, rounds);
        stored.len() == made.len()
            && stored
                .iter()
                .zip(made)
                .fold(0, |difference, (a, b)| difference | (a ^ b))
                == 0
    }
}

/// PBKDF2-HMAC-SHA256 (RFC 8018) with one 32-byte block of output.
fn pbkdf2(password: &[u8], salt: &[u8], rounds: u32) -> [u8; 32] {
    let mac = |data: &[&[u8]]| -> [u8; 32] {
        // HMAC accepts a key of any length.
        let Ok(mut mac) = <Hmac<Sha256> as KeyInit>::new_from_slice(password) else {
            return [0; 32];
        };
        for part in data {
            mac.update(part);
        }
        mac.finalize().into_bytes().into()
    };
    let mut block = mac(&[salt, &1u32.to_be_bytes()]);
    let mut out = block;
    for _ in 1..rounds {
        block = mac(&[&block]);
        for (byte, next) in out.iter_mut().zip(block) {
            *byte ^= next;
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

/// A new recovery code: [`RECOVERY_LENGTH`] random digits; `None` if the
/// OS has no random source.
pub(crate) fn new_recovery_code() -> Option<String> {
    const SPACE: u64 = 1_000_000_000_000;
    // The largest multiple of SPACE below 2^64: draws above it would make
    // low codes more likely.
    const LIMIT: u64 = u64::MAX - u64::MAX % SPACE;
    loop {
        let mut bytes = [0; 8];
        getrandom::fill(&mut bytes).ok()?;
        let value = u64::from_le_bytes(bytes);
        if value < LIMIT {
            return Some(format!("{:012}", value % SPACE));
        }
    }
}

/// The lockout state (`pin-lockout.toml`): it runs down only while the TV
/// runs, and survives restarts and reboots.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LockoutFile {
    wrong_in_row: u32,
    lockouts: u32,
    remaining_ms: u64,
    boot: u64,
    at_ms: u64,
}

impl LockoutFile {
    fn read(dir: &Path) -> Self {
        fs::read_to_string(dir.join(LOCKOUT_FILE))
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Time left now: uptime counts; time while the TV was off doesn't.
    fn remaining(&self, now: Moment) -> u64 {
        let ran = if self.boot == now.boot {
            now.ms.saturating_sub(self.at_ms)
        } else {
            now.ms
        };
        self.remaining_ms.saturating_sub(ran)
    }
}

/// The wrong-entry lockout over the PIN, the recovery code and the
/// computer reset's arrows. Kept in memory too, so a file that can't be
/// written doesn't give unlimited tries until a restart.
#[derive(Debug, Clone, Default)]
pub(crate) struct Lockout {
    dir: Option<PathBuf>,
    state: LockoutFile,
}

impl Lockout {
    fn open(dir: Option<PathBuf>) -> Self {
        let state = dir.as_deref().map(LockoutFile::read).unwrap_or_default();
        Self { dir, state }
    }

    /// Milliseconds the gate stays locked; 0 when it is open.
    pub fn locked_ms(&self, now: Moment) -> u64 {
        self.state.remaining(now)
    }

    /// A wrong entry: returns the tries left before a lockout (0 when one
    /// started).
    fn wrong(&mut self, now: Moment) -> u32 {
        let state = &mut self.state;
        state.remaining_ms = state.remaining(now);
        state.boot = now.boot;
        state.at_ms = now.ms;
        state.wrong_in_row += 1;
        let left = WRONG_TRIES.saturating_sub(state.wrong_in_row);
        if left == 0 {
            state.wrong_in_row = 0;
            state.remaining_ms = FIRST_LOCKOUT_MS
                .saturating_mul(1 << state.lockouts.min(20))
                .min(LONGEST_LOCKOUT_MS);
            state.lockouts = state.lockouts.saturating_add(1);
        }
        self.write();
        left
    }

    /// A right entry clears the count.
    fn right(&mut self) {
        self.state = LockoutFile::default();
        if let Some(dir) = &self.dir {
            match fs::remove_file(dir.join(LOCKOUT_FILE)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    log::warn!("clearing the PIN lockout failed: {error}");
                }
                _ => {}
            }
        }
    }

    fn write(&self) {
        let Some(dir) = &self.dir else {
            return;
        };
        let written = toml::to_string(&self.state)
            .map_err(io::Error::other)
            .and_then(|text| write_atomic(&dir.join(LOCKOUT_FILE), text.as_bytes()));
        if let Err(error) = written {
            log::warn!("saving the PIN lockout failed: {error}");
        }
    }
}

/// A PIN reset from the computer (`pin-reset.toml`): when it was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResetFile {
    boot: u64,
    ms: u64,
}

/// Records a PIN reset the computer asked for (the history thread, on the
/// door's `pin_reset` message). It is open for [`RESET_VALID_MS`] of
/// uptime, in this boot only.
pub(crate) fn ask_reset(dir: &Path, now: Moment) -> io::Result<()> {
    let text = toml::to_string(&ResetFile {
        boot: now.boot,
        ms: now.ms,
    })
    .map_err(io::Error::other)?;
    write_atomic(&dir.join(RESET_FILE), text.as_bytes())
}

/// Whether a PIN reset from the computer is open now.
fn reset_open(dir: &Path, now: Moment) -> bool {
    fs::read_to_string(dir.join(RESET_FILE))
        .ok()
        .and_then(|text| toml::from_str::<ResetFile>(&text).ok())
        .is_some_and(|asked| {
            asked.boot == now.boot && now.ms.saturating_sub(asked.ms) <= RESET_VALID_MS
        })
}

fn clear_reset(dir: &Path) {
    match fs::remove_file(dir.join(RESET_FILE)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            log::warn!("clearing the PIN reset failed: {error}");
        }
        _ => {}
    }
}

/// Who uses the TV now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Session {
    /// Every app and Settings.
    Adult,
    /// Only the kids' apps.
    Kids,
}

/// A change in Settings that needs the current PIN first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Guarded {
    /// Turn PIN protection off.
    TurnOff,
    /// Change the PIN.
    Change,
    /// Make a new recovery code.
    NewCode,
}

/// What the PIN wheel is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// The adult PIN, to open the adult profile.
    Unlock,
    /// The recovery code, in place of a forgotten PIN.
    Recover,
    /// The current PIN, before a change in Settings.
    Check(Guarded),
    /// A new PIN; `recovered` after a recovery or a computer reset.
    New { recovered: bool },
    /// The new PIN again.
    Repeat { first: String, recovered: bool },
    /// The adult PIN, to add this many minutes to the kids' time.
    More(u32),
}

/// The focus of the first extra row ([`Extra`]). Focus 0–2 is a row of the
/// wheel: 1 2 3, 4 5 6, then 7 8 9 with 0 on Down.
pub(crate) const FIRST_EXTRA: usize = 3;

/// An extra row above the wheel's rows (only when unlocking).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Extra {
    /// Type the recovery code instead.
    Forgot,
    /// Accept the PIN reset the computer asked for.
    Computer,
    /// Add this many minutes to the kids' time instead: the kids' time is up,
    /// and an adult is at the TV.
    More(u32),
}

/// The PIN wheel, as on Google TV: it shows one row of digits at a time.
/// Left, OK and Right on the remote type the row's left, middle and right
/// digit; Up and Down change the row. On the 7 8 9 row, Down types 0. The
/// screen shows only the row, so a person who sees the screen doesn't see
/// the digit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pad {
    pub step: Step,
    /// The digits typed so far.
    pub digits: String,
    /// The focused row: 0–2 a row of the wheel, or [`FIRST_EXTRA`] + an
    /// index of [`Gate::extras`].
    pub focus: usize,
}

impl Pad {
    fn new(step: Step) -> Self {
        Self {
            step,
            digits: String::new(),
            // On 1 2 3, the top row.
            focus: 0,
        }
    }

    /// How many digits the step takes.
    pub fn length(&self) -> usize {
        match self.step {
            Step::Recover => RECOVERY_LENGTH,
            _ => PIN_LENGTH,
        }
    }
}

/// What the gate shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Screen {
    /// Choose a profile; `adult` has focus, else Kids.
    Choose { adult: bool },
    /// The PIN wheel.
    Pad(Pad),
    /// The computer's PIN reset: press these arrows on the remote.
    Arrows { code: [Arrow; 4], entered: usize },
    /// The new recovery code, shown once.
    Code(String),
    /// The kids' time is up (PROFILES.md § 2c): OK asks an adult for more,
    /// any other key opens the PIN wheel.
    TimeUp,
}

/// The line under the gate's title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Note {
    None,
    /// Wrong; this many tries left before a lockout.
    Wrong(u32),
    /// Locked for this many ms.
    Locked(u64),
    /// The two new PINs differ.
    Mismatch,
    /// Unlocked with the recovery code or the computer: set a new PIN.
    Recovered,
    /// Saving failed; the change holds until a restart.
    NotSaved,
    /// The OS gave no random numbers: nothing changed.
    NoRandom,
    /// An adult locked the kids' profile on the settings page.
    KidsLocked,
    /// An adult added this many minutes to the kids' time.
    Added(u32),
}

/// The kids' profile as the browser's settings page sets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KidsChoice {
    pub on: bool,
    pub apps: BTreeSet<String>,
    /// Each day's limits, Monday first; `None` keeps them.
    pub days: Option<[KidsDay; 7]>,
    /// How the signs before the end blink; `None` keeps them.
    pub signs: Option<[Blink; 3]>,
    /// SmartTube in place of YouTube; `None` keeps it.
    pub smarttube: Option<bool>,
}

/// What [`Gate::handle`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The key wasn't for the gate.
    Ignored,
    /// The gate changed: draw it again.
    Changed,
    /// OK on "Ask for more" ([`Screen::TimeUp`]).
    Ask,
    /// The gate closed: Home for [`Gate::session`], or Settings when the
    /// gate was opened from there.
    Closed,
}

/// The profiles, the session and the gate.
#[derive(Debug, Clone)]
pub(crate) struct Gate {
    /// The launcher's files; `None` keeps everything in memory (tests and
    /// the desktop dev mode without an order file).
    dir: Option<PathBuf>,
    settings: Settings,
    lockout: Lockout,
    /// Who is in; `None` while the gate is shut.
    session: Option<Session>,
    screen: Option<Screen>,
    note: Note,
    /// Opened from Settings: closing it returns there.
    from_settings: bool,
    /// Today's time in the kids' profile.
    time: KidsTime,
    /// Counted time not written to [`TIME_FILE`] yet.
    unsaved_ms: u64,
    /// The last sign before the end that showed.
    warned: Option<KidsWarning>,
    /// The local clock at the last [`Gate::set_local`].
    local: LocalTime,
}

impl Gate {
    /// Reads the settings in `dir`; the gate starts shut when they guard
    /// Home (after a restart nobody is signed in).
    pub fn open(dir: Option<PathBuf>) -> Self {
        let settings = dir.as_deref().map(Settings::load).unwrap_or_default();
        let lockout = Lockout::open(dir.clone());
        let time = dir.as_deref().map(KidsTime::read).unwrap_or_default();
        let mut gate = Self {
            dir,
            settings,
            lockout,
            session: Some(Session::Adult),
            screen: None,
            note: Note::None,
            from_settings: false,
            time,
            unsaved_ms: 0,
            warned: None,
            local: LocalTime::default(),
        };
        gate.shut();
        gate
    }

    /// The stored choices.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Who is in; `None` while the gate is shut.
    pub fn session(&self) -> Option<Session> {
        self.session
    }

    /// The kids' profile is in use: Home shows only their apps.
    pub fn kids(&self) -> bool {
        self.session == Some(Session::Kids)
    }

    /// What the gate shows; `None` while it is closed.
    pub fn screen(&self) -> Option<&Screen> {
        self.screen.as_ref()
    }

    /// The line under the title.
    pub fn note(&self) -> Note {
        self.note
    }

    /// Whether the screen shows a secret being typed or shown: the window
    /// is then `FLAG_SECURE`.
    pub fn secret_shown(&self) -> bool {
        matches!(
            self.screen,
            Some(Screen::Pad(_) | Screen::Code(_) | Screen::Arrows { .. })
        )
    }

    /// The extra rows above the wheel's rows now, from the top.
    pub fn extras(&self, now: Moment) -> Vec<Extra> {
        let Some(Screen::Pad(pad)) = &self.screen else {
            return Vec::new();
        };
        if pad.step != Step::Unlock {
            return Vec::new();
        }
        let mut extras = Vec::new();
        if self.settings.recovery.is_some() {
            extras.push(Extra::Forgot);
        }
        if self.dir.as_deref().is_some_and(|dir| reset_open(dir, now)) {
            extras.push(Extra::Computer);
        }
        if self.kids_over() {
            extras.extend(MORE_MINUTES.map(Extra::More));
        }
        extras
    }

    /// The kids' profile is on, and it has no time left now.
    pub fn kids_over(&self) -> bool {
        self.settings.kids && self.kids_left_ms(self.local) == Some(0)
    }

    /// Only the adult PIN opens something now: the kids' time is up, and the
    /// gate shows that or the PIN wheel. What a key wants to open waits for
    /// the PIN (PROFILES.md § 2c).
    pub fn waits_for_adult(&self) -> bool {
        self.session.is_none()
            && match self.screen {
                Some(Screen::TimeUp) => true,
                Some(Screen::Pad(_)) => self.kids_over(),
                _ => false,
            }
    }

    /// Milliseconds the gate stays locked after wrong entries.
    pub fn locked_ms(&self, now: Moment) -> u64 {
        self.lockout.locked_ms(now)
    }

    /// Shuts the gate if the settings guard Home: the profile choice, or
    /// the PIN wheel when only the PIN is on.
    pub fn shut(&mut self) {
        self.from_settings = false;
        self.note = Note::None;
        if !self.settings.guarded() {
            self.session = Some(Session::Adult);
            self.screen = None;
            return;
        }
        self.session = None;
        self.screen = Some(self.first_screen());
        if self.unsaved_ms > 0 {
            self.save_time();
        }
    }

    fn first_screen(&self) -> Screen {
        if self.settings.kids {
            Screen::Choose { adult: false }
        } else {
            Screen::Pad(Pad::new(Step::Unlock))
        }
    }

    /// The launcher left the screen: a change opened from Settings is
    /// dropped, as Settings closes.
    pub fn paused(&mut self) {
        if self.from_settings {
            self.from_settings = false;
            self.screen = None;
            self.note = Note::None;
        }
    }

    /// The TV's screen went off (standby, not the screensaver): the adult
    /// profile closes, so the next person sees the gate. The kids' profile
    /// stays: it opens without the PIN anyway. A return to Home from an
    /// app changes nothing (PROFILES.md § 1). Returns whether it shut.
    pub fn slept(&mut self) -> bool {
        if self.session != Some(Session::Adult) || !self.settings.guarded() {
            return false;
        }
        self.shut();
        true
    }

    /// Opens the PIN wheel from Settings (adult session only).
    pub fn start(&mut self, step: Step) {
        if self.session != Some(Session::Adult) {
            return;
        }
        self.from_settings = true;
        self.note = Note::None;
        self.screen = Some(Screen::Pad(Pad::new(step)));
    }

    /// Settings: the kids' profile on or off.
    pub fn set_kids(&mut self, on: bool) {
        self.settings.kids = on;
        self.save();
    }

    /// The browser's settings page: the kids' profile, its apps, each day's
    /// limits and the signs, in one change. Returns whether it was saved.
    pub fn set_kids_all(&mut self, kids: KidsChoice) -> bool {
        self.settings.kids = kids.on;
        self.settings.kids_apps = kids.apps;
        if let Some(days) = kids.days {
            self.settings.kids_days = days.map(KidsDay::checked);
            self.settings.kids_unlimited = !self.settings.kids_limited();
        }
        if let Some(signs) = kids.signs {
            self.settings.kids_signs = signs;
        }
        if let Some(on) = kids.smarttube {
            self.settings.kids_smarttube = on;
        }
        self.save()
    }

    /// The local clock for the kids' hours and day; the window sets it
    /// before each key and each count.
    pub fn set_local(&mut self, now: LocalTime) {
        self.local = now;
    }

    /// The kids' time left at `now`: today's limit's rest or the time to
    /// the end of today's hours, whichever is first, plus what an adult
    /// added; an adult's lock can end it before. `None` when today has neither
    /// a limit nor hours nor a lock.
    pub fn kids_left_ms(&self, now: LocalTime) -> Option<u64> {
        let day = self.settings.kids_day(now.weekday());
        let time = self.time.on(now.day);
        let limits = day
            .limited()
            .then(|| Self::normal_left(day, time, now).saturating_add(time.more_ms));
        match (limits, self.kids_lock_ms(now)) {
            (Some(limits), Some(lock)) => Some(limits.min(lock)),
            (limits, lock) => limits.or(lock),
        }
    }

    /// The time until an adult's lock starts: 0 while it holds, `None`
    /// without one.
    pub fn kids_lock_ms(&self, now: LocalTime) -> Option<u64> {
        self.time.lock.and_then(|lock| lock.left_ms(now))
    }

    /// An adult on the settings page locks the kids' profile, `minutes` after
    /// `now`, or opens it again (`None`). A session that is open ends with the
    /// next [`Gate::count_kids`]. Returns whether it was saved.
    pub fn lock_kids(&mut self, minutes: Option<u32>, now: LocalTime) -> bool {
        self.local = now;
        self.time = self.time.on(now.day);
        self.time.lock = minutes.map(|minutes| KidsLock::after(minutes, now));
        self.warned = None;
        // "Who is watching?" says so, or offers the kids' profile again.
        if self.session.is_none() && self.settings.kids {
            let locked = self.kids_lock_ms(now) == Some(0);
            if locked && matches!(self.screen, Some(Screen::Choose { .. })) {
                self.note = Note::KidsLocked;
            } else if !locked && self.note == Note::KidsLocked {
                self.note = Note::None;
            }
        }
        self.renew(now);
        self.save_time()
    }

    /// The kids have time again (an adult gave some, or a new day came): the
    /// screen that says it is over gives way to the profile choice. Returns
    /// whether it did.
    pub fn renew(&mut self, now: LocalTime) -> bool {
        self.local = now;
        if self.screen != Some(Screen::TimeUp) || self.kids_over() {
            return false;
        }
        self.screen = Some(Screen::Choose { adult: false });
        self.note = Note::None;
        true
    }

    /// An adult gives the kids `minutes` more from another place (the letter,
    /// PROFILES.md § 2c). The kids' session doesn't open by itself: OK on Kids
    /// opens it. A PIN that is half typed stays.
    pub fn grant(&mut self, minutes: u32, now: LocalTime) {
        self.local = now;
        self.add_kids_time(minutes);
        let free = match &self.screen {
            Some(Screen::Choose { .. } | Screen::TimeUp) => true,
            Some(Screen::Pad(pad)) => pad.step == Step::Unlock && pad.digits.is_empty(),
            _ => false,
        };
        if self.session.is_none() && self.settings.kids && free {
            self.screen = Some(Screen::Choose { adult: false });
            self.note = Note::Added(minutes);
        }
    }

    /// The time until the next sign or the end, for the next count; `None`
    /// when nothing ends today.
    pub fn kids_next_ms(&self, now: LocalTime) -> Option<u64> {
        let left = self.kids_left_ms(now)?;
        let next = KidsWarning::ALL
            .into_iter()
            .map(KidsWarning::left_ms)
            .find(|at| *at < left)
            .unwrap_or(0);
        Some(left - next)
    }

    /// The time left without what an adult added.
    fn normal_left(day: KidsDay, time: KidsTime, now: LocalTime) -> u64 {
        let mut left = u64::MAX;
        if day.minutes > 0 {
            left = (u64::from(day.minutes) * 60_000).saturating_sub(time.used_ms);
        }
        if let Some(hours) = day.hours {
            left = left.min(hours.left_ms(now.ms));
        }
        left
    }

    /// The kids' time used today, with what an adult added.
    pub fn kids_used_ms(&self, now: LocalTime) -> u64 {
        let time = self.time.on(now.day);
        time.used_ms.saturating_add(time.extra_ms)
    }

    /// Counts `ms` of the kids' profile in use with the screen on, at
    /// `now`. Returns [`KidsClock::Warn`] once for each sign before the end,
    /// and [`KidsClock::Over`] when the time is up: the session closes, and
    /// [`Screen::TimeUp`] shows. A day without a limit counts, too: the
    /// settings page shows it.
    pub fn count_kids(&mut self, ms: u64, now: LocalTime) -> KidsClock {
        self.local = now;
        if self.session != Some(Session::Kids) {
            return KidsClock::Running;
        }
        let mut time = self.time.on(now.day);
        // The limit and the hours first, then what an adult added.
        let day = self.settings.kids_day(now.weekday());
        let normal = Self::normal_left(day, time, now).min(ms);
        let extra = time.more_ms.min(ms - normal);
        time.used_ms = time.used_ms.saturating_add(normal);
        time.extra_ms = time.extra_ms.saturating_add(extra);
        time.more_ms -= extra;
        self.time = time;
        self.unsaved_ms = self.unsaved_ms.saturating_add(ms);
        if self.unsaved_ms >= SAVE_EVERY_MS {
            self.save_time();
        }
        let left = self.kids_left_ms(now).unwrap_or(u64::MAX);
        if left == 0 {
            self.save_time();
            self.shut();
            self.screen = Some(Screen::TimeUp);
            return KidsClock::Over;
        }
        let due = KidsWarning::at(left);
        // Less urgent than before: an adult changed the limits.
        match (due, std::mem::replace(&mut self.warned, due)) {
            (Some(due), before) if before < Some(due) => KidsClock::Warn(due),
            _ => KidsClock::Running,
        }
    }

    /// Adds `minutes` to the kids' time today, from now on.
    fn add_kids_time(&mut self, minutes: u32) {
        let now = self.local;
        let mut time = self.time.on(now.day);
        let add = u64::from(minutes) * 60_000;
        // A lock waits for these minutes. Of the day's time only what is
        // missing for them is added.
        let left = if self.kids_lock_ms(now).is_some() {
            time.lock = Some(KidsLock::after(minutes, now));
            let day = self.settings.kids_day(now.weekday());
            Self::normal_left(day, time, now).saturating_add(time.more_ms)
        } else {
            0
        };
        time.more_ms = time.more_ms.saturating_add(add.saturating_sub(left));
        self.time = time;
        self.warned = None;
        self.save_time();
    }

    /// Writes today's time; a file that can't be written keeps it in
    /// memory until a restart. Returns whether it was written.
    fn save_time(&mut self) -> bool {
        self.unsaved_ms = 0;
        let Some(dir) = &self.dir else {
            return true;
        };
        let written = toml::to_string(&self.time)
            .map_err(io::Error::other)
            .and_then(|text| write_atomic(&dir.join(TIME_FILE), text.as_bytes()));
        if let Err(error) = &written {
            log::warn!("saving the kids' time failed: {error}");
        }
        written.is_ok()
    }

    /// The TV's network name; `false` if it isn't a host label
    /// (`rusttv_remote::mdns::is_host_label`) or wasn't saved.
    pub fn set_network_name(&mut self, name: &str) -> bool {
        if !rusttv_remote::mdns::is_host_label(name) {
            return false;
        }
        self.settings.network_name = name.to_owned();
        self.save()
    }

    /// The settings page in a browser on or off. It stays off without a
    /// PIN: nothing else would guard it.
    pub fn set_web(&mut self, on: bool) -> bool {
        self.settings.web = on && self.settings.pin.is_some();
        self.save() && self.settings.web == on
    }

    /// Whether the browser's settings page runs now: on, with a PIN.
    pub fn web(&self) -> bool {
        self.settings.web && self.settings.pin.is_some()
    }

    /// The browser's sign-in: checks `pin` with the same lockout as the
    /// PIN wheel. `Err` holds what the page says: wrong (tries left), locked
    /// (ms) or no PIN.
    pub fn check_pin(&mut self, pin: &str, now: Moment) -> Result<(), Note> {
        if self.settings.pin.is_none() {
            return Err(Note::None);
        }
        let locked = self.lockout.locked_ms(now);
        if locked > 0 {
            return Err(Note::Locked(locked));
        }
        let note = self.note;
        let right = self.check(self.settings.pin.clone().as_ref(), pin, now);
        // The TV's own screen keeps its note.
        let result = if right { Ok(()) } else { Err(self.note) };
        self.note = note;
        result
    }

    /// Saves the settings; returns whether that worked.
    fn save(&mut self) -> bool {
        let Some(dir) = &self.dir else {
            return true;
        };
        match self.settings.save(dir) {
            Ok(()) => true,
            Err(error) => {
                log::warn!("saving the profiles failed: {error}");
                self.note = Note::NotSaved;
                false
            }
        }
    }

    /// A key while the gate is open: `digit` is a number key, else
    /// `input`. `random` makes the computer reset's arrow code.
    pub fn handle(
        &mut self,
        input: Option<Input>,
        digit: Option<u8>,
        now: Moment,
        random: impl FnOnce() -> [u32; 4],
    ) -> Outcome {
        let Some(screen) = self.screen.clone() else {
            return Outcome::Ignored;
        };
        match screen {
            Screen::Choose { adult } => self.choose(adult, input),
            Screen::Pad(pad) => self.pad(pad, input, digit, now, random),
            Screen::Arrows { code, entered } => self.arrows(code, entered, input, now),
            Screen::Code(_) => match input {
                Some(Input::OkReleased | Input::Back) => self.close(),
                _ => Outcome::Ignored,
            },
            Screen::TimeUp => self.time_up(input, digit),
        }
    }

    fn close(&mut self) -> Outcome {
        self.screen = None;
        self.from_settings = false;
        Outcome::Closed
    }

    fn choose(&mut self, adult: bool, input: Option<Input>) -> Outcome {
        match input {
            Some(Input::Left | Input::Right | Input::Up | Input::Down) => {
                self.screen = Some(Screen::Choose { adult: !adult });
                Outcome::Changed
            }
            Some(Input::OkReleased) if !adult => self.open_kids(),
            Some(Input::OkReleased) if self.settings.pin.is_some() => {
                self.note = Note::None;
                self.screen = Some(Screen::Pad(Pad::new(Step::Unlock)));
                Outcome::Changed
            }
            Some(Input::OkReleased) => {
                self.session = Some(Session::Adult);
                self.close()
            }
            _ => Outcome::Ignored,
        }
    }

    /// Opens the kids' profile, or says that its time is up.
    fn open_kids(&mut self) -> Outcome {
        if self.kids_over() {
            self.note = Note::None;
            self.screen = Some(Screen::TimeUp);
            return Outcome::Changed;
        }
        self.session = Some(Session::Kids);
        self.warned = None;
        self.note = Note::None;
        self.close()
    }

    /// An app opens while nobody is signed in (a key of the remote, PROFILES.md
    /// § 1): the same as OK on Kids, from each screen of the gate. A PIN that
    /// is half typed is dropped. Ignored while somebody is signed in, and
    /// without the kids' profile.
    pub fn enter_kids(&mut self) -> Outcome {
        if self.session.is_some() || !self.settings.kids {
            return Outcome::Ignored;
        }
        self.open_kids()
    }

    /// The kids' time is up: OK asks for more, any other key wants the PIN.
    fn time_up(&mut self, input: Option<Input>, digit: Option<u8>) -> Outcome {
        match (input, digit) {
            (Some(Input::OkReleased), None) => Outcome::Ask,
            (None, None) => Outcome::Ignored,
            (_, digit) => self.other_key(digit),
        }
    }

    /// A key other than OK while the kids' time is up: the PIN wheel. A number
    /// key is the PIN's first digit. Without a PIN: the profile choice, on
    /// Adult. Ignored on any other screen.
    pub fn other_key(&mut self, digit: Option<u8>) -> Outcome {
        if self.screen != Some(Screen::TimeUp) {
            return Outcome::Ignored;
        }
        self.note = Note::None;
        self.screen = Some(if self.settings.pin.is_some() {
            let mut pad = Pad::new(Step::Unlock);
            pad.digits.extend(digit.map(typed));
            Screen::Pad(pad)
        } else {
            Screen::Choose { adult: true }
        });
        Outcome::Changed
    }

    fn pad(
        &mut self,
        mut pad: Pad,
        input: Option<Input>,
        digit: Option<u8>,
        now: Moment,
        random: impl FnOnce() -> [u32; 4],
    ) -> Outcome {
        let extras = self.extras(now);
        let pressed = match (input, digit) {
            (_, Some(digit)) => Some(digit),
            (Some(Input::Back), None) => {
                if pad.digits.pop().is_none() {
                    return self.back_from(&pad);
                }
                None
            }
            (Some(Input::OkReleased), None) if pad.focus >= FIRST_EXTRA => {
                return match extras.get(pad.focus - FIRST_EXTRA) {
                    Some(Extra::Forgot) => {
                        self.note = Note::None;
                        self.screen = Some(Screen::Pad(Pad::new(Step::Recover)));
                        Outcome::Changed
                    }
                    Some(Extra::Computer) => self.start_arrows(now, random),
                    Some(Extra::More(minutes)) => {
                        self.note = Note::None;
                        self.screen = Some(Screen::Pad(Pad::new(Step::More(*minutes))));
                        Outcome::Changed
                    }
                    None => Outcome::Ignored,
                };
            }
            (Some(input), None) => match wheel_digit(pad.focus, input) {
                Some(digit) => Some(digit),
                None if matches!(input, Input::Up | Input::Down) => {
                    pad.focus = move_focus(pad.focus, input, extras.len());
                    None
                }
                None => return Outcome::Ignored,
            },
            (None, None) => return Outcome::Ignored,
        };
        if let Some(digit) = pressed {
            if pad.digits.len() < pad.length() {
                pad.digits.push(typed(digit));
            }
            if pad.digits.len() == pad.length() {
                return self.submit(pad, now);
            }
        }
        self.screen = Some(Screen::Pad(pad));
        Outcome::Changed
    }

    /// Back with nothing typed.
    fn back_from(&mut self, pad: &Pad) -> Outcome {
        self.note = Note::None;
        match pad.step {
            Step::Unlock if self.settings.kids => {
                self.screen = Some(if self.kids_over() {
                    Screen::TimeUp
                } else {
                    Screen::Choose { adult: true }
                });
                Outcome::Changed
            }
            // Only the PIN guards Home: nowhere to go back to.
            Step::Unlock => Outcome::Changed,
            Step::Recover | Step::More(_) => {
                self.screen = Some(Screen::Pad(Pad::new(Step::Unlock)));
                Outcome::Changed
            }
            Step::Check(_) | Step::New { .. } | Step::Repeat { .. } => self.close(),
        }
    }

    /// Checks `digits` against `secret`, with the lockout.
    fn check(&mut self, secret: Option<&Secret>, digits: &str, now: Moment) -> bool {
        if secret.is_some_and(|secret| secret.matches(digits)) {
            self.lockout.right();
            self.note = Note::None;
            return true;
        }
        self.note = match self.lockout.wrong(now) {
            0 => Note::Locked(self.lockout.locked_ms(now)),
            left => Note::Wrong(left),
        };
        false
    }

    fn submit(&mut self, mut pad: Pad, now: Moment) -> Outcome {
        let checked = matches!(
            pad.step,
            Step::Unlock | Step::Recover | Step::Check(_) | Step::More(_)
        );
        if checked && self.lockout.locked_ms(now) > 0 {
            self.note = Note::Locked(self.lockout.locked_ms(now));
            pad.digits.clear();
            self.screen = Some(Screen::Pad(pad));
            return Outcome::Changed;
        }
        let digits = std::mem::take(&mut pad.digits);
        match pad.step.clone() {
            Step::Unlock => {
                if self.check(self.settings.pin.clone().as_ref(), &digits, now) {
                    self.session = Some(Session::Adult);
                    return self.close();
                }
            }
            Step::More(minutes) => {
                if self.check(self.settings.pin.clone().as_ref(), &digits, now) {
                    self.add_kids_time(minutes);
                    self.session = Some(Session::Kids);
                    return self.close();
                }
            }
            Step::Recover => {
                if self.check(self.settings.recovery.clone().as_ref(), &digits, now) {
                    self.session = Some(Session::Adult);
                    self.from_settings = false;
                    self.note = Note::Recovered;
                    pad = Pad::new(Step::New { recovered: true });
                }
            }
            Step::Check(guarded) => {
                if self.check(self.settings.pin.clone().as_ref(), &digits, now) {
                    match guarded {
                        Guarded::TurnOff => {
                            self.settings.pin = None;
                            self.settings.recovery = None;
                            self.save();
                            return self.close();
                        }
                        Guarded::Change => pad = Pad::new(Step::New { recovered: false }),
                        Guarded::NewCode => return self.new_code(),
                    }
                }
            }
            Step::New { recovered } => {
                self.note = Note::None;
                pad = Pad::new(Step::Repeat {
                    first: digits,
                    recovered,
                });
            }
            Step::Repeat { first, recovered } => {
                if digits != first {
                    self.note = Note::Mismatch;
                    pad = Pad::new(Step::New { recovered });
                } else {
                    let Some(secret) = Secret::new(&digits) else {
                        self.note = Note::NoRandom;
                        return self.close();
                    };
                    // A first PIN or a recovery needs a new code; a change
                    // keeps the one the person has.
                    let fresh = recovered || self.settings.pin.is_none();
                    self.settings.pin = Some(secret);
                    if fresh || self.settings.recovery.is_none() {
                        return self.new_code();
                    }
                    self.save();
                    return self.close();
                }
            }
        }
        self.screen = Some(Screen::Pad(pad));
        Outcome::Changed
    }

    /// Makes, stores and shows a new recovery code.
    fn new_code(&mut self) -> Outcome {
        let made = new_recovery_code().and_then(|code| Some((Secret::new(&code)?, code)));
        let Some((secret, code)) = made else {
            self.note = Note::NoRandom;
            self.save();
            return self.close();
        };
        self.settings.recovery = Some(secret);
        self.note = Note::None;
        self.save();
        self.screen = Some(Screen::Code(code));
        Outcome::Changed
    }

    fn start_arrows(&mut self, now: Moment, random: impl FnOnce() -> [u32; 4]) -> Outcome {
        if self.lockout.locked_ms(now) > 0 {
            self.note = Note::Locked(self.lockout.locked_ms(now));
            return Outcome::Changed;
        }
        self.note = Note::None;
        self.screen = Some(Screen::Arrows {
            code: random().map(Arrow::from_random),
            entered: 0,
        });
        Outcome::Changed
    }

    fn arrows(
        &mut self,
        code: [Arrow; 4],
        entered: usize,
        input: Option<Input>,
        now: Moment,
    ) -> Outcome {
        let arrow = match input {
            Some(Input::Up) => Arrow::Up,
            Some(Input::Down) => Arrow::Down,
            Some(Input::Left) => Arrow::Left,
            Some(Input::Right) => Arrow::Right,
            Some(Input::Back) => {
                self.screen = Some(Screen::Pad(Pad::new(Step::Unlock)));
                return Outcome::Changed;
            }
            _ => return Outcome::Ignored,
        };
        if code.get(entered) != Some(&arrow) {
            self.check(None, "", now);
            self.screen = Some(Screen::Pad(Pad::new(Step::Unlock)));
            return Outcome::Changed;
        }
        if entered + 1 < code.len() {
            self.screen = Some(Screen::Arrows {
                code,
                entered: entered + 1,
            });
            return Outcome::Changed;
        }
        // Someone who sees the TV accepted the computer's reset.
        self.lockout.right();
        if let Some(dir) = &self.dir {
            clear_reset(dir);
        }
        self.session = Some(Session::Adult);
        self.note = Note::Recovered;
        self.screen = Some(Screen::Pad(Pad::new(Step::New { recovered: true })));
        Outcome::Changed
    }
}

/// Moves focus with Up and Down. From the top, the screen shows the
/// `extras` extra rows, then the wheel's rows (1 2 3, 4 5 6, 7 8 9), as on
/// Google TV: Up on the 1 2 3 row goes to the extra row above it. The focus
/// stops at the first and the last row.
fn move_focus(focus: usize, input: Input, extras: usize) -> usize {
    let position = if focus >= FIRST_EXTRA {
        focus - FIRST_EXTRA
    } else {
        extras + focus
    };
    let last = extras + FIRST_EXTRA - 1;
    let target = match input {
        Input::Up => position.saturating_sub(1),
        Input::Down => (position + 1).min(last),
        _ => position,
    };
    if target < extras {
        FIRST_EXTRA + target
    } else {
        target - extras
    }
}

/// The character of a typed digit.
fn typed(digit: u8) -> char {
    char::from(b'0' + digit.min(9))
}

/// The digit that a key types on wheel row `row`: Left, OK and Right type
/// the row's left, middle and right digit, and Down on the 7 8 9 row types
/// 0. The physical keys set the digit, so the order is the same in every
/// language.
fn wheel_digit(row: usize, input: Input) -> Option<u8> {
    if row >= FIRST_EXTRA {
        return None;
    }
    let digit = match input {
        Input::Left => row * 3 + 1,
        Input::OkReleased => row * 3 + 2,
        Input::Right => row * 3 + 3,
        // The last row, 7 8 9, has 0 under it.
        Input::Down if row + 1 == FIRST_EXTRA => 0,
        _ => return None,
    };
    u8::try_from(digit).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Moment = Moment { boot: 1, ms: 1000 };

    fn arrows() -> [u32; 4] {
        [0, 1, 2, 3]
    }

    /// A fresh empty directory under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "rusttv-profile-{name}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn type_digits(gate: &mut Gate, digits: &str) -> Outcome {
        let mut outcome = Outcome::Ignored;
        for digit in digits.bytes() {
            outcome = gate.handle(None, Some(digit - b'0'), NOW, arrows);
        }
        outcome
    }

    /// A gate with PIN 1234 (and its recovery code), signed in as adult.
    fn with_pin(dir: Option<PathBuf>) -> (Gate, String) {
        let mut gate = Gate::open(dir);
        gate.start(Step::New { recovered: false });
        type_digits(&mut gate, "1234");
        type_digits(&mut gate, "1234");
        let Some(Screen::Code(code)) = gate.screen().cloned() else {
            panic!("the first PIN shows a recovery code");
        };
        assert_eq!(
            gate.handle(Some(Input::OkReleased), None, NOW, arrows),
            Outcome::Closed
        );
        (gate, code)
    }

    /// The kids' profile on, without a limit or hours.
    fn kids_unlimited(gate: &mut Gate) {
        assert!(gate.set_kids_all(kids_choice(0, None)));
    }

    #[test]
    fn pbkdf2_matches_the_rfc_7914_vectors() {
        assert_eq!(
            hex(&pbkdf2(b"password", b"salt", 1)),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        assert_eq!(
            hex(&pbkdf2(b"password", b"salt", 2)),
            "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
        );
        assert_eq!(
            hex(&pbkdf2(b"password", b"salt", 4096)),
            "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"
        );
    }

    #[test]
    fn a_secret_keeps_no_plain_digits_and_matches_only_them() {
        let secret = Secret::new("0420").unwrap();
        assert!(secret.matches("0420"));
        assert!(!secret.matches("0421"));
        assert!(!secret.matches(""));
        let text = toml::to_string(&secret).unwrap();
        assert!(!text.contains("0420"));
        assert_eq!(format!("{secret:?}"), "Secret(..)");
        assert_ne!(Secret::new("0420").unwrap(), secret, "a new salt each time");
    }

    #[test]
    fn recovery_codes_have_twelve_digits() {
        let code = new_recovery_code().unwrap();
        assert_eq!(code.len(), RECOVERY_LENGTH);
        assert!(code.bytes().all(|byte| byte.is_ascii_digit()));
    }

    #[test]
    fn without_profiles_or_a_pin_home_opens_for_the_adult() {
        let gate = Gate::open(None);
        assert_eq!(gate.session(), Some(Session::Adult));
        assert!(gate.screen().is_none());
    }

    #[test]
    fn the_pin_alone_asks_for_it_without_a_profile_choice() {
        let (mut gate, _) = with_pin(None);
        gate.shut();
        assert_eq!(gate.session(), None);
        assert!(matches!(gate.screen(), Some(Screen::Pad(pad)) if pad.step == Step::Unlock));
        assert_eq!(
            gate.handle(Some(Input::Back), None, NOW, arrows),
            Outcome::Changed
        );
        assert_eq!(gate.session(), None, "Back can't skip the PIN");
        assert_eq!(type_digits(&mut gate, "1234"), Outcome::Closed);
        assert_eq!(gate.session(), Some(Session::Adult));
    }

    #[test]
    fn kids_open_without_the_pin_and_the_adult_needs_it() {
        let (mut gate, _) = with_pin(None);
        kids_unlimited(&mut gate);
        gate.shut();
        assert_eq!(gate.screen(), Some(&Screen::Choose { adult: false }));
        assert_eq!(
            gate.handle(Some(Input::OkReleased), None, NOW, arrows),
            Outcome::Closed
        );
        assert_eq!(gate.session(), Some(Session::Kids));
        assert!(gate.kids());

        // Back to the adult (the kids' Home "Change profile" tile): PIN.
        gate.shut();
        gate.handle(Some(Input::Right), None, NOW, arrows);
        assert_eq!(gate.screen(), Some(&Screen::Choose { adult: true }));
        gate.handle(Some(Input::OkReleased), None, NOW, arrows);
        assert_eq!(gate.session(), None);
        assert_eq!(type_digits(&mut gate, "9999"), Outcome::Changed);
        assert_eq!(gate.note(), Note::Wrong(WRONG_TRIES - 1));
        assert_eq!(gate.session(), None);
        assert_eq!(type_digits(&mut gate, "1234"), Outcome::Closed);
        assert_eq!(gate.session(), Some(Session::Adult));
    }

    #[test]
    fn without_a_pin_the_adult_profile_opens_on_ok() {
        let mut gate = Gate::open(None);
        gate.set_kids(true);
        gate.shut();
        gate.handle(Some(Input::Up), None, NOW, arrows);
        assert_eq!(
            gate.handle(Some(Input::OkReleased), None, NOW, arrows),
            Outcome::Closed
        );
        assert_eq!(gate.session(), Some(Session::Adult));
    }

    #[test]
    fn five_wrong_pins_lock_the_gate_and_the_lock_doubles() {
        let (mut gate, _) = with_pin(None);
        gate.shut();
        for left in (1..WRONG_TRIES).rev() {
            type_digits(&mut gate, "0000");
            assert_eq!(gate.note(), Note::Wrong(left));
        }
        type_digits(&mut gate, "0000");
        assert_eq!(gate.note(), Note::Locked(FIRST_LOCKOUT_MS));
        // The right PIN doesn't open while locked.
        type_digits(&mut gate, "1234");
        assert_eq!(gate.session(), None);
        assert!(matches!(gate.note(), Note::Locked(_)));

        let later = Moment {
            boot: 1,
            ms: NOW.ms + FIRST_LOCKOUT_MS,
        };
        assert_eq!(gate.locked_ms(later), 0);
        for _ in 0..WRONG_TRIES {
            for digit in [0, 0, 0, 0] {
                gate.handle(None, Some(digit), later, arrows);
            }
        }
        assert_eq!(gate.note(), Note::Locked(2 * FIRST_LOCKOUT_MS));
    }

    #[test]
    fn the_lockout_survives_a_restart_and_runs_only_with_the_tv_on() {
        let dir = TempDir::new("lockout");
        let (mut gate, _) = with_pin(Some(dir.0.clone()));
        gate.shut();
        for _ in 0..WRONG_TRIES {
            type_digits(&mut gate, "0000");
        }
        let reopened = Gate::open(Some(dir.0.clone()));
        assert_eq!(reopened.session(), None, "a restart signs nobody in");
        assert_eq!(reopened.locked_ms(NOW), FIRST_LOCKOUT_MS);
        // After a reboot only the new boot's uptime counts.
        let rebooted = Moment {
            boot: 2,
            ms: 10_000,
        };
        assert_eq!(reopened.locked_ms(rebooted), FIRST_LOCKOUT_MS - 10_000);
    }

    #[test]
    fn the_settings_and_hashes_survive_a_restart() {
        let dir = TempDir::new("settings");
        let (mut gate, code) = with_pin(Some(dir.0.clone()));
        assert!(gate.set_kids_all(KidsChoice {
            apps: ["kids/.Main".to_owned()].into(),
            ..kids_choice(90, None)
        }));
        let text = fs::read_to_string(dir.0.join(SETTINGS_FILE)).unwrap();
        assert!(!text.contains("1234") && !text.contains(&code));
        let reopened = Gate::open(Some(dir.0.clone()));
        assert_eq!(reopened.settings(), gate.settings());
        assert!(reopened.settings().kids_apps.contains("kids/.Main"));
    }

    #[test]
    fn the_recovery_code_opens_the_adult_profile_and_asks_for_a_new_pin() {
        let (mut gate, code) = with_pin(None);
        gate.shut();
        let now = NOW;
        assert_eq!(gate.extras(now), vec![Extra::Forgot]);
        // "Forgot PIN?" is above the 1 2 3 row, as on Google TV.
        gate.handle(Some(Input::Up), None, now, arrows);
        let Some(Screen::Pad(pad)) = gate.screen() else {
            panic!("PIN wheel");
        };
        assert_eq!(pad.focus, FIRST_EXTRA);
        gate.handle(Some(Input::OkReleased), None, now, arrows);
        assert!(matches!(gate.screen(), Some(Screen::Pad(pad)) if pad.step == Step::Recover));
        type_digits(&mut gate, &code);
        assert_eq!(gate.session(), Some(Session::Adult));
        assert_eq!(gate.note(), Note::Recovered);
        type_digits(&mut gate, "5555");
        type_digits(&mut gate, "5555");
        let Some(Screen::Code(new_code)) = gate.screen().cloned() else {
            panic!("a recovery gives a new code");
        };
        assert_ne!(new_code, code);
        gate.handle(Some(Input::OkReleased), None, now, arrows);
        gate.shut();
        assert_eq!(type_digits(&mut gate, "5555"), Outcome::Closed);
    }

    #[test]
    fn the_computer_reset_needs_the_arrows_shown_on_the_tv() {
        let dir = TempDir::new("reset");
        let (mut gate, _) = with_pin(Some(dir.0.clone()));
        gate.shut();
        assert_eq!(gate.extras(NOW), vec![Extra::Forgot]);
        ask_reset(&dir.0, NOW).unwrap();
        assert_eq!(gate.extras(NOW), vec![Extra::Forgot, Extra::Computer]);
        let expired = Moment {
            boot: 1,
            ms: NOW.ms + RESET_VALID_MS + 1,
        };
        assert_eq!(gate.extras(expired), vec![Extra::Forgot]);
        let rebooted = Moment { boot: 2, ms: 5 };
        assert_eq!(gate.extras(rebooted), vec![Extra::Forgot]);

        // A wrong arrow counts as a wrong entry. "Reset from the computer"
        // is the lower extra row: just above the 1 2 3 row.
        gate.handle(Some(Input::Up), None, NOW, arrows);
        gate.handle(Some(Input::OkReleased), None, NOW, arrows);
        assert!(matches!(gate.screen(), Some(Screen::Arrows { .. })));
        gate.handle(Some(Input::Left), None, NOW, arrows);
        assert_eq!(gate.note(), Note::Wrong(WRONG_TRIES - 1));
        assert_eq!(gate.session(), None);

        // The code is Up, Down, Left, Right ([0, 1, 2, 3]).
        gate.handle(Some(Input::Up), None, NOW, arrows);
        gate.handle(Some(Input::OkReleased), None, NOW, arrows);
        for input in [Input::Up, Input::Down, Input::Left, Input::Right] {
            gate.handle(Some(input), None, NOW, arrows);
        }
        assert_eq!(gate.session(), Some(Session::Adult));
        assert!(
            matches!(gate.screen(), Some(Screen::Pad(pad)) if pad.step == Step::New { recovered: true })
        );
        assert!(!dir.0.join(RESET_FILE).exists(), "a reset works once");
    }

    #[test]
    fn changing_or_turning_off_the_pin_needs_the_current_one() {
        let (mut gate, code) = with_pin(None);
        gate.start(Step::Check(Guarded::Change));
        type_digits(&mut gate, "0000");
        assert_eq!(gate.note(), Note::Wrong(WRONG_TRIES - 1));
        type_digits(&mut gate, "1234");
        type_digits(&mut gate, "4321");
        type_digits(&mut gate, "4322");
        assert_eq!(gate.note(), Note::Mismatch);
        type_digits(&mut gate, "4321");
        assert_eq!(type_digits(&mut gate, "4321"), Outcome::Closed);
        assert!(gate.settings().pin.as_ref().unwrap().matches("4321"));
        assert!(
            gate.settings().recovery.as_ref().unwrap().matches(&code),
            "a change keeps the recovery code"
        );

        gate.start(Step::Check(Guarded::TurnOff));
        assert_eq!(type_digits(&mut gate, "4321"), Outcome::Closed);
        assert!(gate.settings().pin.is_none() && gate.settings().recovery.is_none());
        gate.shut();
        assert_eq!(gate.session(), Some(Session::Adult), "nothing guards Home");
    }

    #[test]
    fn only_the_tv_sleeping_closes_the_adult_profile() {
        let (mut gate, _) = with_pin(None);
        assert_eq!(gate.session(), Some(Session::Adult));
        // Returns from apps (pause, then back) keep the profile.
        gate.paused();
        assert_eq!(gate.session(), Some(Session::Adult));
        assert!(gate.slept());
        assert_eq!(gate.session(), None);
        assert_eq!(gate.screen(), Some(&Screen::Pad(Pad::new(Step::Unlock))));
        // Already shut: nothing to do.
        assert!(!gate.slept());
    }

    #[test]
    fn the_kids_profile_stays_when_the_tv_sleeps() {
        let (mut gate, _) = with_pin(None);
        kids_unlimited(&mut gate);
        gate.shut();
        gate.handle(Some(Input::OkReleased), None, NOW, arrows);
        assert_eq!(gate.session(), Some(Session::Kids));
        assert!(!gate.slept());
        assert_eq!(gate.session(), Some(Session::Kids));
        assert!(gate.screen().is_none());
    }

    #[test]
    fn nothing_closes_when_nothing_guards_home() {
        let mut gate = Gate::open(None);
        assert_eq!(gate.session(), Some(Session::Adult));
        assert!(!gate.slept());
        assert_eq!(gate.session(), Some(Session::Adult));
    }

    #[test]
    fn an_old_file_with_every_return_keeps_its_pin() {
        let dir = TempDir::new("every-return");
        let (gate, _) = with_pin(Some(dir.0.clone()));
        let pin = gate.settings().pin.clone();
        assert!(pin.is_some());
        let path = dir.0.join(SETTINGS_FILE);
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("every_return"), "saving drops the old key");
        fs::write(&path, format!("every_return = false\n{text}")).unwrap();
        let loaded = Settings::load(&dir.0);
        assert_eq!(loaded.pin, pin);
        assert!(!dir.0.join("profiles.toml.bak").exists());
    }

    #[test]
    fn a_change_from_settings_closes_when_the_launcher_leaves() {
        let (mut gate, _) = with_pin(None);
        gate.start(Step::Check(Guarded::Change));
        assert!(gate.secret_shown());
        gate.paused();
        assert!(gate.screen().is_none());
        assert_eq!(gate.session(), Some(Session::Adult));
    }

    #[test]
    fn the_wheel_types_the_rows_digits_and_up_and_down_change_the_row() {
        let (mut gate, _) = with_pin(None);
        gate.shut();
        let focus = |gate: &Gate| match gate.screen() {
            Some(Screen::Pad(pad)) => pad.focus,
            _ => panic!("PIN wheel"),
        };
        assert_eq!(focus(&gate), 0, "the wheel starts on 1 2 3");
        gate.handle(Some(Input::Up), None, NOW, arrows);
        assert_eq!(focus(&gate), FIRST_EXTRA, "\"Forgot PIN?\" above 1 2 3");
        gate.handle(Some(Input::Down), None, NOW, arrows);
        assert_eq!(focus(&gate), 0);
        // 1 2 3 on the top row: Left, OK, Right.
        for input in [Input::Left, Input::OkReleased, Input::Right] {
            assert_eq!(
                gate.handle(Some(input), None, NOW, arrows),
                Outcome::Changed
            );
        }
        assert_eq!(focus(&gate), 0, "a digit doesn't move the focus");
        // 4 on the next row: the fourth digit opens the adult profile.
        gate.handle(Some(Input::Down), None, NOW, arrows);
        assert_eq!(focus(&gate), 1);
        assert_eq!(
            gate.handle(Some(Input::Left), None, NOW, arrows),
            Outcome::Closed
        );
        assert_eq!(gate.session(), Some(Session::Adult));

        assert_eq!(wheel_digit(0, Input::Left), Some(1));
        assert_eq!(wheel_digit(1, Input::OkReleased), Some(5));
        assert_eq!(wheel_digit(2, Input::Right), Some(9));
        assert_eq!(wheel_digit(2, Input::Down), Some(0), "0 under 7 8 9");
        assert_eq!(wheel_digit(1, Input::Down), None, "Down moves the row");
        assert_eq!(wheel_digit(0, Input::Up), None);
        assert_eq!(wheel_digit(FIRST_EXTRA, Input::OkReleased), None);

        // From the top: two extra rows, then the wheel's rows.
        assert_eq!(move_focus(0, Input::Up, 2), FIRST_EXTRA + 1);
        assert_eq!(move_focus(FIRST_EXTRA + 1, Input::Up, 2), FIRST_EXTRA);
        assert_eq!(move_focus(FIRST_EXTRA, Input::Up, 2), FIRST_EXTRA);
        assert_eq!(move_focus(FIRST_EXTRA, Input::Down, 2), FIRST_EXTRA + 1);
        assert_eq!(move_focus(FIRST_EXTRA + 1, Input::Down, 2), 0);
        assert_eq!(move_focus(0, Input::Up, 0), 0, "no extra row");
        assert_eq!(move_focus(1, Input::Down, 0), 2);
        assert_eq!(move_focus(1, Input::Left, 2), 1);
    }

    #[test]
    fn on_the_7_8_9_row_down_types_0() {
        let (mut gate, _) = with_pin(None);
        gate.shut();
        for _ in 0..2 {
            gate.handle(Some(Input::Down), None, NOW, arrows);
        }
        for input in [Input::Down, Input::Left, Input::Down] {
            assert_eq!(
                gate.handle(Some(input), None, NOW, arrows),
                Outcome::Changed
            );
        }
        let Some(Screen::Pad(pad)) = gate.screen() else {
            panic!("PIN wheel");
        };
        assert_eq!(pad.digits, "070");
        assert_eq!(pad.focus, 2, "Down on 7 8 9 types, it doesn't move");
    }

    #[test]
    fn the_browser_shares_the_lockout_and_needs_a_pin() {
        let mut gate = Gate::open(None);
        assert_eq!(gate.check_pin("1234", NOW), Err(Note::None), "no PIN yet");
        assert!(!gate.set_web(true), "no web settings without a PIN");
        assert!(!gate.web());
        let (mut gate, _) = with_pin(None);
        assert!(gate.set_web(true) && gate.web());
        assert_eq!(
            gate.check_pin("0000", NOW),
            Err(Note::Wrong(WRONG_TRIES - 1))
        );
        assert_eq!(gate.check_pin("1234", NOW), Ok(()));
        for _ in 0..WRONG_TRIES {
            let _ = gate.check_pin("0000", NOW);
        }
        assert_eq!(
            gate.check_pin("1234", NOW),
            Err(Note::Locked(FIRST_LOCKOUT_MS))
        );
        // The PIN wheel on the TV meets the same lockout.
        gate.shut();
        type_digits(&mut gate, "1234");
        assert_eq!(gate.session(), None);
        assert!(gate.set_network_name("living-room"));
        assert!(!gate.set_network_name("Living Room"));
        assert_eq!(gate.settings().network_name, "living-room");
    }

    /// 10:00 on day 100, local time.
    const TEN: LocalTime = LocalTime {
        day: 100,
        ms: 10 * 60 * 60 * 1000,
    };

    const MINUTE: u64 = 60 * 1000;

    const HOUR: u64 = 60 * MINUTE;

    /// The same `minutes` and `hours` on every day.
    fn kids_choice(minutes: u32, hours: Option<Hours>) -> KidsChoice {
        KidsChoice {
            on: true,
            apps: BTreeSet::new(),
            days: Some([KidsDay { minutes, hours }; 7]),
            signs: None,
            smarttube: None,
        }
    }

    /// A kids' session at [`TEN`] with a `minutes` limit and PIN 1234.
    fn kids_with_limit(dir: Option<PathBuf>, minutes: u32) -> Gate {
        let (mut gate, _) = with_pin(dir);
        assert!(gate.set_kids_all(kids_choice(minutes, None)));
        gate.set_local(TEN);
        gate.shut();
        assert_eq!(
            gate.handle(Some(Input::OkReleased), None, NOW, arrows),
            Outcome::Closed
        );
        assert_eq!(gate.session(), Some(Session::Kids));
        gate
    }

    #[test]
    fn the_kids_time_warns_three_times_before_the_end_then_shuts() {
        let mut gate = kids_with_limit(None, 30);
        assert_eq!(gate.kids_left_ms(TEN), Some(30 * MINUTE));
        assert_eq!(gate.kids_next_ms(TEN), Some(25 * MINUTE));
        assert_eq!(gate.count_kids(24 * MINUTE, TEN), KidsClock::Running);
        assert_eq!(gate.kids_next_ms(TEN), Some(MINUTE));
        assert_eq!(
            gate.count_kids(MINUTE, TEN),
            KidsClock::Warn(KidsWarning::Yellow)
        );
        assert_eq!(
            gate.count_kids(10_000, TEN),
            KidsClock::Running,
            "each sign shows once"
        );
        assert_eq!(gate.kids_next_ms(TEN), Some(4 * MINUTE - 10_000));
        assert_eq!(
            gate.count_kids(4 * MINUTE - 10_000, TEN),
            KidsClock::Warn(KidsWarning::Red)
        );
        assert_eq!(gate.kids_next_ms(TEN), Some(45_000));
        assert_eq!(
            gate.count_kids(45_000, TEN),
            KidsClock::Warn(KidsWarning::Countdown)
        );
        assert_eq!(gate.kids_next_ms(TEN), Some(15_000));
        assert_eq!(gate.count_kids(15_000, TEN), KidsClock::Over);
        assert_eq!(gate.session(), None);
        assert_eq!(gate.screen(), Some(&Screen::TimeUp));
        assert_eq!(gate.kids_used_ms(TEN), 30 * MINUTE);
        assert_eq!(gate.kids_left_ms(TEN), Some(0));

        // The adult profile still opens with the PIN.
        gate.handle(Some(Input::Right), None, NOW, arrows);
        assert_eq!(type_digits(&mut gate, "1234"), Outcome::Closed);
        assert_eq!(gate.session(), Some(Session::Adult));
        assert_eq!(
            gate.count_kids(MINUTE, TEN),
            KidsClock::Running,
            "the adult's time isn't counted"
        );
        assert_eq!(gate.kids_used_ms(TEN), 30 * MINUTE);
    }

    /// An app that opens over the gate is the kids', from each of its screens,
    /// but never without time left.
    #[test]
    fn an_app_over_the_gate_opens_the_kids_profile() {
        let mut gate = kids_with_limit(None, 30);
        assert_eq!(gate.enter_kids(), Outcome::Ignored, "somebody is in");
        gate.shut();
        assert_eq!(gate.enter_kids(), Outcome::Closed);
        assert_eq!(gate.session(), Some(Session::Kids));
        assert_eq!(gate.screen(), None);

        // From the PIN wheel, half typed.
        gate.shut();
        gate.handle(Some(Input::Right), None, NOW, arrows);
        gate.handle(Some(Input::OkReleased), None, NOW, arrows);
        type_digits(&mut gate, "12");
        assert_eq!(gate.enter_kids(), Outcome::Closed);
        assert_eq!(gate.session(), Some(Session::Kids));

        // The time is up: the screen that says so, as after OK on Kids.
        assert_eq!(gate.count_kids(30 * MINUTE, TEN), KidsClock::Over);
        gate.shut();
        assert!(!gate.waits_for_adult(), "the choice");
        assert_eq!(gate.enter_kids(), Outcome::Changed);
        assert_eq!(gate.session(), None);
        assert_eq!(gate.screen(), Some(&Screen::TimeUp));
        assert!(gate.waits_for_adult());

        // The adult's session stays the adult's.
        type_digits(&mut gate, "1234");
        assert_eq!(gate.enter_kids(), Outcome::Ignored);
        assert_eq!(gate.session(), Some(Session::Adult));

        // Without the kids' profile only the PIN opens Home.
        gate.set_kids(false);
        gate.shut();
        assert_eq!(gate.enter_kids(), Outcome::Ignored);
        assert_eq!(gate.session(), None);
    }

    /// The screen after the end of the kids' time (PROFILES.md § 2c): OK asks
    /// for more, and any other key opens the PIN wheel.
    #[test]
    fn when_the_time_is_up_ok_asks_and_any_other_key_wants_the_pin() {
        let mut gate = kids_with_limit(None, 30);
        assert_eq!(gate.count_kids(30 * MINUTE, TEN), KidsClock::Over);
        assert_eq!(gate.screen(), Some(&Screen::TimeUp));
        assert_eq!(gate.session(), None);
        assert!(!gate.secret_shown());
        assert_eq!(
            gate.handle(Some(Input::OkReleased), None, NOW, arrows),
            Outcome::Ask
        );
        assert_eq!(
            gate.screen(),
            Some(&Screen::TimeUp),
            "asking changes nothing"
        );
        let on_the_wheel = |gate: &Gate, digits: &str| {
            matches!(gate.screen(), Some(Screen::Pad(pad))
                if pad.step == Step::Unlock && pad.digits == digits && pad.focus == 0)
        };
        for key in [
            Input::Up,
            Input::Down,
            Input::Left,
            Input::Right,
            Input::Back,
        ] {
            assert_eq!(
                gate.handle(Some(key), None, NOW, arrows),
                Outcome::Changed,
                "{key:?}"
            );
            assert!(on_the_wheel(&gate, ""), "{key:?} types nothing");
            assert!(gate.secret_shown());
            assert_eq!(gate.other_key(None), Outcome::Ignored, "there already");
            gate.handle(Some(Input::Back), None, NOW, arrows);
            assert_eq!(gate.screen(), Some(&Screen::TimeUp));
        }
        // A key that the launcher doesn't get; a number key is a digit.
        assert_eq!(gate.other_key(None), Outcome::Changed);
        assert!(on_the_wheel(&gate, ""));
        gate.handle(Some(Input::Back), None, NOW, arrows);
        assert_eq!(type_digits(&mut gate, "1"), Outcome::Changed);
        assert!(on_the_wheel(&gate, "1"));
        assert_eq!(type_digits(&mut gate, "234"), Outcome::Closed);
        assert_eq!(gate.session(), Some(Session::Adult));

        // The adult's session ends: the choice; Kids leads back to the screen.
        gate.shut();
        assert_eq!(gate.screen(), Some(&Screen::Choose { adult: false }));
        assert_eq!(
            gate.handle(Some(Input::OkReleased), None, NOW, arrows),
            Outcome::Changed
        );
        assert_eq!(gate.screen(), Some(&Screen::TimeUp));
        // A new day: the kids' profile opens again.
        let tomorrow = LocalTime {
            day: TEN.day + 1,
            ms: 0,
        };
        assert!(!gate.renew(TEN));
        assert!(gate.renew(tomorrow));
        assert_eq!(gate.screen(), Some(&Screen::Choose { adult: false }));
        assert_eq!(gate.enter_kids(), Outcome::Closed);
    }

    /// More time from another place, a link of the kids' letter (PROFILES.md
    /// § 2c).
    #[test]
    fn a_grant_from_another_place_offers_the_kids_profile_again() {
        let mut gate = kids_with_limit(None, 30);
        assert_eq!(gate.count_kids(30 * MINUTE, TEN), KidsClock::Over);
        gate.grant(5, TEN);
        assert_eq!(gate.screen(), Some(&Screen::Choose { adult: false }));
        assert_eq!(gate.note(), Note::Added(5));
        assert_eq!(gate.session(), None, "it doesn't start by itself");
        assert_eq!(gate.kids_left_ms(TEN), Some(5 * MINUTE));
        gate.handle(Some(Input::OkReleased), None, NOW, arrows);
        assert_eq!(gate.session(), Some(Session::Kids));
        // During the session it only adds.
        gate.grant(15, TEN);
        assert_eq!(gate.screen(), None);
        assert_eq!(gate.kids_left_ms(TEN), Some(20 * MINUTE));
        assert_eq!(gate.count_kids(20 * MINUTE, TEN), KidsClock::Over);

        // The wheel with nothing typed gives way, a PIN half typed stays.
        gate.other_key(None);
        gate.grant(5, TEN);
        assert_eq!(gate.note(), Note::Added(5));
        gate.enter_kids();
        assert_eq!(gate.count_kids(5 * MINUTE, TEN), KidsClock::Over);
        type_digits(&mut gate, "12");
        gate.grant(5, TEN);
        assert!(matches!(gate.screen(), Some(Screen::Pad(pad)) if pad.digits == "12"));
        assert_eq!(type_digits(&mut gate, "34"), Outcome::Closed);
        assert_eq!(gate.session(), Some(Session::Adult));

        // An adult's lock waits for these minutes.
        gate.shut();
        gate.enter_kids();
        assert!(gate.lock_kids(Some(0), TEN));
        assert_eq!(gate.count_kids(0, TEN), KidsClock::Over);
        gate.grant(15, TEN);
        assert_eq!(gate.kids_left_ms(TEN), Some(15 * MINUTE));
    }

    #[test]
    fn when_the_time_is_up_the_adult_pin_adds_more() {
        let mut gate = kids_with_limit(None, 30);
        assert_eq!(gate.count_kids(30 * MINUTE, TEN), KidsClock::Over);
        // Two rows above the wheel's: +15 and +30 min.
        gate.other_key(None);
        let first = gate.extras(NOW).len() - 2;
        assert_eq!(
            gate.extras(NOW)[first..],
            [Extra::More(15), Extra::More(30)]
        );
        gate.handle(Some(Input::Up), None, NOW, arrows);
        gate.handle(Some(Input::OkReleased), None, NOW, arrows);
        assert!(
            matches!(gate.screen(), Some(Screen::Pad(pad)) if pad.step == Step::More(30)),
            "+30 min asks for the PIN"
        );
        assert!(gate.secret_shown());
        // Back: the wheel that opens the adult's profile.
        gate.handle(Some(Input::Back), None, NOW, arrows);
        assert!(matches!(gate.screen(), Some(Screen::Pad(pad)) if pad.step == Step::Unlock));
        gate.handle(Some(Input::Up), None, NOW, arrows);
        gate.handle(Some(Input::OkReleased), None, NOW, arrows);
        assert_eq!(type_digits(&mut gate, "9999"), Outcome::Changed);
        assert_eq!(gate.note(), Note::Wrong(WRONG_TRIES - 1));
        assert_eq!(gate.session(), None, "a wrong PIN adds nothing");
        assert_eq!(gate.kids_left_ms(TEN), Some(0));
        assert_eq!(type_digits(&mut gate, "1234"), Outcome::Closed);
        assert_eq!(gate.session(), Some(Session::Kids));
        assert_eq!(gate.kids_left_ms(TEN), Some(30 * MINUTE));
        assert_eq!(
            gate.count_kids(29 * MINUTE, TEN),
            KidsClock::Warn(KidsWarning::Red),
            "the most urgent sign only"
        );
        assert_eq!(
            gate.count_kids(MINUTE, TEN),
            KidsClock::Over,
            "the added time ends too"
        );
        assert_eq!(gate.kids_used_ms(TEN), 60 * MINUTE, "all of it was used");
    }

    /// The adult's lock from the settings page (PROFILES.md § 2b).
    #[test]
    fn an_adult_locks_the_kids_profile_now_or_in_5_minutes() {
        let dir = TempDir::new("kids-lock");
        let mut gate = kids_with_limit(Some(dir.0.clone()), 60);
        let at = |minutes: u64| LocalTime {
            ms: TEN.ms + minutes * MINUTE,
            ..TEN
        };
        assert_eq!(gate.kids_lock_ms(TEN), None);
        // In 5 minutes: the signs come as at the end of the day's time.
        assert!(gate.lock_kids(Some(5), TEN));
        assert_eq!(gate.kids_left_ms(TEN), Some(5 * MINUTE));
        assert_eq!(
            gate.count_kids(0, TEN),
            KidsClock::Warn(KidsWarning::Yellow)
        );
        assert_eq!(
            gate.count_kids(4 * MINUTE, at(4)),
            KidsClock::Warn(KidsWarning::Red)
        );
        assert_eq!(gate.count_kids(MINUTE, at(5)), KidsClock::Over);
        assert_eq!(gate.session(), None);
        assert_eq!(gate.screen(), Some(&Screen::TimeUp));
        assert_eq!(gate.kids_used_ms(at(5)), 5 * MINUTE);

        // More time needs the PIN: the +15 row.
        gate.other_key(None);
        gate.handle(Some(Input::Up), None, NOW, arrows);
        gate.handle(Some(Input::Up), None, NOW, arrows);
        gate.handle(Some(Input::OkReleased), None, NOW, arrows);
        assert_eq!(type_digits(&mut gate, "1234"), Outcome::Closed);
        assert_eq!(
            gate.kids_left_ms(at(5)),
            Some(15 * MINUTE),
            "15 minutes, not the rest of the day's hour"
        );
        assert_eq!(gate.count_kids(15 * MINUTE, at(20)), KidsClock::Over);
        assert_eq!(gate.kids_lock_ms(at(20)), Some(0));

        // It survives a restart; an adult opens it again.
        let mut gate = Gate::open(Some(dir.0.clone()));
        gate.set_local(at(20));
        assert_eq!(gate.kids_lock_ms(at(20)), Some(0));
        assert_eq!(gate.enter_kids(), Outcome::Changed);
        assert!(gate.lock_kids(None, at(20)));
        assert_eq!(gate.screen(), Some(&Screen::Choose { adult: false }));
        assert_eq!(gate.note(), Note::None);
        assert_eq!(gate.kids_left_ms(at(20)), Some(40 * MINUTE));
        assert_eq!(gate.enter_kids(), Outcome::Closed);

        // Now: the next count ends the session. The adult's isn't touched.
        assert!(gate.lock_kids(Some(0), at(21)));
        assert_eq!(gate.count_kids(0, at(21)), KidsClock::Over);
        assert_eq!(gate.screen(), Some(&Screen::TimeUp));
    }

    /// A lock late in the evening holds past midnight, until 5:00. It also
    /// works on a day without a limit.
    #[test]
    fn a_lock_holds_until_the_morning() {
        let (mut gate, _) = with_pin(None);
        gate.set_kids(true);
        kids_unlimited(&mut gate);
        let evening = LocalTime {
            day: 100,
            ms: 24 * HOUR - 2 * MINUTE,
        };
        let on = |day: i64, ms: u64| LocalTime { day, ms };
        gate.set_local(evening);
        gate.shut();
        assert!(gate.lock_kids(Some(5), evening));
        assert_eq!(gate.note(), Note::None, "not yet");
        assert_eq!(gate.kids_left_ms(evening), Some(5 * MINUTE));
        assert_eq!(gate.kids_left_ms(on(101, MINUTE)), Some(2 * MINUTE));
        assert_eq!(gate.kids_left_ms(on(101, 3 * MINUTE)), Some(0));
        assert_eq!(gate.kids_left_ms(on(101, 5 * HOUR - 1)), Some(0));
        assert_eq!(gate.kids_left_ms(on(101, 5 * HOUR)), None);
        // At 4:00 it is short, at 5:00 it lasts until the next morning.
        assert!(gate.lock_kids(Some(0), on(101, 4 * HOUR)));
        assert_eq!(gate.note(), Note::KidsLocked);
        assert_eq!(gate.kids_left_ms(on(101, 5 * HOUR)), None);
        assert!(gate.lock_kids(Some(0), on(101, 5 * HOUR)));
        assert_eq!(gate.kids_left_ms(on(101, 23 * HOUR)), Some(0));
        assert_eq!(gate.kids_left_ms(on(102, 5 * HOUR)), None);
    }

    /// `kids-time.toml` of the version before the lock.
    #[test]
    fn the_kids_time_of_an_older_version_loads() {
        let dir = TempDir::new("kids-time-old");
        fs::write(
            dir.0.join(TIME_FILE),
            "day = 100\nused_ms = 600000\nmore_ms = 0\n",
        )
        .unwrap();
        let gate = Gate::open(Some(dir.0.clone()));
        assert_eq!(gate.kids_used_ms(TEN), 10 * MINUTE);
        assert_eq!(gate.kids_lock_ms(TEN), None);
    }

    /// Without a PIN nothing guards the adult's profile: another key leads to
    /// the choice.
    #[test]
    fn without_a_pin_another_key_leads_to_the_choice() {
        let mut gate = Gate::open(None);
        assert!(gate.set_kids_all(kids_choice(30, None)));
        gate.set_local(TEN);
        gate.shut();
        gate.handle(Some(Input::OkReleased), None, NOW, arrows);
        assert_eq!(gate.count_kids(30 * MINUTE, TEN), KidsClock::Over);
        assert_eq!(gate.other_key(None), Outcome::Changed);
        assert_eq!(gate.screen(), Some(&Screen::Choose { adult: true }));
        assert_eq!(
            gate.handle(Some(Input::OkReleased), None, NOW, arrows),
            Outcome::Closed
        );
        assert_eq!(gate.session(), Some(Session::Adult));
    }

    #[test]
    fn the_hours_end_the_kids_time_and_may_run_past_midnight() {
        let evening = Hours::new(20 * 60, 2 * 60);
        assert_eq!(evening.left_ms(21 * HOUR), 5 * HOUR);
        assert_eq!(evening.left_ms(HOUR), HOUR);
        assert_eq!(evening.left_ms(12 * HOUR), 0);
        let day = Hours::new(8 * 60, 20 * 60);
        assert_eq!(day.left_ms(7 * HOUR), 0, "before the hours");
        assert_eq!(day.left_ms(20 * HOUR - MINUTE), MINUTE);
        assert_eq!(day.left_ms(20 * HOUR), 0, "the end is outside");
        assert!(!Hours::new(600, 600).valid());
        assert!(!Hours::new(0, 24 * 60).valid());

        let (mut gate, _) = with_pin(None);
        assert!(gate.set_kids_all(kids_choice(0, Some(day))));
        // Before the hours: the time is up at once.
        gate.set_local(LocalTime {
            day: 100,
            ms: 7 * HOUR,
        });
        gate.shut();
        assert_eq!(
            gate.handle(Some(Input::OkReleased), None, NOW, arrows),
            Outcome::Changed
        );
        assert_eq!(gate.screen(), Some(&Screen::TimeUp));
        // Inside them: the kids' Home until the end.
        let late = LocalTime {
            day: 100,
            ms: 20 * HOUR - MINUTE,
        };
        assert!(gate.renew(late));
        assert_eq!(
            gate.handle(Some(Input::OkReleased), None, NOW, arrows),
            Outcome::Closed
        );
        assert_eq!(gate.count_kids(0, late), KidsClock::Warn(KidsWarning::Red));
        let end = LocalTime {
            day: 100,
            ms: 20 * HOUR,
        };
        assert_eq!(gate.count_kids(MINUTE, end), KidsClock::Over);
    }

    #[test]
    fn the_kids_time_survives_a_restart_and_starts_again_the_next_day() {
        let dir = TempDir::new("kids-time");
        let mut gate = kids_with_limit(Some(dir.0.clone()), 60);
        gate.count_kids(20 * MINUTE, TEN);
        let reopened = Gate::open(Some(dir.0.clone()));
        assert_eq!(reopened.kids_used_ms(TEN), 20 * MINUTE);
        assert_eq!(reopened.kids_left_ms(TEN), Some(40 * MINUTE));
        let tomorrow = LocalTime {
            day: TEN.day + 1,
            ms: TEN.ms,
        };
        assert_eq!(reopened.kids_used_ms(tomorrow), 0);
        assert_eq!(reopened.kids_left_ms(tomorrow), Some(60 * MINUTE));
    }

    #[test]
    fn an_hour_a_day_from_8_to_20_until_the_days_are_set() {
        let dir = TempDir::new("kids-default");
        let mut gate = Gate::open(Some(dir.0.clone()));
        gate.set_kids(true);
        let at = |hour: u64| LocalTime {
            ms: hour * HOUR,
            ..TEN
        };
        let check = |gate: &Gate, why: &str| {
            assert_eq!(gate.settings().kids_days, [DEFAULT_KIDS_DAY; 7], "{why}");
            assert_eq!(gate.kids_left_ms(at(7)), Some(0), "{why}");
            assert_eq!(gate.kids_left_ms(TEN), Some(HOUR), "{why}");
            assert_eq!(gate.kids_left_ms(at(20)), Some(0), "{why}");
        };
        check(&gate, "a new file");
        check(&Gate::open(Some(dir.0.clone())), "after a restart");

        // A file from a version without the default: seven empty days, or
        // no days at all.
        let path = dir.0.join(SETTINGS_FILE);
        let empty = format!("kids = true\n{}", "[[kids_days]]\nminutes = 0\n".repeat(7));
        for old in [empty.as_str(), "kids = true\n"] {
            fs::write(&path, old).unwrap();
            check(&Gate::open(Some(dir.0.clone())), old);
        }
        assert!(!dir.0.join("profiles.toml.bak").exists());

        // One day with a limit: an adult set the days, so all of them stay.
        let one = empty.replacen("minutes = 0", "minutes = 30", 1);
        fs::write(&path, one).unwrap();
        let days = Settings::load(&dir.0).kids_days;
        assert_eq!(days[0].minutes, 30);
        assert_eq!(days[1], KidsDay::default());
    }

    #[test]
    fn no_limit_on_any_day_stays_when_an_adult_sets_it() {
        let dir = TempDir::new("kids-unlimited");
        let mut gate = Gate::open(Some(dir.0.clone()));
        let text = || fs::read_to_string(dir.0.join(SETTINGS_FILE)).unwrap();
        kids_unlimited(&mut gate);
        assert_eq!(gate.kids_left_ms(TEN), None);
        assert!(text().contains("kids_unlimited = true"));
        let mut reopened = Gate::open(Some(dir.0.clone()));
        assert_eq!(reopened.settings(), gate.settings());
        assert_eq!(reopened.kids_left_ms(TEN), None);
        // A limit again: an older version can read the file.
        assert!(reopened.set_kids_all(kids_choice(30, None)));
        assert!(!text().contains("kids_unlimited"));
    }

    #[test]
    fn the_signs_blink_as_an_adult_sets_them() {
        let dir = TempDir::new("kids-signs");
        let mut gate = Gate::open(Some(dir.0.clone()));
        let text = || fs::read_to_string(dir.0.join(SETTINGS_FILE)).unwrap();
        let choice = |signs| KidsChoice {
            signs,
            ..kids_choice(30, None)
        };
        assert!(gate.set_kids_all(choice(None)));
        assert_eq!(gate.settings().kids_signs, DEFAULT_SIGNS);
        // An older version can read the file.
        assert!(!text().contains("kids_signs"));

        let signs = [(10, 20), (0, 5), (15, 15)].map(|(times, seconds)| Blink { times, seconds });
        assert!(gate.set_kids_all(choice(Some(signs))));
        let reopened = Gate::open(Some(dir.0.clone()));
        assert_eq!(reopened.settings(), gate.settings());
        assert_eq!(
            KidsWarning::ALL.map(|warning| reopened.settings().kids_sign(warning)),
            signs,
            "from the first sign to the last"
        );
        assert!(gate.set_kids_all(choice(None)));
        assert_eq!(
            gate.settings().kids_signs,
            signs,
            "a page without them keeps them"
        );
        assert!(gate.set_kids_all(choice(Some(DEFAULT_SIGNS))));
        assert!(!text().contains("kids_signs"));
    }

    #[test]
    fn smarttube_in_place_of_youtube_is_off_until_an_adult_turns_it_on() {
        let dir = TempDir::new("kids-smarttube");
        let mut gate = Gate::open(Some(dir.0.clone()));
        let text = || fs::read_to_string(dir.0.join(SETTINGS_FILE)).unwrap();
        let choice = |smarttube| KidsChoice {
            smarttube,
            ..kids_choice(30, None)
        };
        assert!(gate.set_kids_all(choice(None)));
        assert!(!gate.settings().kids_smarttube);
        // An older version can read the file.
        assert!(!text().contains("kids_smarttube"));
        assert!(gate.set_kids_all(choice(Some(true))));
        assert!(gate.set_kids_all(choice(None)), "a page without it");
        let reopened = Gate::open(Some(dir.0.clone()));
        assert!(reopened.settings().kids_smarttube);
        assert_eq!(reopened.settings(), gate.settings());
        assert!(gate.set_kids_all(choice(Some(false))));
        assert!(!text().contains("kids_smarttube"));
    }

    #[test]
    fn the_browsers_days_are_checked() {
        let mut gate = Gate::open(None);
        assert!(gate.set_kids_all(kids_choice(5000, Some(Hours::new(600, 600)))));
        assert_eq!(gate.settings().kids_day(0).minutes, MAX_KIDS_MINUTES);
        assert_eq!(
            gate.settings().kids_day(0).hours,
            None,
            "hours that can't be"
        );
        let kept = gate.settings().kids_days;
        assert!(gate.set_kids_all(KidsChoice {
            days: None,
            ..kids_choice(0, None)
        }));
        assert_eq!(
            gate.settings().kids_days,
            kept,
            "a page without days keeps them"
        );
    }

    #[test]
    fn each_day_of_the_week_has_its_own_limit() {
        // Day 100 after 1970-01-01 was a Saturday.
        assert_eq!(TEN.weekday(), 5);
        assert_eq!(LocalTime { day: 0, ms: 0 }.weekday(), 3, "a Thursday");
        assert_eq!(LocalTime { day: -1, ms: 0 }.weekday(), 2);
        let (mut gate, _) = with_pin(None);
        let mut days = [KidsDay::default(); 7];
        days[5].minutes = 120;
        days[6].hours = Some(Hours::new(9 * 60, 12 * 60));
        assert!(gate.set_kids_all(KidsChoice {
            days: Some(days),
            ..kids_choice(0, None)
        }));
        assert_eq!(gate.kids_left_ms(TEN), Some(120 * MINUTE), "Saturday");
        let sunday = LocalTime {
            day: TEN.day + 1,
            ms: TEN.ms,
        };
        assert_eq!(gate.kids_left_ms(sunday), Some(2 * HOUR), "until 12:00");
        let monday = LocalTime {
            day: TEN.day + 2,
            ms: TEN.ms,
        };
        assert_eq!(gate.kids_left_ms(monday), None, "no limit on Monday");
        // A Monday session never ends, but its time counts for the page.
        gate.set_local(monday);
        gate.shut();
        gate.handle(Some(Input::OkReleased), None, NOW, arrows);
        assert_eq!(gate.count_kids(10 * HOUR, monday), KidsClock::Running);
        assert_eq!(gate.kids_used_ms(monday), 10 * HOUR);
        assert_eq!(gate.kids_next_ms(monday), None);
    }

    #[test]
    fn the_local_day_follows_the_time_zone() {
        // 1970-01-02 01:00 UTC.
        let unix = i64::try_from(25 * HOUR).unwrap();
        assert_eq!(LocalTime::new(unix, 0), LocalTime { day: 1, ms: HOUR });
        assert_eq!(
            LocalTime::new(unix, -2 * 3600),
            LocalTime {
                day: 0,
                ms: 23 * HOUR
            }
        );
        assert_eq!(
            LocalTime::new(unix, 2 * 3600),
            LocalTime {
                day: 1,
                ms: 3 * HOUR
            }
        );
        assert_eq!(
            LocalTime::new(-1, 0),
            LocalTime {
                day: -1,
                ms: DAY_MS - 1
            }
        );
    }

    #[test]
    fn a_broken_settings_file_is_set_aside() {
        let dir = TempDir::new("broken");
        fs::write(dir.0.join(SETTINGS_FILE), "kids = maybe").unwrap();
        assert_eq!(Settings::load(&dir.0), Settings::default());
        assert!(dir.0.join("profiles.toml.bak").exists());
    }
}
