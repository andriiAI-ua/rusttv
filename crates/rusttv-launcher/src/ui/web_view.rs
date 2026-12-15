//! The settings page in a browser (PROFILES.md § 8): answers the requests
//! the listener checked (origin, size, session) with the gate's settings,
//! the app list, the TV's HTTPS certificate, the photo screensaver's
//! settings and the TV's choice of screensaver. Everything runs on the UI
//! thread, like the remote's keys.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use rusttv_remote::lan::Refusal;
use rusttv_remote::settings::{Answer, Reply, Request};
use serde_json::json;
use slint::Timer;

use super::Controller;
use crate::platform::PointerState;
use crate::profile::{Hours, KidsChoice, KidsDay, Note};
use crate::remote::{LanError, lan_certificate, lan_install, lan_pending, lan_request};
use crate::screensaver;

/// How long after answering the listener restarts with a new name (so the
/// answer goes out first).
const RESTART_AFTER: Duration = Duration::from_millis(300);

/// `YYYY-MM-DD` for Unix seconds (UTC).
pub(super) fn date(unix: u64) -> String {
    let time = super::settings_view::format_time(i64::try_from(unix).unwrap_or(i64::MAX));
    time.get(..10).unwrap_or(&time).to_owned()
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
        let answer = self.web_answer(request);
        let changed = answer.status == 200 && restart;
        reply.send(answer);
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

    fn web_answer(&mut self, request: Request) -> Answer {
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
            Request::State {} => Answer::ok(self.web_state(&files)),
            Request::Kids { on, apps, days } => {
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
                });
                self.profiles_changed();
                saved(done)
            }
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
                };
                match settings.save(&files) {
                    Ok(()) => Answer::ok("{}".to_owned()),
                    Err(error) => {
                        log::warn!("saving the screensaver's settings failed: {error}");
                        Answer::refused(500, "storage")
                    }
                }
            }
            Request::Dream { on } => self.web_dream(&files, on),
        }
    }

    /// Chooses RustTV's photo screensaver on the TV, or puts the one before
    /// it back (SCREENSAVER.md § 4a). The adult asked for it on the page
    /// after the PIN: that is the approval. The value before is recorded
    /// first, and the TV's value is read back after the change.
    fn web_dream(&mut self, files: &std::path::Path, on: bool) -> Answer {
        if !self.platform.can_write_dreams() {
            return Answer::refused(409, "no_grant");
        }
        let Some(now) = self.platform.dreams() else {
            return Answer::refused(500, "dream_unreadable");
        };
        let current = now.components.as_deref();
        let ours = screensaver::is_ours(current);
        let target = if on {
            if ours {
                return Answer::ok("{}".to_owned());
            }
            if current.is_some_and(|text| !screensaver::valid_components(text)) {
                // RustTV couldn't write it back later.
                return Answer::refused(409, "dream_unknown");
            }
            if let Err(error) = screensaver::record_before(files, current) {
                log::warn!("recording the screensaver before RustTV's failed: {error}");
                return Answer::refused(500, "storage");
            }
            Some(screensaver::DREAM.to_owned())
        } else {
            if !ours {
                // Another screensaver: nothing of RustTV's to undo.
                return Answer::ok("{}".to_owned());
            }
            // Without a record, unset: the TV's default.
            screensaver::before(files).flatten()
        };
        let written = self.platform.set_dreams(target.as_deref());
        let after = self.platform.dreams().map(|dreams| dreams.components);
        if !written || after.as_ref() != Some(&target) {
            log::warn!("the TV didn't take the screensaver {target:?} (now {after:?})");
            return Answer::refused(500, "dream_failed");
        }
        if !on {
            screensaver::forget_before(files);
        }
        Answer::ok("{}".to_owned())
    }

    /// The TV's screensaver for the page: whether RustTV may choose it,
    /// whether it is RustTV's, and the list now.
    fn web_dream_state(&self) -> serde_json::Value {
        let dreams = self.platform.dreams();
        json!({
            "grant": self.platform.can_write_dreams(),
            "readable": dreams.is_some(),
            "ours": dreams.as_ref().is_some_and(|dreams| {
                screensaver::is_ours(dreams.components.as_deref())
            }),
            "components": dreams.as_ref().and_then(|dreams| dreams.components.clone()),
            "enabled": dreams.and_then(|dreams| dreams.enabled),
        })
    }

    /// The settings now, for the page.
    fn web_state(&self, files: &std::path::Path) -> String {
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
            "today": now.weekday(),
            "used_ms": self.gate.kids_used_ms(now),
            "left_ms": self.gate.kids_left_ms(now),
            "service": self.platform.pointer_state() != PointerState::Off,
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
