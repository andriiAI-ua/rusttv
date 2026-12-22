//! Kodi's own profile follows RustTV's (PROFILES.md § 9): the change starts
//! when Kodi opens, and a kids' session doesn't stay in a Kodi that isn't
//! known to be in the kids' profile. The talk with Kodi is in kodi.rs.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::{ComponentHandle as _, SharedString};

use super::{Controller, Strings, settings_view};
use crate::kodi::{self, Failure, Switch, Times};
use crate::platform::PointerState;

/// The controller's side of the change.
pub(super) struct Kodi {
    pub(super) address: SocketAddr,
    pub(super) times: Times,
    /// Cancels the last change, while nobody asked Kodi for it yet.
    cancel: Arc<AtomicBool>,
    /// Kodi is still open since that change started: its failure counts.
    open: bool,
    /// Why Kodi went away, for when Home is on screen again.
    note: Option<SharedString>,
}

impl Default for Kodi {
    fn default() -> Self {
        Self {
            address: kodi::ADDRESS,
            times: Times::default(),
            cancel: Arc::default(),
            open: false,
            note: None,
        }
    }
}

impl Controller {
    /// App `id` opened: if it is Kodi, brings it to the profile of this
    /// session.
    pub(super) fn follow_kodi(&mut self, id: &str) {
        if !kodi::is_kodi(id) {
            return;
        }
        let Some(files) = self.files() else {
            return;
        };
        let kids = self.gate.kids();
        let settings = match kodi::Settings::load(&files) {
            Ok(Some(settings)) => settings,
            Ok(None) => return,
            Err(error) => {
                log::warn!("reading Kodi's profiles failed: {error}");
                self.kodi_failed(Failure::NotConfirmed, kids, "");
                return;
            }
        };
        self.kodi.cancel.store(true, Ordering::Relaxed);
        self.kodi.cancel = Arc::default();
        self.kodi.open = true;
        let cancel = Arc::clone(&self.kodi.cancel);
        let (profile, code) = if kids {
            (settings.kids, None)
        } else {
            (settings.adult, settings.code)
        };
        let switch = Switch {
            address: self.kodi.address,
            profile: profile.clone(),
            code,
            times: self.kodi.times,
            cancel: Arc::clone(&cancel),
        };
        let started = settings_view::in_background(
            "kodi-profile",
            move || switch.run(),
            move |this, result| {
                if let Err(failure) = result
                    && this.kodi.open
                    && !cancel.load(Ordering::Relaxed)
                {
                    this.kodi_failed(failure, kids, &profile);
                }
            },
        );
        if let Err(error) = started {
            log::warn!("no thread for Kodi's profile: {error}");
            self.kodi_failed(Failure::NotConfirmed, kids, "");
        }
    }

    /// Kodi isn't known to be in `profile`: says why, and in the kids'
    /// session goes back to Home.
    fn kodi_failed(&mut self, failure: Failure, kids: bool, profile: &str) {
        log::warn!("Kodi's profile: {failure:?}");
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let text = window
            .global::<Strings>()
            .invoke_kodi_note(failure as i32, profile.into());
        if kids {
            self.platform.go_home();
        } else if self.away && self.platform.pointer_state() == PointerState::Ready {
            self.platform.notice(&text);
            return;
        }
        // Kodi may still be opening: the note shows on the next return too.
        if !self.away {
            self.show_toast(text.clone());
        }
        self.kodi.note = Some(text);
    }

    /// Home is on screen again. The change goes on, so Kodi is in the right
    /// profile also when it comes back without RustTV, but its failure
    /// doesn't matter now.
    pub(super) fn kodi_left(&mut self) {
        self.kodi.open = false;
        if let Some(text) = self.kodi.note.take() {
            self.show_toast(text);
        }
    }
}
