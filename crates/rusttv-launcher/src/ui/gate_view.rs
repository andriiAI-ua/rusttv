//! The profile choice and the PIN wheel in the window (PROFILES.md), and
//! the Settings sections that change them. The logic is in profile.rs.

use std::time::Duration;

use rusttv_history::stage::Moment;
use rusttv_remote::protocol::{HomeMode, HomeView, Key as PhoneKey};
use slint::{ComponentHandle, Model, ModelRc, SharedString, TimerMode, VecModel};

use super::settings_view::{arrow_value, duration_text, row, to_i32};
use super::{Controller, HomeWindow, SettingsRow, Strings, input_for_key};
use crate::history::History;
use crate::model::Input;
use crate::platform::PointerState;
use crate::profile::{
    Extra, Guarded, Hours, KidsClock, LocalTime, MORE_MINUTES, Note, Outcome,
    SETTINGS_MORE_MINUTES, Screen, Session, Step,
};
use crate::settings::{KidsRow, NetworkRow, PinRow, ProfileAction, Profiles, SettingsPage};

/// The gate's `Mode` value (home.slint).
pub(super) const GATE_MODE: i32 = 14;

/// The text prompt's tab for the network name (it isn't a platform tab).
pub(super) const NETWORK_PROMPT: &str = "rusttv:network";

/// How often the kids' time is counted (PROFILES.md § 2a).
const KIDS_TICK: Duration = Duration::from_secs(10);

/// A yes-or-no argument for a Slint text: "1" or empty.
fn flag(on: bool) -> SharedString {
    if on { "1" } else { "" }.into()
}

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
            Step::More(_) => 1,
        },
        Screen::Arrows { .. } => 6,
        Screen::Code(_) => 7,
        Screen::More { .. } => 8,
    }
}

/// `HH:MM` for minutes after midnight.
fn clock_text(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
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
                Some(Input::OkPressed) | None => return true,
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

    fn gate_after(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Ignored => {}
            Outcome::Changed => self.render(),
            Outcome::Closed => {
                self.sync_session();
                self.refresh_profiles();
                // The PIN went: so did the settings page in a browser.
                if self.web_running != self.gate.web() {
                    self.restart_remote();
                }
                self.restart_idle();
                self.render();
            }
        }
    }

    /// Home follows the session: the kids' Home or the person's own.
    pub(super) fn sync_session(&mut self) {
        let kids = (self.gate.session() == Some(Session::Kids))
            .then(|| self.gate.settings().kids_apps.clone());
        let before = self.home.kids();
        self.home.set_kids(kids);
        if before || self.home.kids() {
            // Other tiles: draw them again, with their hero.
            self.shown.clear();
            self.hero = None;
        }
        self.arm_kids_clock();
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

    /// Counts the kids' time while their session runs and a day has a
    /// limit or hours; stops counting otherwise. A day without them counts
    /// nothing, but the session can go on into a day with them.
    fn arm_kids_clock(&mut self) {
        let counted = self.gate.kids() && self.gate.settings().kids_limited();
        if !counted {
            self.kids_timer.stop();
            self.kids_at = None;
            return;
        }
        if self.kids_timer.running() {
            return;
        }
        self.kids_at = Some((self.clock)());
        let me = self.me.clone();
        self.kids_timer
            .start(TimerMode::Repeated, KIDS_TICK, move || {
                if let Some(controller) = me.upgrade() {
                    controller.borrow_mut().count_kids();
                }
            });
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
        match self.gate.count_kids(ms, self.local_time()) {
            KidsClock::Running => {}
            KidsClock::Warn => {
                let Some(window) = self.window.upgrade() else {
                    return;
                };
                let text = window.global::<Strings>().invoke_kids_time_warn();
                if self.away {
                    self.platform.notice(&text);
                } else {
                    self.show_toast(text);
                }
            }
            KidsClock::Over => {
                if self.away {
                    // The app in front gives way to Home, where the
                    // profile choice says the time is up.
                    self.platform.pointer_key(PhoneKey::Home);
                }
                self.leave_for_gate();
            }
        }
    }

    /// Shuts the gate now ("Change profile" on the kids' Home, "Leave the
    /// adult profile" in Settings): every page closes.
    pub(super) fn gate_shut(&mut self) {
        self.gate.shut();
        self.leave_for_gate();
    }

    /// Back on the screen: the gate shuts on every return to Home, or after
    /// a while away.
    pub(super) fn gate_resumed(&mut self) {
        let away = self
            .paused_at
            .take()
            .map_or(std::time::Duration::ZERO, |(at, wall)| {
                let wall = std::time::SystemTime::now()
                    .duration_since(wall)
                    .unwrap_or_default();
                (self.clock)().saturating_sub(at).max(wall)
            });
        if self.gate.resumed(away) {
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
        self.arm_kids_clock();
        self.render();
    }

    /// The gate's screen in the window, and the window's secure flag while
    /// a PIN or code is typed or shown.
    pub(super) fn render_gate(&mut self, window: &HomeWindow) {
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
        let kind = screen_kind(&screen);
        window.set_gate_title(strings.invoke_gate_title(kind));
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
            Note::TimeUp => strings.invoke_gate_note(7, SharedString::new()),
        };
        window.set_gate_note(note);
        let extras: Vec<SharedString> = self
            .gate
            .extras(now)
            .iter()
            .map(|extra| {
                strings.invoke_gate_extra(match extra {
                    Extra::Forgot => 0,
                    Extra::Computer => 1,
                })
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
            Screen::More { focus } => {
                window.set_gate_screen(5);
                window.set_gate_focus(to_i32(focus));
                if window.get_gate_more().row_count() != MORE_MINUTES.len() {
                    let cards: Vec<SharedString> = MORE_MINUTES
                        .iter()
                        .map(|minutes| {
                            strings.invoke_gate_more(i32::try_from(*minutes).unwrap_or(i32::MAX))
                        })
                        .collect();
                    window.set_gate_more(ModelRc::new(VecModel::from(cards)));
                }
            }
        }
    }

    /// Gives an open Settings page the profiles' current state.
    pub(super) fn refresh_profiles(&mut self) {
        let settings = self.gate.settings();
        let mut apps: Vec<(String, String, bool)> = self
            .apps
            .iter()
            .map(|(id, view)| {
                (
                    id.clone(),
                    view.label.clone(),
                    settings.kids_apps.contains(id),
                )
            })
            .collect();
        apps.sort_by_cached_key(|(id, label, _)| (label.to_lowercase(), id.clone()));
        let files = self.files();
        let now = self.local_time();
        let profiles = Profiles {
            kids: settings.kids,
            pin: settings.pin.is_some(),
            every_return: settings.every_return,
            apps,
            name: settings.network_name.clone(),
            web: self.gate.web(),
            https_until: files
                .as_deref()
                .and_then(crate::remote::lan_certificate)
                .map(|lan| super::web_view::date(lan.not_after)),
            https_pending: files.as_deref().is_some_and(crate::remote::lan_pending),
            days: settings.kids_days,
            today: now.weekday(),
            used_ms: self.gate.kids_used_ms(now),
            left_ms: self.gate.kids_left_ms(now),
            // No service on this platform: nothing to turn on.
            service: self.platform.pointer_state() != PointerState::Off,
        };
        if let Some(page) = &mut self.settings {
            page.set_profiles(profiles);
        }
    }

    /// A change in the Kids or PIN section of Settings.
    pub(super) fn profile_action(&mut self, action: ProfileAction) {
        match action {
            ProfileAction::Kids(on) => self.gate.set_kids(on),
            ProfileAction::KidsApp(id) => self.gate.toggle_kids_app(&id),
            ProfileAction::KidsLimit(day) => self.gate.next_kids_limit(day),
            ProfileAction::KidsHours(day) => self.gate.next_kids_hours(day),
            ProfileAction::KidsAllDays(day) => self.gate.same_every_day(day),
            ProfileAction::MoreTime => {
                self.gate.set_local(self.local_time());
                self.gate.add_kids_time(SETTINGS_MORE_MINUTES);
            }
            ProfileAction::Service => self.platform.open_pointer_settings(),
            ProfileAction::EveryReturn(on) => self.gate.set_every_return(on),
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
        let (port, secure_port) = self
            .remote
            .as_ref()
            .map_or((rusttv_remote::PORT, None), crate::remote::Link::ports);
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
                NetworkRow::Address => {
                    let secure = secure_port.map_or_else(String::new, |secure| {
                        format!("https://{}.lan:{secure}/settings · ", profiles.name)
                    });
                    row(
                        strings.invoke_network_row(2),
                        &format!("{secure}http://{}.local:{port}/settings", profiles.name),
                    )
                }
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

    /// The Kids section's rows: the switch, the kids' time, then the apps
    /// with a dot on those the kids' profile shows.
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
        if profiles.kids && !profiles.pin {
            note.push(strings.invoke_profile_note(0).to_string());
        }
        let weekday = page.kids_day();
        let day = profiles.days.get(weekday).copied().unwrap_or_default();
        let day_name = strings.invoke_weekday(to_i32(weekday));
        page.kids_rows()
            .into_iter()
            .map(|kids_row| match kids_row {
                KidsRow::Switch => SettingsRow {
                    title: strings.invoke_profile_row(0),
                    detail: strings.invoke_profile_detail(0, profiles.kids),
                    current: profiles.kids,
                    ..SettingsRow::default()
                },
                KidsRow::Day => row(
                    strings.invoke_profile_row(11),
                    &strings.invoke_kids_time_detail(
                        4,
                        day_name.clone(),
                        flag(weekday == profiles.today),
                        SharedString::new(),
                    ),
                ),
                KidsRow::Limit => {
                    let limit = if day.minutes == 0 {
                        String::new()
                    } else {
                        duration_text(window, u64::from(day.minutes) * 60_000)
                    };
                    row(
                        strings.invoke_profile_row(7),
                        &strings.invoke_kids_time_detail(
                            0,
                            limit.into(),
                            SharedString::new(),
                            SharedString::new(),
                        ),
                    )
                }
                KidsRow::Hours => {
                    let (from, until) = day.hours.map_or_else(
                        || (String::new(), String::new()),
                        |Hours { from, until }| (clock_text(from), clock_text(until)),
                    );
                    row(
                        strings.invoke_profile_row(8),
                        &strings.invoke_kids_time_detail(
                            1,
                            from.into(),
                            until.into(),
                            SharedString::new(),
                        ),
                    )
                }
                KidsRow::AllDays => row(
                    strings.invoke_profile_row(12),
                    &strings.invoke_kids_time_detail(
                        5,
                        day_name.clone(),
                        flag(profiles.days.iter().all(|other| *other == day)),
                        SharedString::new(),
                    ),
                ),
                KidsRow::Today => row(
                    strings.invoke_profile_row(9),
                    &strings.invoke_kids_time_detail(
                        2,
                        duration_text(window, profiles.used_ms).into(),
                        duration_text(window, profiles.left_ms.unwrap_or(0)).into(),
                        SETTINGS_MORE_MINUTES.to_string().into(),
                    ),
                ),
                KidsRow::Service => row(
                    strings.invoke_profile_row(10),
                    &strings.invoke_kids_time_detail(
                        3,
                        SharedString::new(),
                        SharedString::new(),
                        SharedString::new(),
                    ),
                ),
                KidsRow::App(index) => {
                    let (_, label, shown) = profiles.apps.get(index).cloned().unwrap_or_default();
                    SettingsRow {
                        title: label.into(),
                        detail: strings.invoke_profile_detail(6, shown),
                        current: shown,
                        ..SettingsRow::default()
                    }
                }
            })
            .collect()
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
            note.push(strings.invoke_profile_note(1).to_string());
        }
        page.pin_rows()
            .into_iter()
            .map(|pin_row| {
                let (kind, on) = match pin_row {
                    PinRow::Switch => (1, profiles.pin),
                    PinRow::Change => (2, false),
                    PinRow::NewCode => (3, false),
                    PinRow::Ask => (4, profiles.every_return),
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
