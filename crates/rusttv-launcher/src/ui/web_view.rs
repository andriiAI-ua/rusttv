//! The settings page in a browser (PROFILES.md § 8): answers the requests
//! the listener checked (origin, size, session) with the gate's settings,
//! the app list, the TV's HTTPS certificate, the photo screensaver's
//! settings and the TV's choice of screensaver. Everything runs on the UI
//! thread, like the remote's keys.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use rusttv_remote::lan::Refusal;
use rusttv_remote::settings::{ALL_LISTS, Answer, Reply, Request};
use serde_json::json;
use slint::{ComponentHandle as _, Timer};

use super::{Controller, settings_view, wallpaper_view};
use crate::app_settings::Refusal as AppRefusal;
use crate::nas::Link;
use crate::platform::{FormApp, PointerState};
use crate::profile::{Hours, KidsChoice, KidsDay, Note};
use crate::remote::{LanError, lan_certificate, lan_install, lan_pending, lan_request};
use crate::screensaver;
use crate::settings::ScreensaverView;
use crate::{alarm, app_settings, ask, dashboard, kodi, localtube, wallpaper, weather};

/// How long after answering the listener restarts with a new name (so the
/// answer goes out first).
const RESTART_AFTER: Duration = Duration::from_millis(300);

/// `YYYY-MM-DD` for Unix seconds (UTC).
pub(super) fn date(unix: u64) -> String {
    let time = super::settings_view::format_time(i64::try_from(unix).unwrap_or(i64::MAX));
    time.get(..10).unwrap_or(&time).to_owned()
}

/// Why RustTV didn't change the TV's screensaver. The value is the
/// `Strings.screensaver-note` kind for Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DreamRefusal {
    /// No `WRITE_SECURE_SETTINGS` (`rusttv history allow-tv-settings`).
    NoGrant = 0,
    /// The TV doesn't let RustTV read the setting.
    Unreadable = 1,
    /// The value now isn't a list that RustTV could write back later.
    Unknown = 2,
    /// The TV didn't take the change.
    Failed = 3,
    /// The value before couldn't be recorded.
    Storage = 4,
}

impl DreamRefusal {
    /// The settings page's status and error code.
    fn answer(self) -> (u16, &'static str) {
        match self {
            Self::NoGrant => (409, "no_grant"),
            Self::Unreadable => (500, "dream_unreadable"),
            Self::Unknown => (409, "dream_unknown"),
            Self::Failed => (500, "dream_failed"),
            Self::Storage => (500, "storage"),
        }
    }
}

/// A change of the TV's screensaver as the page's answer.
fn dream_answer(result: Result<(), DreamRefusal>) -> Answer {
    match result {
        Ok(()) => Answer::ok("{}".to_owned()),
        Err(refusal) => {
            let (status, code) = refusal.answer();
            Answer::refused(status, code)
        }
    }
}

/// Whether a change of `kodi.toml` worked; the reason goes to the log.
fn kodi_saved(result: std::io::Result<()>) -> bool {
    if let Err(error) = &result {
        log::warn!("saving Kodi's profiles failed: {error}");
    }
    result.is_ok()
}

/// Whether a change of a settings file worked; the reason goes to the log.
fn stored(what: &str, result: &std::io::Result<()>) -> bool {
    if let Err(error) = result {
        log::warn!("saving {what} failed: {error}");
    }
    result.is_ok()
}

impl Controller {
    /// The launcher's files directory.
    pub(super) fn files(&self) -> Option<PathBuf> {
        self.options
            .order_file
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf)
    }

    /// A request from the browser's settings page.
    pub(super) fn web_request(&mut self, request: Request, reply: &Reply) {
        let restart = matches!(request, Request::Name { .. });
        // The copy on the NAS follows every change, and the NAS itself asks.
        let exchange = !matches!(
            request,
            Request::Login { .. }
                | Request::Logout {}
                | Request::State {}
                | Request::Csr {}
                | Request::MailTest {}
                | Request::AlarmTest {}
                | Request::NasOff {}
        );
        let answer = self.web_answer(request);
        let done = answer.status == 200;
        let changed = done && restart;
        reply.send(answer);
        if done && exchange {
            self.nas_exchange();
        }
        if changed {
            // mDNS answers for the new name from the restart on.
            let me = self.me.clone();
            Timer::single_shot(RESTART_AFTER, move || {
                if let Some(controller) = me.upgrade() {
                    controller.borrow_mut().restart_remote();
                }
            });
        }
    }

    /// Starts the listener again: the settings page and the name follow the
    /// gate's settings.
    pub(super) fn restart_remote(&mut self) {
        self.remote = None;
        self.start_remote_now(false);
        self.web_running = self.gate.web();
    }

    pub(super) fn web_answer(&mut self, request: Request) -> Answer {
        // A request racing a switch-off.
        if !self.gate.web() {
            return Answer::refused(403, "off");
        }
        let Some(files) = self.files() else {
            return Answer::refused(500, "storage");
        };
        let saved = |done: bool| {
            if done {
                Answer::ok("{}".to_owned())
            } else {
                Answer::refused(500, "storage")
            }
        };
        match request {
            Request::Login { pin } => match self.gate.check_pin(&pin, self.tv_moment()) {
                Ok(()) => Answer::ok("{}".to_owned()),
                Err(Note::Wrong(left)) => Answer {
                    status: 403,
                    json: json!({ "error": "wrong", "left": left }).to_string(),
                },
                Err(Note::Locked(ms)) => Answer {
                    status: 423,
                    json: json!({ "error": "locked", "ms": ms }).to_string(),
                },
                Err(_) => Answer::refused(403, "no_pin"),
            },
            Request::Logout {} => Answer::ok("{}".to_owned()),
            Request::State {} => {
                if weather::chosen(&files) == 0 && weather::found(&files).is_none() {
                    self.platform.find_city();
                }
                Answer::ok(self.web_state(&files))
            }
            Request::Kids {
                on,
                apps,
                days,
                signs,
                smarttube,
            } => {
                // Only installed apps.
                let apps: BTreeSet<String> = apps
                    .into_iter()
                    .filter(|id| self.apps.contains_key(id))
                    .collect();
                let done = self.gate.set_kids_all(KidsChoice {
                    on,
                    apps,
                    days: days.map(|days| {
                        days.map(|day| KidsDay {
                            minutes: day.minutes,
                            hours: day.hours.map(|[from, until]| Hours::new(from, until)),
                        })
                    }),
                    signs,
                    smarttube,
                });
                // Off and on again teaches the service another remote's key.
                if smarttube == Some(false) {
                    self.platform.forget_youtube_key();
                }
                self.profiles_changed();
                saved(done)
            }
            Request::KidsLock { .. } if !self.gate.settings().kids => {
                Answer::refused(409, "kids_off")
            }
            Request::KidsLock { minutes } => saved(self.lock_kids(Some(minutes))),
            Request::KidsUnlock {} => saved(self.lock_kids(None)),
            Request::KidsMore { code, minutes } => self.kids_more(&files, &code, minutes),
            Request::Mail { mail: None } => {
                saved(stored("the mail account", &ask::Account::remove(&files)))
            }
            Request::Mail { mail: Some(asked) } => {
                let old = ask::Account::load(&files);
                let Some(account) = ask::Account::asked(asked, old) else {
                    return Answer::refused(400, "no_password");
                };
                saved(stored("the mail account", &account.save(&files)))
            }
            Request::MailTest {} => self.mail_test(&files),
            Request::Name { name } => {
                let done = self.gate.set_network_name(&name);
                self.profiles_changed();
                if done {
                    Answer::ok("{}".to_owned())
                } else {
                    Answer::refused(400, "bad_name")
                }
            }
            Request::Csr {} => {
                let host = format!("{}.lan", self.gate.settings().network_name);
                match lan_request(&files, &host) {
                    Ok(csr) => Answer::ok(json!({ "csr": csr }).to_string()),
                    Err(error) => {
                        log::warn!("making the HTTPS request failed: {error}");
                        Answer::refused(500, "storage")
                    }
                }
            }
            Request::Certificate { pem } => match lan_install(&files, pem.as_bytes()) {
                Ok(certificate) => {
                    if let Some(link) = &self.remote {
                        link.set_lan(&certificate);
                    }
                    self.profiles_changed();
                    Answer::ok(json!({ "until": date(certificate.not_after) }).to_string())
                }
                Err(LanError::NoRequest) => Answer::refused(409, "no_request"),
                Err(LanError::Refused(Refusal::OtherKey)) => Answer::refused(409, "other_key"),
                Err(LanError::Refused(Refusal::Expired)) => Answer::refused(409, "expired"),
                Err(LanError::Refused(Refusal::NotACertificate)) => {
                    Answer::refused(400, "not_certificate")
                }
                Err(LanError::Storage) => Answer::refused(500, "storage"),
            },
            Request::Screensaver {
                interval_s,
                pan_zoom,
                ambient,
                clock,
                date,
                lists,
                weather,
                meteo,
            } => {
                let old = screensaver::Settings::load(&files);
                let weather = match weather {
                    None => None,
                    Some(asked) => {
                        let url = asked.url.trim_end_matches('/').to_owned();
                        // The token the TV has goes only to the address it
                        // was entered for (SCREENSAVER.md § 6).
                        let token = asked.token.or_else(|| {
                            old.weather
                                .filter(|weather| weather.url == url)
                                .map(|weather| weather.token)
                        });
                        let Some(token) = token else {
                            return Answer::refused(400, "no_token");
                        };
                        Some(screensaver::Weather {
                            url,
                            token,
                            weather: asked.weather,
                            temperature: asked.temperature,
                        })
                    }
                };
                let settings = screensaver::Settings {
                    interval_s,
                    animation: if pan_zoom {
                        screensaver::Animation::PanZoom
                    } else {
                        screensaver::Animation::Fade
                    },
                    ambient,
                    lists,
                    clock,
                    date,
                    weather,
                    meteo,
                };
                match settings.save(&files) {
                    Ok(()) => Answer::ok("{}".to_owned()),
                    Err(error) => {
                        log::warn!("saving the screensaver's settings failed: {error}");
                        Answer::refused(500, "storage")
                    }
                }
            }
            Request::City { station } => {
                let done = weather::choose(&files, station);
                if done.is_ok() && station == 0 {
                    self.platform.find_city();
                }
                saved(stored("the weather's city", &done))
            }
            Request::Alarm { source: None } => {
                let done = alarm::Source::remove(&files);
                self.platform.alarm_changed();
                saved(stored("the alarm's source", &done))
            }
            Request::Alarm {
                source: Some(asked),
            } => {
                let old = alarm::Source::load(&files);
                let Some(source) = alarm::Source::asked(asked, old) else {
                    return Answer::refused(400, "no_token");
                };
                let done = source.save(&files);
                self.platform.alarm_changed();
                saved(stored("the alarm's source", &done))
            }
            Request::AlarmTest {} => {
                if self.platform.pointer_state() == PointerState::Off {
                    return Answer::refused(409, "pointer_off");
                }
                self.platform.show_rocket();
                Answer::ok("{}".to_owned())
            }
            Request::Dashboard { home } => {
                let home = match home {
                    None => None,
                    Some(asked) => {
                        // A token the TV has goes only to the address it
                        // was entered for, here or for the screensaver.
                        let saver = screensaver::Settings::load(&files).weather;
                        let known = dashboard::Home::load(&files)
                            .map(dashboard::Home::token)
                            .into_iter()
                            .chain(saver.map(|weather| (weather.url, weather.token)))
                            .collect();
                        match dashboard::Home::asked(asked, known) {
                            None => return Answer::refused(400, "no_token"),
                            home => home,
                        }
                    }
                };
                saved(stored(
                    "the dashboard's settings",
                    &dashboard::Home::save(home, &files),
                ))
            }
            Request::Localtube { modes, profiles } => {
                let done = localtube::Settings { modes, profiles }.save(&files);
                self.platform.localtube_changed();
                saved(stored("the settings of YouTube (Local)", &done))
            }
            Request::AppAccess {
                package,
                certificate,
                allow,
            } => {
                let done = if allow {
                    // Only the app that the adult saw on the page.
                    let Some(app) = self
                        .form_app(&package)
                        .filter(|app| app.certificate == certificate)
                    else {
                        return Answer::refused(409, "app_changed");
                    };
                    app_settings::allow(&files, &app)
                } else {
                    app_settings::forget(&files, &package)
                };
                self.platform.app_changed(&package);
                saved(stored("an app's permission", &done))
            }
            Request::App {
                package,
                values,
                secrets,
            } => {
                let Some(app) = self.form_app(&package) else {
                    return Answer::refused(409, "app_changed");
                };
                let form = self.platform.app_form(&package);
                match app_settings::save(&files, &app, form.as_deref(), values, secrets) {
                    Ok(()) => {
                        self.platform.app_changed(&package);
                        saved(true)
                    }
                    Err(AppRefusal::NoAccess | AppRefusal::BadForm) => {
                        Answer::refused(409, "app_changed")
                    }
                    Err(AppRefusal::BadValue(key)) => Answer {
                        status: 400,
                        json: json!({ "error": "bad_value", "key": key }).to_string(),
                    },
                    Err(AppRefusal::TooLong) => Answer::refused(400, "app_too_long"),
                    Err(AppRefusal::Storage(error)) => {
                        saved(stored("an app's settings", &Err(error)))
                    }
                }
            }
            Request::Kodi {
                on: true,
                adult,
                kids,
                code,
            } => {
                // The TV keeps the code it has; the page never gets it.
                let code = code.map(|code| code.0).or_else(|| {
                    let old = kodi::Settings::load(&files).ok().flatten()?;
                    old.code
                });
                saved(kodi_saved(
                    kodi::Settings { adult, kids, code }.save(&files),
                ))
            }
            Request::Kodi { on: false, .. } => saved(kodi_saved(kodi::Settings::remove(&files))),
            Request::Nas { url, token, ca } => self.nas_link(
                &files,
                &Link {
                    url,
                    token: token.0,
                    ca,
                },
            ),
            Request::NasOff {} => self.nas_off(&files),
            Request::NasRing { token } => Self::nas_ring(&files, &token),
            Request::Dream { on } => dream_answer(self.choose_dream(&files, on)),
            Request::DreamAfter { seconds } => {
                dream_answer(self.choose_dream_time(&files, seconds.saturating_mul(1000)))
            }
            Request::Wallpaper { adult, kids } => {
                let settings = wallpaper::Settings { adult, kids };
                let lists = [false, true].map(|kids| settings.source(kids));
                if lists.contains(&Some(ALL_LISTS))
                    && screensaver::Settings::load(&files).lists.is_empty()
                {
                    return Answer::refused(409, "no_lists");
                }
                let done = self.save_wallpaper(&files, &settings);
                saved(stored("Home's background", &done))
            }
            Request::WallpaperNext { kids } => {
                if self.web_next_photo(&files, kids) {
                    Answer::ok("{}".to_owned())
                } else {
                    Answer::refused(409, "no_photos")
                }
            }
        }
    }

    /// Chooses RustTV's photo screensaver on the TV (`on`), or puts the
    /// one before it back (SCREENSAVER.md § 4a). An adult asked for it,
    /// on the page after the PIN or in Settings on the TV: that is the
    /// approval. The value before is recorded first, and the TV's value
    /// is read back after the change.
    pub(super) fn choose_dream(
        &mut self,
        files: &std::path::Path,
        on: bool,
    ) -> Result<(), DreamRefusal> {
        if !self.platform.can_write_dreams() {
            return Err(DreamRefusal::NoGrant);
        }
        let Some(now) = self.platform.dreams() else {
            return Err(DreamRefusal::Unreadable);
        };
        let current = now.components.as_deref();
        let ours = screensaver::is_ours(current);
        let target = if on {
            if ours {
                return Ok(());
            }
            if current.is_some_and(|text| !screensaver::valid_components(text)) {
                // RustTV couldn't write it back later.
                return Err(DreamRefusal::Unknown);
            }
            if let Err(error) = screensaver::record_before(files, current) {
                log::warn!("recording the screensaver before RustTV's failed: {error}");
                return Err(DreamRefusal::Storage);
            }
            Some(screensaver::DREAM.to_owned())
        } else {
            if !ours {
                // Another screensaver: nothing of RustTV's to undo.
                return Ok(());
            }
            self.put_time_back(files, now.after_ms)?;
            // Without a record, unset: the TV's default.
            screensaver::before(files).flatten()
        };
        let written = self.platform.set_dreams(target.as_deref());
        let after = self.platform.dreams().map(|dreams| dreams.components);
        if !written || after.as_ref() != Some(&target) {
            log::warn!("the TV didn't take the screensaver {target:?} (now {after:?})");
            return Err(DreamRefusal::Failed);
        }
        if !on {
            screensaver::forget_before(files);
        }
        Ok(())
    }

    /// Sets how long the TV is idle before its screensaver starts
    /// (SCREENSAVER.md § 4b), for whichever screensaver is chosen. The same
    /// approval, record and check as [`Self::choose_dream`].
    fn choose_dream_time(
        &mut self,
        files: &std::path::Path,
        millis: u32,
    ) -> Result<(), DreamRefusal> {
        if !self.platform.can_write_dreams() {
            return Err(DreamRefusal::NoGrant);
        }
        let Some(now) = self.platform.dreams().and_then(|dreams| dreams.after_ms) else {
            return Err(DreamRefusal::Unreadable);
        };
        if now == millis {
            return Ok(());
        }
        if let Err(error) = screensaver::record_time(files, now, millis) {
            log::warn!("recording the time before the screensaver failed: {error}");
            return Err(DreamRefusal::Storage);
        }
        self.write_dream_time(millis)
    }

    /// Writes the idle time before the screensaver and reads it back.
    fn write_dream_time(&mut self, millis: u32) -> Result<(), DreamRefusal> {
        let written = self.platform.set_dreams_after(millis);
        let after = self.platform.dreams().and_then(|dreams| dreams.after_ms);
        if !written || after != Some(millis) {
            log::warn!("the TV didn't take {millis} ms before the screensaver (now {after:?})");
            return Err(DreamRefusal::Failed);
        }
        Ok(())
    }

    /// Puts the TV's own idle time back with its screensaver. A time that
    /// changed since RustTV set it stays.
    fn put_time_back(
        &mut self,
        files: &std::path::Path,
        now: Option<u32>,
    ) -> Result<(), DreamRefusal> {
        if let Some(before) = now.and_then(|now| screensaver::time_before(files, now)) {
            self.write_dream_time(before)?;
        }
        screensaver::forget_time(files);
        Ok(())
    }

    /// Settings → Screensaver shows the TV's screensaver, where the TV has
    /// one (it takes the idle screen's place there).
    pub(super) fn refresh_screensaver(&mut self) {
        if !self.platform.has_screensaver() {
            return;
        }
        let dreams = self.platform.dreams();
        let view = ScreensaverView {
            grant: self.platform.can_write_dreams(),
            readable: dreams.is_some(),
            ours: dreams.is_some_and(|dreams| screensaver::is_ours(dreams.components.as_deref())),
        };
        if let Some(page) = &mut self.settings {
            page.set_screensaver(view);
        }
    }

    /// OK on a row of Settings → Screensaver: RustTV's (`on`) or the one
    /// before it.
    pub(super) fn screensaver_action(&mut self, on: bool) {
        let Some(files) = self.files() else {
            return;
        };
        let result = self.choose_dream(&files, on);
        self.settings_status = match (result, self.window.upgrade()) {
            (Ok(()), _) => (settings_view::APPLIED, String::new()),
            (Err(refusal), Some(window)) => (
                settings_view::NOTHING_CHANGED,
                window
                    .global::<super::Strings>()
                    .invoke_screensaver_note(refusal as i32)
                    .to_string(),
            ),
            (Err(_), None) => (settings_view::NOTHING_CHANGED, String::new()),
        };
        self.refresh_screensaver();
        self.render();
    }

    /// The TV's screensaver for the page: whether RustTV may choose it,
    /// whether it is RustTV's, the list now, and the idle time before it.
    fn web_dream_state(&self) -> serde_json::Value {
        let dreams = self.platform.dreams();
        json!({
            "grant": self.platform.can_write_dreams(),
            "readable": dreams.is_some(),
            "ours": dreams.as_ref().is_some_and(|dreams| {
                screensaver::is_ours(dreams.components.as_deref())
            }),
            "components": dreams.as_ref().and_then(|dreams| dreams.components.clone()),
            "enabled": dreams.as_ref().and_then(|dreams| dreams.enabled),
            "after_ms": dreams.and_then(|dreams| dreams.after_ms),
        })
    }

    /// Kodi's profiles for the page, without the lock code; null when the
    /// TV has no Kodi.
    fn web_kodi_state(&self, files: &std::path::Path) -> serde_json::Value {
        if !self.apps.keys().any(|id| kodi::is_kodi(id)) {
            return serde_json::Value::Null;
        }
        let settings = kodi::Settings::load(files).ok().flatten();
        json!({
            "on": settings.is_some(),
            "adult": settings.as_ref().map_or(kodi::MASTER, |settings| &settings.adult),
            "kids": settings.as_ref().map_or("", |settings| &settings.kids),
            "code": settings.as_ref().is_some_and(|settings| settings.code.is_some()),
        })
    }

    /// The weather's city for the page: the choice (0: by the internet
    /// address), the city found by it (null: not yet), and all of them.
    fn web_city_state(&self, files: &std::path::Path) -> serde_json::Value {
        json!({
            "station": weather::chosen(files),
            "found": weather::found(files),
            "list": rusttv_remote::settings::CITIES,
        })
    }

    /// The alarm for the page: its source and what it said last.
    fn web_alarm_state(&self, files: &std::path::Path) -> serde_json::Value {
        let state = self.platform.alarm_state();
        let (state, region) = state.split_once('\n').unwrap_or((&state, ""));
        json!({
            "source": alarm::Source::load(files).map(|source| source.for_page()),
            "state": state,
            "region": region,
        })
    }

    /// Whether the TV has an app of `package`.
    fn has_package(&self, package: &str) -> bool {
        self.apps
            .keys()
            .any(|id| id.split('/').next() == Some(package))
    }

    /// The dashboard app's settings for the page; null without the app.
    fn web_dashboard_state(&self, files: &std::path::Path) -> serde_json::Value {
        if !self.has_package(dashboard::PACKAGE) {
            return serde_json::Value::Null;
        }
        json!({ "home": dashboard::Home::load(files).map(|home| home.for_page()) })
    }

    /// LocalTube TV's settings and profiles for the page; null without the
    /// app.
    fn web_localtube_state(&self, files: &std::path::Path) -> serde_json::Value {
        if !self.has_package(localtube::PACKAGE) {
            return serde_json::Value::Null;
        }
        localtube::for_page(files)
    }

    /// The installed app `package`, when it has a form (APPS.md).
    fn form_app(&self, package: &str) -> Option<FormApp> {
        let mut apps = self.platform.form_apps().into_iter();
        apps.find(|app| app.package == package)
    }

    /// The apps that bring a form, for the page.
    fn web_programs_state(&self, files: &std::path::Path) -> Vec<serde_json::Value> {
        let mut apps = self.platform.form_apps();
        apps.sort_by_cached_key(|app| (app.label.to_lowercase(), app.package.clone()));
        apps.iter()
            .map(|app| app_settings::for_page(files, app, || self.platform.app_form(&app.package)))
            .collect()
    }

    /// The settings now, for the page.
    pub(super) fn web_state(&self, files: &std::path::Path) -> String {
        let settings = self.gate.settings();
        let mut apps: Vec<(&String, &String)> = self
            .apps
            .iter()
            .map(|(id, view)| (id, &view.label))
            .collect();
        apps.sort_by_cached_key(|(id, label)| (label.to_lowercase(), (*id).clone()));
        let apps: Vec<serde_json::Value> = apps
            .into_iter()
            .map(|(id, label)| {
                json!({ "id": id, "label": label, "shown": settings.kids_apps.contains(id) })
            })
            .collect();
        let (port, secure_port) = self
            .remote
            .as_ref()
            .map_or((rusttv_remote::PORT, None), crate::remote::Link::ports);
        let now = self.local_time();
        json!({
            "kids": settings.kids,
            "days": settings.kids_days.map(|day| json!({
                "minutes": day.minutes,
                "hours": day.hours.map(|hours| [hours.from, hours.until]),
            })),
            "signs": settings.kids_signs,
            "today": now.weekday(),
            "used_ms": self.gate.kids_used_ms(now),
            "left_ms": self.gate.kids_left_ms(now),
            "lock_ms": self.gate.kids_lock_ms(now),
            "kids_now": self.gate.kids(),
            "mail": self.web_mail_state(files),
            "service": self.platform.pointer_state() != PointerState::Off,
            "smarttube": {
                "on": settings.kids_smarttube,
                "installed": self.smarttube().is_some(),
                "key": self.platform.youtube_key_known(),
            },
            "pin": settings.pin.is_some(),
            "apps": apps,
            "name": settings.network_name,
            "port": port,
            "secure_port": secure_port,
            "https": {
                "until": lan_certificate(files).map(|lan| date(lan.not_after)),
                "pending": lan_pending(files),
            },
            "screensaver": screensaver::Settings::load(files).for_page(),
            "dream": self.web_dream_state(),
            "kodi": self.web_kodi_state(files),
            "city": self.web_city_state(files),
            "alarm": self.web_alarm_state(files),
            "dashboard": self.web_dashboard_state(files),
            "localtube": self.web_localtube_state(files),
            "programs": self.web_programs_state(files),
            "nas": self.web_nas_state(files),
            "wallpaper": wallpaper_view::for_page(
                files,
                [false, true].map(|kids| self.platform.wallpaper_state(kids)),
            ),
        })
        .to_string()
    }

    /// The profiles changed outside the TV's own screens: Settings, the
    /// kids' Home and the phones follow.
    fn profiles_changed(&mut self) {
        self.sync_session();
        self.refresh_profiles();
        self.render();
    }
}
