//! The kids' time is up (PROFILES.md § 2c): "Ask for more" sends a letter
//! with links that add time or refuse, any other key of the remote opens the
//! PIN wheel, and what the key wanted to open waits for the PIN.

use std::path::Path;

use rusttv_remote::hex;
use rusttv_remote::settings::{Answer, MORE_MINUTES, MORE_REFUSE};
use serde_json::json;
use slint::{ComponentHandle as _, SharedString};

use super::faces_view::clock_text;
use super::{Controller, HomeWindow, Strings};
use crate::ask::{Account, Ask, Button, Letter};
use crate::platform::Mail;
use crate::profile::{Outcome, Screen};
use crate::remote::lan_certificate;

/// What a letter is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Purpose {
    /// The kids ask for more time.
    Ask,
    /// The settings page wants to see that a letter comes.
    Test,
}

/// Why no letter went out, for the TV's screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    /// No mail account, or no settings page that the links could open.
    NoMail,
    /// The server, the network or the TV's storage.
    NotSent,
}

/// The letters on their way.
#[derive(Debug, Default)]
pub(super) struct Letters {
    /// The letter that the platform sends now.
    sending: Option<Purpose>,
    /// Why the kids' last letter didn't go out.
    failure: Option<Failure>,
    /// How the last letter ended, for the settings page: the error's code and
    /// the server's words.
    last: Option<Result<(), (String, String)>>,
}

impl Controller {
    /// OK on "Ask for more".
    pub(super) fn ask_for_more(&mut self) {
        let (Some(files), None) = (self.files(), self.letters.sending) else {
            return;
        };
        let now = self.local_time();
        if Ask::load(&files, now).is_some_and(|ask| ask.waits(now)) {
            return;
        }
        self.letters.failure = match self.ask_letter(&files) {
            Ok(true) => None,
            Ok(false) => Some(Failure::NoMail),
            Err(error) => {
                log::warn!("the kids' letter wasn't sent: {error}");
                Some(Failure::NotSent)
            }
        };
        self.render();
    }

    /// Starts the kids' letter; `false`: letters aren't set up.
    fn ask_letter(&mut self, files: &Path) -> std::io::Result<bool> {
        // The links open the listener's page: it runs with the settings page.
        let (Some(account), true, Some(window)) =
            (Account::load(files), self.gate.web(), self.window.upgrade())
        else {
            return Ok(false);
        };
        let now = self.local_time();
        let ask = Ask::open(files, now)?;
        let strings = window.global::<Strings>();
        let text = |kind: i32, detail: &str| mail_text(&window, kind, detail);
        let locked = self.gate.kids_lock_ms(now) == Some(0);
        let used = self.duration_text(self.gate.kids_used_ms(now));
        let link = format!("{}/more/{}", self.link_address(files), ask.code);
        let refuse = text(3, "");
        let letter = Letter {
            subject: text(0, ""),
            text: if locked { text(2, "") } else { text(1, &used) },
            buttons: vec![
                MORE_MINUTES
                    .iter()
                    .map(|minutes| {
                        let time = strings.invoke_more_time(minutes.cast_signed());
                        Button {
                            label: format!("✅ {time}"),
                            line: text(4, &time),
                            url: format!("{link}/{minutes}"),
                        }
                    })
                    .collect(),
                vec![Button {
                    label: format!("❌ {refuse}"),
                    line: refuse,
                    url: format!("{link}/{MORE_REFUSE}"),
                }],
            ],
            note: text(5, ""),
            telegram: format!("🙋 {}", if locked { text(9, "") } else { text(8, &used) }),
        };
        self.send_letter(&account, &letter, Purpose::Ask)?;
        Ok(true)
    }

    /// Where the letter's links lead: by the home authority's name over HTTPS,
    /// else by the TV's own name.
    fn link_address(&self, files: &Path) -> String {
        let name = &self.gate.settings().network_name;
        let (port, secure_port) = self
            .remote
            .as_ref()
            .map_or((rusttv_remote::PORT, None), crate::remote::Link::ports);
        match secure_port {
            Some(secure) if lan_certificate(files).is_some() => {
                format!("https://{name}.lan:{secure}")
            }
            _ => format!("http://{name}.local:{port}"),
        }
    }

    fn send_letter(
        &mut self,
        account: &Account,
        letter: &Letter,
        purpose: Purpose,
    ) -> std::io::Result<()> {
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(std::io::Error::other)?;
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(0));
        let started = self.platform.send_mail(&Mail {
            server: account.server.clone(),
            port: account.port,
            user: account.user.clone(),
            password: account.password.clone(),
            from: account.from().to_owned(),
            to: account.to.clone(),
            message: letter.message(account, unix, &hex::encode(&id)),
        });
        if !started {
            return Err(std::io::Error::other("this platform sends no letters"));
        }
        self.letters.sending = Some(purpose);
        Ok(())
    }

    /// The platform's letter ended: `result` is empty when the server took it,
    /// else an error's code, and the server's words on the next line.
    pub(super) fn mail_sent(&mut self, result: &str) {
        let Some(purpose) = self.letters.sending.take() else {
            return;
        };
        let (code, detail) = result.split_once('\n').unwrap_or((result, ""));
        let done = if code.is_empty() {
            Ok(())
        } else {
            log::warn!("a letter wasn't sent: {code} {detail}");
            Err((code.to_owned(), detail.to_owned()))
        };
        if purpose == Purpose::Ask {
            self.letters.failure = done.is_err().then_some(Failure::NotSent);
            if done.is_ok()
                && let Some(files) = self.files()
            {
                let now = self.local_time();
                // The links may have been used already, those of an earlier
                // letter with the same code.
                if let Some(ask) = Ask::load(&files, now).filter(|ask| ask.refused_at().is_none())
                    && let Err(error) = ask.sent(&files, now)
                {
                    log::warn!("recording the kids' letter failed: {error}");
                }
            }
        }
        self.letters.last = Some(done);
        self.render();
    }

    /// The line under "Ask for more".
    pub(super) fn ask_note(&self, window: &HomeWindow) -> SharedString {
        let strings = window.global::<Strings>();
        let note = |kind: i32, detail: &str| strings.invoke_ask_note(kind, detail.into());
        if self.letters.sending == Some(Purpose::Ask) {
            return note(1, "");
        }
        match self.letters.failure {
            Some(Failure::NoMail) => return note(4, ""),
            Some(Failure::NotSent) => return note(5, ""),
            None => {}
        }
        let now = self.local_time();
        let Some(ask) = self.files().and_then(|files| Ask::load(&files, now)) else {
            return SharedString::new();
        };
        // Refused, or else sent, and when; the next kind is after the wait.
        let (kind, at) = match (ask.refused_at(), ask.sent_at()) {
            (Some(refused), _) => (6, refused),
            (None, Some(sent)) => (2, sent),
            (None, None) => return SharedString::new(),
        };
        let twenty_four = self.platform.uses_24_hours().unwrap_or_else(|| {
            crate::i18n::uses_24_hours(self.options.language.as_deref().unwrap_or_default())
        });
        note(
            if ask.waits(now) { kind } else { kind + 1 },
            &clock_text(at, twenty_four),
        )
    }

    /// The settings page asks for a letter to see that it comes.
    pub(super) fn mail_test(&mut self, files: &Path) -> Answer {
        if self.letters.sending.is_some() {
            return Answer::refused(409, "mail_busy");
        }
        let (Some(account), Some(window)) = (Account::load(files), self.window.upgrade()) else {
            return Answer::refused(409, "no_mail");
        };
        let letter = Letter {
            subject: mail_text(&window, 6, ""),
            text: mail_text(&window, 7, ""),
            ..Letter::default()
        };
        match self.send_letter(&account, &letter, Purpose::Test) {
            Ok(()) => Answer::ok("{}".to_owned()),
            Err(error) => {
                log::warn!("the test letter wasn't sent: {error}");
                Answer::refused(500, "mail_failed")
            }
        }
    }

    /// The mail account and the last letter for the page.
    pub(super) fn web_mail_state(&self, files: &Path) -> serde_json::Value {
        let last = self.letters.last.as_ref().map(|last| match last {
            Ok(()) => json!({ "error": "" }),
            Err((code, detail)) => json!({ "error": code, "detail": detail }),
        });
        json!({
            "account": Account::load(files).map(|account| account.for_page()),
            "sending": self.letters.sending.is_some(),
            "last": last,
        })
    }

    /// A link of the kids' letter, once: `minutes` more, or none: the adult
    /// refuses, and the screen says so.
    pub(super) fn kids_more(&mut self, files: &Path, code: &str, minutes: Option<u32>) -> Answer {
        if !self.gate.settings().kids {
            return Answer::refused(409, "kids_off");
        }
        let now = self.local_time();
        let known = match minutes {
            Some(_) => Ask::take(files, code, now),
            None => Ask::refuse(files, code, now),
        };
        match known {
            Ok(true) => {}
            Ok(false) => return Answer::refused(410, "old"),
            Err(error) => {
                log::warn!("a link of the kids' letter: {error}");
                return Answer::refused(500, "storage");
            }
        }
        self.letters.failure = None;
        if let Some(minutes) = minutes {
            log::info!("a link of the kids' letter added {minutes} min");
            self.gate.grant(minutes, now);
            self.kids_time_changed();
        } else {
            log::info!("a link of the kids' letter refused");
            self.render();
        }
        Answer::ok("{}".to_owned())
    }

    /// A key of the remote that Android doesn't give to RustTV, while the
    /// kids' time is up: the PIN wheel, as for the keys that RustTV gets. If
    /// the key opens an app, [`Controller::open_at_gate`] keeps it.
    pub(super) fn other_key(&mut self) {
        self.gate.set_local(self.local_time());
        let outcome = self.gate.other_key(None);
        self.gate_after(outcome);
    }

    /// App `id` opens while nobody is signed in. With no time left for the
    /// kids it waits for the adult PIN; else it is the kids' (PROFILES.md § 1).
    /// [`Outcome::Changed`]: it may not be in front now.
    pub(super) fn open_at_gate(&mut self, id: &str) -> Outcome {
        self.gate.set_local(self.local_time());
        if !self.gate.waits_for_adult() {
            return self.enter_kids();
        }
        self.wanted = Some(id.to_owned());
        let outcome = self.gate.other_key(None);
        self.gate_after(outcome);
        Outcome::Changed
    }

    /// The gate's screen changed: what waits for the PIN waits only on the way
    /// to it.
    pub(super) fn keep_wanted(&mut self) {
        if matches!(
            self.gate.screen(),
            None | Some(Screen::TimeUp | Screen::Choose { adult: false })
        ) {
            self.wanted = None;
        }
    }

    /// The kids have time again: the time-up screen goes. The minute's tick
    /// and each return to Home ask for it; its line has a time in it, too.
    pub(super) fn renew_gate(&mut self) {
        if self.gate.screen() != Some(&Screen::TimeUp) {
            return;
        }
        if self.gate.renew(self.local_time()) {
            self.letters.failure = None;
        }
        self.render();
    }
}

/// A text of the letter (home.slint `mail-text`).
fn mail_text(window: &HomeWindow, kind: i32, detail: &str) -> String {
    window
        .global::<Strings>()
        .invoke_mail_text(kind, detail.into())
        .to_string()
}
