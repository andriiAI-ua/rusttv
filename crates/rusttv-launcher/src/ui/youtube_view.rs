//! SmartTube in place of YouTube in the kids' profile (PROFILES.md § 11).
//! The TV can open YouTube without RustTV. The remote's YouTube key goes
//! through the pointer's service first, which opens SmartTube itself: YouTube
//! never starts. For the rest (voice, casting, a key not known yet) the same
//! service tells when YouTube opened. RustTV then goes Home and opens
//! SmartTube from there: Back in SmartTube leads to Home, not to the YouTube
//! that was under it.
//!
//! While nobody is signed in, an app that opens over "Who is watching?" is the
//! kids' (PROFILES.md § 1): their profile opens first. Once their time is up,
//! it waits for the adult PIN instead (§ 2c, ui/ask_view.rs).

use std::time::Duration;

use super::Controller;
use crate::platform::YoutubeKey;
use crate::profile::Outcome;

/// YouTube's app for TVs. YouTube Kids is another app and stays.
const YOUTUBE: &str = "com.google.android.youtube.tv";
/// SmartTube's packages. LocalTube TV, the owner's own build, comes first.
/// Then the names from SmartTube's build file: the stable, beta and F-Droid
/// builds, and the older names of the first two. The first one installed
/// opens.
const SMARTTUBE: [&str; 6] = [
    "lan.localtube.tv",
    "org.smarttube.stable",
    "org.smarttube.beta",
    "app.smarttube.fdroid",
    "com.teamsmart.videomanager.tv",
    "com.liskovsoft.smarttubetv.beta",
];
/// The TV's own apps for channels and HDMI. A console that wakes the TV opens
/// one of them without a key, so they don't open the kids' profile.
const TV_INPUTS: [&str; 2] = ["com.android.tv", "com.google.android.tv"];
/// Philips' own apps, its channels and inputs with them.
const PHILIPS: &str = "org.droidtv.";
/// Home comes to the front within this time. A later return to Home is the
/// person's own, and opens nothing.
const HOME_WAIT: Duration = Duration::from_secs(5);

/// The package of an app id (`package/.Activity`).
fn package(id: &str) -> &str {
    id.split('/').next().unwrap_or(id)
}

impl Controller {
    /// SmartTube's entry among the TV's apps.
    pub(super) fn smarttube(&self) -> Option<String> {
        SMARTTUBE
            .iter()
            .find_map(|name| self.apps.keys().find(|id| package(id) == *name))
            .cloned()
    }

    /// Whether the kids' session is open and an adult has the change on.
    fn smarttube_on(&self) -> bool {
        self.gate.kids() && self.gate.settings().kids_smarttube
    }

    /// What opens in place of app `id`: SmartTube for YouTube, while the
    /// change is on and SmartTube is installed.
    pub(super) fn in_place_of(&self, id: &str) -> Option<String> {
        if package(id) == YOUTUBE && self.smarttube_on() {
            self.smarttube()
        } else {
            None
        }
    }

    /// The remote's YouTube key follows the session and the switch. While
    /// nobody is signed in it comes here first: the kids' profile must be open
    /// before SmartTube starts.
    pub(super) fn sync_youtube_key(&mut self) {
        let settings = self.gate.settings();
        let asks = self.gate.session().is_none() && settings.kids && settings.kids_smarttube;
        let key = if asks && self.smarttube().is_some() {
            YoutubeKey::Asks
        } else {
            self.in_place_of(YOUTUBE)
                .map_or(YoutubeKey::Own, YoutubeKey::Opens)
        };
        self.platform.set_youtube_key(key);
    }

    /// The remote's YouTube key while nobody is signed in ([`YoutubeKey::Asks`]).
    /// Over "Who is watching?" it opens the kids' profile, then SmartTube; with
    /// no time left nothing opens before the adult PIN. An adult's app can
    /// still be in front, when the TV slept in it: there the key opens
    /// YouTube, as ever.
    pub(super) fn youtube_key(&mut self) {
        let youtube = self
            .apps
            .keys()
            .find(|id| package(id) == YOUTUBE)
            .cloned()
            .unwrap_or_else(|| YOUTUBE.to_owned());
        if !self.covered && self.open_at_gate(&youtube) == Outcome::Changed {
            if self.away {
                self.platform.go_home();
            }
            return;
        }
        if self.away {
            self.launch(&youtube);
        } else {
            self.launch_elsewhere(&youtube);
        }
    }

    /// The app in front may have changed. The first app that covers "Who is
    /// watching?" came from a key of the remote, voice or casting, so it is the
    /// kids' (PROFILES.md § 1): their profile opens under it. With no time left
    /// it gives way to Home, which says so; over that screen and the PIN wheel
    /// it opens again after the adult PIN (§ 2c).
    pub(super) fn app_over_gate(&mut self) {
        if !self.away || self.covered {
            return;
        }
        let Some(front) = self.platform.front_app() else {
            return;
        };
        // Settings, a question of Android's and the like aren't among the apps.
        let Some(id) = self.apps.keys().find(|id| package(id) == front).cloned() else {
            return;
        };
        if self.is_screensaver(&front) {
            return;
        }
        self.covered = true;
        self.gate.set_local(self.local_time());
        // An input isn't the kids' app, but it is no way around the PIN.
        if (TV_INPUTS.contains(&front.as_str()) || front.starts_with(PHILIPS))
            && !self.gate.waits_for_adult()
        {
            return;
        }
        match self.open_at_gate(&id) {
            Outcome::Closed => {
                log::info!("an app opened over the profile choice: the kids' profile");
                self.follow_kodi(&id);
            }
            Outcome::Changed => self.platform.go_home(),
            Outcome::Ignored | Outcome::Ask => {}
        }
    }

    /// Whether the TV's screensaver is one of the app `name`: it starts by
    /// itself, with nobody there.
    fn is_screensaver(&self, name: &str) -> bool {
        self.platform
            .dreams()
            .and_then(|dreams| dreams.components)
            .is_some_and(|components| components.split(',').any(|dream| package(dream) == name))
    }

    /// The app in front may have changed: YouTube gives way to SmartTube.
    pub(super) fn replace_youtube(&mut self) {
        if !self.away
            || !self.smarttube_on()
            || self.platform.front_app().as_deref() != Some(YOUTUBE)
        {
            return;
        }
        if self.smarttube().is_none() {
            log::warn!("SmartTube isn't installed: YouTube stays");
            return;
        }
        log::info!("YouTube opened in the kids' profile; SmartTube takes its place");
        self.smarttube_until = Some((self.clock)() + HOME_WAIT);
        self.platform.go_home();
    }

    /// Home is on screen again: SmartTube opens if YouTube gave way to it.
    pub(super) fn open_smarttube(&mut self) {
        let Some(until) = self.smarttube_until.take() else {
            return;
        };
        if (self.clock)() <= until
            && let Some(id) = self.in_place_of(YOUTUBE)
        {
            self.launch_elsewhere(&id);
        }
    }
}
