//! The profile choice and the PIN wheel in the window (PROFILES.md), and
//! the Settings sections that change them. The logic is in profile.rs.

use std::time::Duration;

use rusttv_history::stage::Moment;
use rusttv_remote::protocol::{HomeMode, HomeView};
use slint::{ComponentHandle as _, Model as _, ModelRc, SharedString, TimerMode, VecModel};

use super::settings_view::{arrow_value, duration_text, row, to_i32};
use super::{Controller, HomeWindow, SettingsRow, Strings, input_for_key};
use crate::history::History;
use crate::model::Input;
use crate::platform::{KidsSign, PointerState};
use crate::profile::{
    Extra, Guarded, KidsClock, KidsWarning, LocalTime, Note, Outcome, Screen, Session, Step,
};
use crate::settings::{NetworkRow, PinRow, ProfileAction, Profiles, SettingsPage};
use crate::{app_settings, localtube};

/// The gate's `Mode` value (home.slint).
pub(super) const GATE_MODE: i32 = 14;

/// The text prompt's tab for the network name (it isn't a platform tab).
pub(super) const NETWORK_PROMPT: &str = "rusttv:network";

/// The kids' time is counted at least this often (PROFILES.md § 2a), and at
/// each sign and at the end.
const KIDS_TICK: Duration = Duration::from_secs(10);

/// The first count: the session is open, and its first sign can be due.
const KIDS_FIRST: Duration = Duration::from_millis(500);

/// How long the yellow and the red lock blink, in seconds.
const YELLOW_S: u32 = 30;
const RED_S: u32 = 15;

/// What phones get while the gate is open: no tiles, input dropped.
pub(super) fn locked_view() -> HomeView {
    HomeView {
        tiles: Vec::new(),
        focused: None,
        folder: None,
        mode: HomeMode::Review,
        text: None,
        menu: None,
        hidden: Vec::new(),
    }
}

/// `gate-title` and `gate-hint` kinds (home.slint).
fn screen_kind(screen: &Screen) -> i32 {
    match screen {
        Screen::Choose { .. } => 0,
        Screen::Pad(pad) => match pad.step {
            Step::Unlock => 1,
            Step::Recover => 2,
            Step::Check(_) => 3,
            Step::New { .. } => 4,
            Step::Repeat { .. } => 5,
            Step::More(_) => 10,
        },
        Screen::Arrows { .. } => 6,
        Screen::Code(_) => 7,
        Screen::TimeUp => 8,
    }
}

impl Controller {
    /// The TV's clock for the lockout: the history thread's (it counts
    /// standby and knows the boot), else this process's time.
    pub(super) fn tv_moment(&self) -> Moment {
        History::get()
            .and_then(History::moment)
            .unwrap_or_else(|| Moment {
                boot: 0,
                ms: u64::try_from((self.clock)().as_millis()).unwrap_or(u64::MAX),
            })
    }

    /// A key while the gate is open: number keys type, the rest works the
    /// PIN wheel or the profile choice. Returns whether it was used.
    pub(super) fn gate_key(&mut self, text: &str, pressed: bool, repeat: bool) -> bool {
        // A held key acts once: on the wheel, Left and Right type a digit.
        if repeat {
            return true;
        }
        let digit = match text.as_bytes() {
            [byte @ b'0'..=b'9'] => Some(byte - b'0'),
            _ => None,
        };
        let input = if digit.is_some() {
            if !pressed {
                return true;
            }
            None
        } else {
            match input_for_key(text, pressed) {
                // OK acts on release, so the press that opened the gate's
                // screen can't press a key on it.
                Some(Input::OkPressed) => return true,
                None => {
                    if pressed {
                        self.other_key();
                    }
                    return true;
                }
                Some(input) => Some(input),
            }
        };
        self.hide_pointer();
        let now = self.tv_moment();
        self.gate.set_local(self.local_time());
        let outcome = {
            let platform = &mut self.platform;
            self.gate
                .handle(input, digit, now, || platform.random_code())
        };
        self.gate_after(outcome);
        true
    }

    /// Opens the kids' profile as OK on Kids does ([`crate::profile::Gate::enter_kids`]).
    pub(super) fn enter_kids(&mut self) -> Outcome {
        self.gate.set_local(self.local_time());
        let outcome = self.gate.enter_kids();
        self.gate_after(outcome);
        outcome
    }

    pub(super) fn gate_after(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Ignored => {}
            Outcome::Changed => {
                self.keep_wanted();
                self.render();
            }
            Outcome::Ask => self.ask_for_more(),
            Outcome::Closed => {
                self.sync_session();
                self.refresh_profiles();
                // The PIN went: so did the settings page in a browser.
                if self.web_running != self.gate.web() {
                    self.restart_remote();
                }
                // Under another app Home doesn't rest.
                if !self.away {
                    self.restart_idle();
                }
                self.render();
                // The key's app waited for the PIN.
                if let Some(id) = self.wanted.take() {
                    self.launch_elsewhere(&id);
                }
            }
        }
    }

    /// Home follows the session: the kids' Home or the person's own.
    pub(super) fn sync_session(&mut self) {
        let kids = (self.gate.session() == Some(Session::Kids))
            .then(|| self.gate.settings().kids_apps.clone());
        let before = self.home.kids();
        self.home.set_kids(kids);
        self.sync_profiles_tile();
        if before || self.home.kids() {
            // Other tiles: draw them again, with their hero.
            self.shown.clear();
            self.hero = None;
        }
        self.arm_kids_clock();
        self.tell_apps();
        self.sync_wallpaper();
    }

    /// LocalTube TV (LOCALTUBE_TV.md § 3) and the apps with a form (APPS.md)
    /// follow the session, too. While nobody is signed in the last session
    /// counts: only an adult's sign-in ends the kids' one.
    fn tell_apps(&mut self) {
        let (Some(_), Some(files)) = (self.gate.session(), self.files()) else {
            return;
        };
        match localtube::set_kids(&files, self.gate.kids()) {
            Ok(true) => {
                self.platform.localtube_changed();
                for package in app_settings::allowed(&files) {
                    self.platform.app_changed(&package);
                }
            }
            Ok(false) => {}
            Err(error) => log::warn!("recording the kids' session failed: {error}"),
        }
    }

    /// "Change profile" is on the adult's Home while the kids' profile is
    /// on (PROFILES.md § 1).
    fn sync_profiles_tile(&mut self) {
        if self.home.set_profiles_tile(self.gate.settings().kids) {
            self.save_order();
        }
    }

    /// The tile's name, "Change profile".
    pub(super) fn change_profile_name(&self) -> SharedString {
        self.window
            .upgrade()
            .map(|window| window.global::<Strings>().invoke_change_profile())
            .unwrap_or_default()
    }

    /// The TV's local clock, for the kids' day and hours.
    pub(super) fn local_time(&self) -> LocalTime {
        let unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| {
                i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
            });
        LocalTime::new(unix_ms, self.platform.utc_offset_secs())
    }

    /// Counts the kids' time while their session runs, also on a day without
    /// a limit; stops counting otherwise.
    fn arm_kids_clock(&mut self) {
        self.tell_kids();
        self.sync_youtube_key();
        if !self.gate.kids() {
            self.kids_timer.stop();
            if self.kids_at.take().is_some() {
                self.platform.kids_sign(None);
            }
            return;
        }
        if self.kids_timer.running() {
            return;
        }
        self.kids_at = Some((self.clock)());
        self.next_kids_count(KIDS_FIRST);
    }

    fn next_kids_count(&self, after: Duration) {
        let me = self.me.clone();
        self.kids_timer
            .start(TimerMode::SingleShot, after, move || {
                if let Some(controller) = me.upgrade() {
                    controller.borrow_mut().count_kids();
                }
            });
    }

    /// The settings page locks the kids' profile, now or in some minutes, or
    /// opens it again (`None`; PROFILES.md § 2b). Returns whether it was saved.
    pub(super) fn lock_kids(&mut self, minutes: Option<u32>) -> bool {
        let saved = self.gate.lock_kids(minutes, self.local_time());
        self.kids_time_changed();
        saved
    }

    /// An adult changed the kids' time from another place.
    pub(super) fn kids_time_changed(&mut self) {
        if self.gate.kids() {
            // A sign of the end before doesn't count now.
            self.platform.kids_sign(None);
            self.count_kids();
        } else {
            self.keep_wanted();
            self.render();
        }
    }

    /// Tells the listener whether the kids' profile is in use, for `/kids`
    /// (PROFILES.md § 10).
    pub(super) fn tell_kids(&self) {
        if let Some(link) = &self.remote {
            link.remote().set_kids(self.gate.kids());
        }
    }

    /// One count of the kids' time: the time since the last count, while
    /// the screen is on. A long gap (the process stopped) counts as two
    /// ticks at most.
    fn count_kids(&mut self) {
        let now = (self.clock)();
        let since = self
            .kids_at
            .replace(now)
            .map_or(Duration::ZERO, |at| now.saturating_sub(at))
            .min(KIDS_TICK * 2);
        let ms = if self.platform.screen_on() {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        } else {
            0
        };
        let now = self.local_time();
        match self.gate.count_kids(ms, now) {
            KidsClock::Running => {}
            KidsClock::Warn(warning) => self.warn_kids(warning, now),
            KidsClock::Over => {
                if self.away {
                    // The app in front gives way to Home, which says why.
                    self.platform.go_home();
                }
                self.leave_for_gate();
                return;
            }
        }
        let next = self
            .gate
            .kids_next_ms(now)
            .map_or(KIDS_TICK, |ms| Duration::from_millis(ms).min(KIDS_TICK));
        // A little later than exact: never twice for one moment.
        self.next_kids_count(next + Duration::from_millis(20));
    }

    /// Shows that the kids' time ends soon: over any app through the pointer's
    /// service. Without it only RustTV's own screen can say so.
    fn warn_kids(&mut self, warning: KidsWarning, now: LocalTime) {
        let left = self.gate.kids_left_ms(now).unwrap_or_default();
        let sign = match warning {
            KidsWarning::Yellow | KidsWarning::Red => {
                let red = warning == KidsWarning::Red;
                KidsSign::Lock {
                    red,
                    text: self.duration_text(left),
                    seconds: if red { RED_S } else { YELLOW_S },
                }
            }
            KidsWarning::Countdown => {
                KidsSign::Countdown(u32::try_from(left.div_ceil(1000)).unwrap_or(0))
            }
        };
        if self.platform.pointer_state() == PointerState::Ready {
            self.platform.kids_sign(Some(&sign));
        } else if !self.away
            && let Some(window) = self.window.upgrade()
        {
            let seconds = i32::try_from(left.div_ceil(1000)).unwrap_or(i32::MAX);
            self.show_toast(window.global::<Strings>().invoke_kids_time_warn(seconds));
        }
    }

    /// Shuts the gate now ("Change profile" on Home, "Leave the adult
    /// profile" in Settings): every page closes.
    pub(super) fn gate_shut(&mut self) {
        self.gate.shut();
        self.leave_for_gate();
    }

    /// The TV's screen went off: the adult profile closes (PROFILES.md
    /// § 1). A return to Home from an app keeps the profile.
    pub(super) fn gate_slept(&mut self) {
        if self.gate.slept() {
            self.leave_for_gate();
        }
    }

    /// The gate shut: Settings and the pages over Home close, and the
    /// phones get the locked view.
    fn leave_for_gate(&mut self) {
        if self.settings.is_some() {
            self.settings = None;
            self.home.close_settings();
        }
        self.close_quick_view();
        self.wanted = None;
        self.arm_kids_clock();
        self.render();
    }

    /// The gate's screen in the window, the window's secure flag while a PIN
    /// or code is typed or shown, and the watch on the remote's other keys.
    pub(super) fn render_gate(&mut self, window: &HomeWindow) {
        let watch = self.gate.screen() == Some(&Screen::TimeUp);
        if watch != self.keys_watched {
            self.keys_watched = watch;
            self.platform.watch_keys(watch);
        }
        let secure = self.gate.secret_shown();
        if secure != self.gate_secure {
            self.gate_secure = secure;
            self.platform.set_secure(secure);
        }
        let Some(screen) = self.gate.screen().cloned() else {
            window.set_gate_screen(0);
            return;
        };
        let strings = window.global::<Strings>();
        let kind = match screen_kind(&screen) {
            8 if self.gate.kids_lock_ms(self.local_time()) == Some(0) => 9,
            kind => kind,
        };
        window.set_gate_title(match &screen {
            Screen::Pad(pad) if let Step::More(minutes) = pad.step => {
                strings.invoke_gate_more_title(i32::try_from(minutes).unwrap_or(0))
            }
            _ => strings.invoke_gate_title(kind),
        });
        window.set_gate_hint(strings.invoke_gate_hint(kind));
        let now = self.tv_moment();
        let note = match self.gate.note() {
            // The time left now, not when the lockout started.
            Note::Locked(_) => {
                let left = self.gate.locked_ms(now);
                if left == 0 {
                    SharedString::new()
                } else {
                    strings.invoke_gate_note(2, duration_text(window, left).into())
                }
            }
            Note::None => SharedString::new(),
            Note::Wrong(left) => strings.invoke_gate_note(1, left.to_string().into()),
            Note::Mismatch => strings.invoke_gate_note(3, SharedString::new()),
            Note::Recovered => strings.invoke_gate_note(4, SharedString::new()),
            Note::NotSaved => strings.invoke_gate_note(5, SharedString::new()),
            Note::NoRandom => strings.invoke_gate_note(6, SharedString::new()),
            Note::Added(minutes) => strings.invoke_gate_note(7, minutes.to_string().into()),
            Note::KidsLocked => strings.invoke_gate_note(8, SharedString::new()),
        };
        window.set_gate_note(note);
        let extras: Vec<SharedString> = self
            .gate
            .extras(now)
            .iter()
            .map(|extra| match extra {
                Extra::Forgot => strings.invoke_gate_extra(0),
                Extra::Computer => strings.invoke_gate_extra(1),
                Extra::More(minutes) => {
                    strings.invoke_gate_more(i32::try_from(*minutes).unwrap_or(0))
                }
            })
            .collect();
        let shown = window.get_gate_extras();
        if !shown.iter().eq(extras.iter().cloned()) {
            window.set_gate_extras(ModelRc::new(VecModel::from(extras)));
        }
        match screen {
            Screen::Choose { adult } => {
                window.set_gate_screen(1);
                window.set_gate_adult(adult);
            }
            Screen::Pad(pad) => {
                window.set_gate_screen(2);
                window.set_gate_length(to_i32(pad.length()));
                window.set_gate_entered(to_i32(pad.digits.len()));
                window.set_gate_focus(to_i32(pad.focus));
            }
            Screen::Arrows { code, entered } => {
                window.set_gate_screen(3);
                let arrows: Vec<i32> = code.iter().map(|arrow| arrow_value(*arrow)).collect();
                window.set_gate_arrows(ModelRc::new(VecModel::from(arrows)));
                window.set_gate_arrows_entered(to_i32(entered));
            }
            Screen::Code(code) => {
                window.set_gate_screen(4);
                // In groups of four, left to right in every language.
                let grouped: Vec<&str> = code
                    .as_bytes()
                    .chunks(4)
                    .filter_map(|chunk| std::str::from_utf8(chunk).ok())
                    .collect();
                window.set_gate_code(format!("\u{2066}{}\u{2069}", grouped.join(" ")).into());
            }
            Screen::TimeUp => {
                window.set_gate_screen(5);
                window.set_gate_ask(self.ask_note(window));
            }
        }
    }

    /// Gives an open Settings page the profiles' current state.
    pub(super) fn refresh_profiles(&mut self) {
        let settings = self.gate.settings();
        let files = self.files();
        let profiles = Profiles {
            kids: settings.kids,
            pin: settings.pin.is_some(),
            name: settings.network_name.clone(),
            web: self.gate.web(),
            https_until: files
                .as_deref()
                .and_then(crate::remote::lan_certificate)
                .map(|lan| super::web_view::date(lan.not_after)),
            https_pending: files.as_deref().is_some_and(crate::remote::lan_pending),
            // No service on this platform: nothing to turn on.
            service_off: settings.kids
                && settings.kids_limited()
                && self.platform.pointer_state() == PointerState::Off,
        };
        if let Some(page) = &mut self.settings {
            page.set_profiles(profiles);
        }
    }

    /// A change in the Kids or PIN section of Settings.
    pub(super) fn profile_action(&mut self, action: ProfileAction) {
        match action {
            ProfileAction::Kids(on) => {
                self.gate.set_kids(on);
                self.sync_profiles_tile();
            }
            ProfileAction::Pin(true) => self.gate.start(Step::New { recovered: false }),
            ProfileAction::Pin(false) => self.gate.start(Step::Check(Guarded::TurnOff)),
            ProfileAction::ChangePin => self.gate.start(Step::Check(Guarded::Change)),
            ProfileAction::NewCode => self.gate.start(Step::Check(Guarded::NewCode)),
            ProfileAction::Leave => {
                self.gate_shut();
                return;
            }
            ProfileAction::Name => {
                let title = self
                    .window
                    .upgrade()
                    .map(|window| window.global::<Strings>().invoke_network_row(0).to_string())
                    .unwrap_or_default();
                self.ask_text(NETWORK_PROMPT.to_owned(), "name".to_owned(), title, false);
                return;
            }
            ProfileAction::Web(on) => {
                if !self.gate.set_web(on) && on {
                    log::info!("the settings page in a browser needs a PIN first");
                }
                self.restart_remote();
            }
        }
        self.refresh_profiles();
    }

    /// The prompt's text for the network name (Settings → Network).
    pub(super) fn network_name_typed(&mut self, text: &str) {
        let name = text.trim().to_lowercase();
        if self.gate.set_network_name(&name) {
            // mDNS answers for the new name.
            self.restart_remote();
        }
        self.refresh_profiles();
    }

    /// The settings page's addresses, HTTPS first where the listener
    /// serves it.
    fn page_addresses(&self) -> Vec<String> {
        let name = &self.gate.settings().network_name;
        let (port, secure_port) = self
            .remote
            .as_ref()
            .map_or((rusttv_remote::PORT, None), crate::remote::Link::ports);
        secure_port
            .map(|secure| format!("https://{name}.lan:{secure}/settings"))
            .into_iter()
            .chain([format!("http://{name}.local:{port}/settings")])
            .collect()
    }

    /// The Network section's rows.
    pub(super) fn network_rows(
        &self,
        window: &HomeWindow,
        page: &SettingsPage,
    ) -> Vec<SettingsRow> {
        let strings = window.global::<Strings>();
        let Some(profiles) = page.profiles() else {
            return Vec::new();
        };
        page.network_rows()
            .into_iter()
            .map(|network_row| match network_row {
                NetworkRow::Name => row(
                    strings.invoke_network_row(0),
                    &format!("{0}.local · {0}.lan", profiles.name),
                ),
                NetworkRow::Web => SettingsRow {
                    current: profiles.web,
                    ..row(
                        strings.invoke_network_row(1),
                        &strings.invoke_network_detail(profiles.web, profiles.pin),
                    )
                },
                NetworkRow::Address => row(
                    strings.invoke_network_row(2),
                    &self.page_addresses().join(" · "),
                ),
                NetworkRow::Https => row(
                    strings.invoke_network_row(3),
                    &strings.invoke_https_detail(
                        profiles.https_until.clone().unwrap_or_default().into(),
                        profiles.https_pending,
                    ),
                ),
            })
            .collect()
    }

    /// The Kids section's one row, the switch. The note says where the
    /// apps, the limits and the hours are set: on the settings page in a
    /// browser only (PROFILES.md § 4).
    pub(super) fn kids_rows(
        &self,
        window: &HomeWindow,
        page: &SettingsPage,
        note: &mut Vec<String>,
    ) -> Vec<SettingsRow> {
        let strings = window.global::<Strings>();
        let Some(profiles) = page.profiles() else {
            return Vec::new();
        };
        let mut say = |kind: i32, page: &str| {
            note.push(strings.invoke_profile_note(kind, page.into()).to_string());
        };
        if profiles.web {
            say(2, self.page_addresses().first().map_or("", String::as_str));
        } else {
            say(3, "");
        }
        if profiles.kids && !profiles.pin {
            say(0, "");
        }
        if profiles.service_off {
            say(4, "");
        }
        vec![SettingsRow {
            current: profiles.kids,
            ..row(
                strings.invoke_profile_row(0),
                &strings.invoke_profile_detail(0, profiles.kids),
            )
        }]
    }

    /// The PIN section's rows.
    pub(super) fn pin_rows(
        &self,
        window: &HomeWindow,
        page: &SettingsPage,
        note: &mut Vec<String>,
    ) -> Vec<SettingsRow> {
        let strings = window.global::<Strings>();
        let Some(profiles) = page.profiles() else {
            return Vec::new();
        };
        if profiles.pin {
            note.push(
                strings
                    .invoke_profile_note(1, SharedString::new())
                    .to_string(),
            );
        }
        page.pin_rows()
            .into_iter()
            .map(|pin_row| {
                let (kind, on) = match pin_row {
                    PinRow::Switch => (1, profiles.pin),
                    PinRow::Change => (2, false),
                    PinRow::NewCode => (3, false),
                    PinRow::Leave => (5, false),
                };
                SettingsRow {
                    current: pin_row == PinRow::Switch && profiles.pin,
                    ..row(
                        strings.invoke_profile_row(kind),
                        &strings.invoke_profile_detail(kind, on),
                    )
                }
            })
            .collect()
    }
}
