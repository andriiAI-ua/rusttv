//! Home's background (WALLPAPER.md): shows what `wallpaper.rs` has for the
//! session, and asks the platform for the next photo when it is due.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusttv_remote::settings::{COLOURS, Look};
use serde_json::json;
use slint::{ComponentHandle as _, Rgb8Pixel, SharedPixelBuffer};

use super::{Controller, PAGE_COLOUR, generated, settings_view::in_background};
use crate::wallpaper::{Settings, photo_file, photo_time, read_photo};

/// After this long the platform is asked again for a photo that is still due
/// (no network, an empty list).
const ASK_AGAIN: Duration = Duration::from_secs(10 * 60);

/// `Wallpaper.kind` in home.slint.
mod kind {
    pub const GLOW: i32 = 0;
    pub const COLOUR: i32 = 1;
    pub const PHOTO: i32 = 2;
}

/// A photo as it is on the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shown {
    look: Look,
    kids: bool,
    taken: SystemTime,
}

/// The controller's part for the background.
#[derive(Debug, Default)]
pub(super) struct Wallpaper {
    /// The photo on the screen, or the one a thread is reading.
    photo: Option<Shown>,
    /// When the platform was asked last for the adult's photo and the kids'.
    asked: [Option<Duration>; 2],
}

/// The background's settings and photos for the page.
pub(super) fn for_page(files: &Path, states: [Option<String>; 2]) -> serde_json::Value {
    let settings = Settings::load(files);
    let hex = |[red, green, blue]: [u8; 3]| format!("#{red:02x}{green:02x}{blue:02x}");
    let taken = |kids| {
        photo_time(files, kids)
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|since| since.as_secs())
    };
    let colours: Vec<_> = COLOURS
        .iter()
        .map(|&(id, from, to)| json!([id, hex(from), hex(to)]))
        .collect();
    json!({
        "adult": settings.adult,
        "kids": settings.kids,
        "colours": colours,
        // Null where the platform can't show photos.
        "states": states,
        "taken": [taken(false), taken(true)],
    })
}

impl Controller {
    /// Shows the background of the session's Home. Cheap when nothing
    /// changed; a thread reads a new photo.
    pub(super) fn sync_wallpaper(&mut self) {
        let (Some(files), Some(window)) = (self.files(), self.window.upgrade()) else {
            return;
        };
        let settings = Settings::load(&files);
        let (look, kids) = settings.shown(self.home.kids());
        let global = window.global::<generated::Wallpaper>();
        let colour = |[red, green, blue]: [u8; 3]| slint::Color::from_rgb_u8(red, green, blue);
        let plain = |kind: i32, from: [u8; 3], to: [u8; 3]| {
            global.set_from(colour(from));
            global.set_to(colour(to));
            global.set_kind(kind);
            // Its memory goes with it.
            global.set_photo(slint::Image::default());
        };
        let taken = photo_time(&files, kids);
        let (dim, blur, taken) = match (look, taken) {
            (Look::Photo { dim, blur, .. }, Some(taken)) => (*dim, *blur, taken),
            (Look::Colour { colour: id }, _) => {
                self.wallpaper.photo = None;
                match COLOURS.iter().find(|(known, ..)| known == id) {
                    Some(&(_, from, to)) => plain(kind::COLOUR, from, to),
                    None => plain(kind::GLOW, PAGE_COLOUR, PAGE_COLOUR),
                }
                return;
            }
            // The glow; also until the first photo is there.
            _ => {
                self.wallpaper.photo = None;
                plain(kind::GLOW, PAGE_COLOUR, PAGE_COLOUR);
                return;
            }
        };
        let shown = Shown {
            look: look.clone(),
            kids,
            taken,
        };
        if self.wallpaper.photo.as_ref() == Some(&shown) {
            return;
        }
        if self.wallpaper.photo.is_none() {
            // Not the glow for the moment that the photo needs.
            plain(kind::COLOUR, PAGE_COLOUR, PAGE_COLOUR);
        }
        self.wallpaper.photo = Some(shown.clone());
        let path = photo_file(&files, kids);
        let started = in_background(
            "rusttv-wallpaper",
            move || {
                read_photo(&path, dim, blur).map(|picture| {
                    SharedPixelBuffer::clone_from_slice(&picture.rgb, picture.width, picture.height)
                })
            },
            move |controller, picture| {
                // Meanwhile the session, the settings or the photo changed.
                if controller.wallpaper.photo.as_ref() != Some(&shown) {
                    return;
                }
                match picture {
                    Ok(pixels) => controller.show_photo(pixels),
                    Err(error) => {
                        log::warn!("reading the background's photo failed: {error}");
                        controller.wallpaper.photo = None;
                    }
                }
            },
        );
        if let Err(error) = started {
            log::warn!("starting the background's thread failed: {error}");
            self.wallpaper.photo = None;
        }
    }

    fn show_photo(&self, pixels: SharedPixelBuffer<Rgb8Pixel>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let global = window.global::<generated::Wallpaper>();
        global.set_photo(slint::Image::from_rgb8(pixels));
        global.set_kind(kind::PHOTO);
    }

    /// Asks for the photos that are due. Runs with the clock, once a minute
    /// while Home is on the screen.
    pub(super) fn ask_for_photos(&mut self) {
        let Some(files) = self.files() else {
            return;
        };
        let settings = Settings::load(&files);
        for kids in [false, true] {
            let now = (self.clock)();
            let asked = self.wallpaper.asked[usize::from(kids)];
            let lately = asked.is_some_and(|asked| now.saturating_sub(asked) < ASK_AGAIN);
            if !lately && settings.photo_due(&files, kids, SystemTime::now()) {
                self.next_photo(&settings, kids);
            }
        }
    }

    /// Asks the platform for another photo; [`Controller::sync_wallpaper`]
    /// shows it when it is there. Returns whether that background has photos.
    fn next_photo(&mut self, settings: &Settings, kids: bool) -> bool {
        let Some(source) = settings.source(kids) else {
            return false;
        };
        self.wallpaper.asked[usize::from(kids)] = Some((self.clock)());
        self.platform.next_wallpaper(kids, source);
        true
    }

    /// The settings page asks for another photo now.
    pub(super) fn web_next_photo(&mut self, files: &Path, kids: bool) -> bool {
        self.next_photo(&Settings::load(files), kids)
    }

    /// The settings page changed the background: shows it at once.
    pub(super) fn save_wallpaper(
        &mut self,
        files: &Path,
        settings: &Settings,
    ) -> std::io::Result<()> {
        settings.save(files)?;
        self.wallpaper.asked = [None; 2];
        self.sync_wallpaper();
        self.ask_for_photos();
        Ok(())
    }
}
