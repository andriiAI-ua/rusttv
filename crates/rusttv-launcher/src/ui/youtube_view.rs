//! SmartTube in place of YouTube in the kids' profile (PROFILES.md § 11).
//! The TV can open YouTube without RustTV. The remote's YouTube key goes
//! through the pointer's service first, which opens SmartTube itself: YouTube
//! never starts. For the rest (voice, casting, a key not known yet) the same
//! service tells when YouTube opened. RustTV then goes Home and opens
//! SmartTube from there: Back in SmartTube leads to Home, not to the YouTube
//! that was under it.

use std::time::Duration;

use super::Controller;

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

    /// The remote's YouTube key follows the session and the switch.
    pub(super) fn sync_youtube_key(&mut self) {
        let id = self.in_place_of(YOUTUBE);
        self.platform.set_youtube_key(id.as_deref());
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
