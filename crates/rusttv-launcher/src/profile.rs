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
use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use rusttv_history::stage::Moment;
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

/// Without "ask on every return", the gate shuts after RustTV was off the
/// screen this long.
pub(crate) const AWAY_LOCK: Duration = Duration::from_secs(15 * 60);

/// How long a PIN reset asked for from the computer stays open (TV uptime).
pub(crate) const RESET_VALID_MS: u64 = 15 * 60 * 1000;

/// The profiles' settings, next to `order.toml`.
const SETTINGS_FILE: &str = "profiles.toml";

/// The lockout state.
const LOCKOUT_FILE: &str = "pin-lockout.toml";

/// A PIN reset the computer asked for (the history door writes it).
pub(crate) const RESET_FILE: &str = "pin-reset.toml";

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
    /// Ask again on every return to Home; else only after [`AWAY_LOCK`].
    #[serde(default = "yes")]
    pub every_return: bool,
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
}

fn yes() -> bool {
    true
}

/// The network name until the person picks one.
pub(crate) const DEFAULT_NAME: &str = "rusttv";

fn default_name() -> String {
    DEFAULT_NAME.to_owned()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            kids: false,
            kids_apps: BTreeSet::new(),
            every_return: true,
            pin: None,
            recovery: None,
            network_name: default_name(),
            web: false,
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
        toml::from_str(&text).unwrap_or_else(|error| {
            log::warn!("ignoring {}: {error}", path.display());
            set_aside(&path);
            Self::default()
        })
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
}

fn set_aside(path: &Path) {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".bak");
    if let Err(error) = fs::rename(path, PathBuf::from(backup)) {
        log::warn!("keeping {} failed: {error}", path.display());
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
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
}

/// What [`Gate::handle`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The key wasn't for the gate.
    Ignored,
    /// The gate changed: draw it again.
    Changed,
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
}

impl Gate {
    /// Reads the settings in `dir`; the gate starts shut when they guard
    /// Home (after a restart nobody is signed in).
    pub fn open(dir: Option<PathBuf>) -> Self {
        let settings = dir.as_deref().map(Settings::load).unwrap_or_default();
        let lockout = Lockout::open(dir.clone());
        let mut gate = Self {
            dir,
            settings,
            lockout,
            session: Some(Session::Adult),
            screen: None,
            note: Note::None,
            from_settings: false,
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
        extras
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

    /// The launcher is back after `away` off the screen: shuts the gate on
    /// every return, or after [`AWAY_LOCK`]. Returns whether it shut.
    pub fn resumed(&mut self, away: Duration) -> bool {
        if self.session.is_none() || !self.settings.guarded() {
            return false;
        }
        if self.settings.every_return || away >= AWAY_LOCK {
            self.shut();
            return true;
        }
        false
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

    /// Settings: shows or hides an app in the kids' profile.
    pub fn toggle_kids_app(&mut self, id: &str) {
        if !self.settings.kids_apps.remove(id) {
            self.settings.kids_apps.insert(id.to_owned());
        }
        self.save();
    }

    /// Settings: ask on every return to Home, or only after a while.
    pub fn set_every_return(&mut self, on: bool) {
        self.settings.every_return = on;
        self.save();
    }

    /// The browser's settings page: the kids' profile, when to ask, and
    /// its apps, in one change. Returns whether it was saved.
    pub fn set_kids_all(&mut self, on: bool, every_return: bool, apps: BTreeSet<String>) -> bool {
        self.settings.kids = on;
        self.settings.every_return = every_return;
        self.settings.kids_apps = apps;
        self.save()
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
            Some(Input::OkReleased) if !adult => {
                self.session = Some(Session::Kids);
                self.note = Note::None;
                self.close()
            }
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
                pad.digits.push(char::from(b'0' + digit.min(9)));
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
                self.screen = Some(Screen::Choose { adult: true });
                Outcome::Changed
            }
            // Only the PIN guards Home: nowhere to go back to.
            Step::Unlock => Outcome::Changed,
            Step::Recover => {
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
        let checked = matches!(pad.step, Step::Unlock | Step::Recover | Step::Check(_));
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
        gate.set_kids(true);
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
        gate.set_kids(true);
        gate.toggle_kids_app("kids/.Main");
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
    fn the_gate_shuts_on_every_return_or_only_after_a_while() {
        let (mut gate, _) = with_pin(None);
        assert!(gate.resumed(Duration::from_secs(1)));
        type_digits(&mut gate, "1234");
        gate.set_every_return(false);
        assert!(!gate.resumed(Duration::from_secs(60)));
        assert_eq!(gate.session(), Some(Session::Adult));
        assert!(gate.resumed(AWAY_LOCK));
        assert_eq!(gate.session(), None);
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

    #[test]
    fn a_broken_settings_file_is_set_aside() {
        let dir = TempDir::new("broken");
        fs::write(dir.0.join(SETTINGS_FILE), "kids = maybe").unwrap();
        assert_eq!(Settings::load(&dir.0), Settings::default());
        assert!(dir.0.join("profiles.toml.bak").exists());
    }
}
