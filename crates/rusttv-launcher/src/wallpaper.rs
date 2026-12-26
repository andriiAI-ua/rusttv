//! Home's background (WALLPAPER.md): its settings (`wallpaper.json` in the
//! launcher's files directory) and the photo's pixels. The settings page in
//! a browser changes the settings; the platform downloads a photo and leaves
//! it in the files directory as plain pixels (`Wallpaper.kt`), and this
//! module makes it dark enough for Home's text.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusttv_remote::settings::{Dim, Look};
use serde::{Deserialize, Serialize};

use crate::screensaver::write_atomic;

/// The settings file.
const FILE: &str = "wallpaper.json";

/// The size of a photo file: `WIDTH` and `HEIGHT` in `Wallpaper.kt`.
pub(crate) const PHOTO_SIZE: (usize, usize) = (1920, 1080);
/// The bytes of a photo file: red, green and blue of each pixel, by rows.
const PHOTO_BYTES: usize = PHOTO_SIZE.0 * PHOTO_SIZE.1 * 3;
/// A blurred photo is this many times smaller; the GPU scales it up.
const BLUR_SHRINK: usize = 4;
/// The blur's reach in the small picture, on each side of a pixel.
const BLUR_REACH: usize = 6;

/// The adult's background, and the kids' when they have their own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Settings {
    #[serde(default)]
    pub adult: Look,
    #[serde(default)]
    pub kids: Option<Look>,
}

impl Settings {
    /// The stored settings; the glow without a readable file.
    pub(crate) fn load(dir: &Path) -> Self {
        let Ok(text) = fs::read(dir.join(FILE)) else {
            return Self::default();
        };
        serde_json::from_slice(&text)
            .inspect_err(|error| log::warn!("ignoring {FILE}: {error}"))
            .unwrap_or_default()
    }

    /// Stores the settings, and removes a photo that no longer belongs to
    /// them: then the next one is due at once.
    pub(crate) fn save(&self, dir: &Path) -> io::Result<()> {
        let old = Self::load(dir);
        let text = serde_json::to_vec(self).map_err(io::Error::other)?;
        write_atomic(&dir.join(FILE), &text)?;
        for kids in [false, true] {
            let source = self.source(kids);
            if source.is_none() || source != old.source(kids) {
                forget_photo(dir, kids);
            }
        }
        Ok(())
    }

    /// The own background of the adult's Home, or of the kids'.
    fn own(&self, kids: bool) -> Option<&Look> {
        if kids {
            self.kids.as_ref()
        } else {
            Some(&self.adult)
        }
    }

    /// Where that background's photos come from; `None` when it has none.
    pub(crate) fn source(&self, kids: bool) -> Option<&str> {
        match self.own(kids)? {
            Look::Photo { source, .. } => Some(source),
            _ => None,
        }
    }

    /// The background of a session's Home, and whether it is the kids' own.
    pub(crate) fn shown(&self, kids: bool) -> (&Look, bool) {
        match &self.kids {
            Some(look) if kids => (look, true),
            _ => (&self.adult, false),
        }
    }

    /// Whether that background needs a new photo at `now`.
    pub(crate) fn photo_due(&self, dir: &Path, kids: bool, now: SystemTime) -> bool {
        let Some(Look::Photo { hours, .. }) = self.own(kids) else {
            return false;
        };
        let Some(taken) = photo_time(dir, kids) else {
            return true;
        };
        // A photo from the future: the TV's clock was wrong, so its age is
        // not known.
        *hours > 0
            && now.duration_since(taken).map_or(true, |age| {
                age >= Duration::from_secs(u64::from(*hours) * 3600)
            })
    }
}

/// The photo's file (`Wallpaper.kt` writes it).
pub(crate) fn photo_file(dir: &Path, kids: bool) -> PathBuf {
    dir.join(if kids {
        "wallpaper-kids.rgb"
    } else {
        "wallpaper-adult.rgb"
    })
}

/// When the photo came; `None` without one.
pub(crate) fn photo_time(dir: &Path, kids: bool) -> Option<SystemTime> {
    let meta = fs::metadata(photo_file(dir, kids)).ok()?;
    (meta.len() == PHOTO_BYTES as u64)
        .then(|| meta.modified().ok())
        .flatten()
}

fn forget_photo(dir: &Path, kids: bool) {
    if let Err(error) = fs::remove_file(photo_file(dir, kids))
        && error.kind() != io::ErrorKind::NotFound
    {
        log::warn!("removing the background's photo failed: {error}");
    }
}

/// A photo that is ready to show: RGB pixels by rows.
pub(crate) struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// Reads the photo and makes it ready for Home's text. It takes tens of
/// milliseconds on a TV: not for the UI thread.
pub(crate) fn read_photo(path: &Path, dim: Dim, blur: bool) -> io::Result<Picture> {
    let rgb = fs::read(path)?;
    if rgb.len() != PHOTO_BYTES {
        return Err(io::Error::other("not a photo of the launcher's size"));
    }
    Ok(prepare(rgb, PHOTO_SIZE, dim, blur))
}

fn prepare(rgb: Vec<u8>, size: (usize, usize), dim: Dim, blur: bool) -> Picture {
    let (mut rgb, (width, height)) = if blur {
        blurred(&rgb, size)
    } else {
        (rgb, size)
    };
    let table = dim_table(&rgb, dim);
    for value in &mut rgb {
        *value = table[usize::from(*value)];
    }
    Picture {
        width: u32::try_from(width).unwrap_or(0),
        height: u32::try_from(height).unwrap_or(0),
        rgb,
    }
}

/// The photo [`BLUR_SHRINK`] times smaller, and soft.
fn blurred(rgb: &[u8], (width, height): (usize, usize)) -> (Vec<u8>, (usize, usize)) {
    let (small_w, small_h) = (width / BLUR_SHRINK, height / BLUR_SHRINK);
    let mut small = Vec::with_capacity(small_w * small_h * 3);
    for y in 0..small_h {
        for x in 0..small_w {
            for channel in 0..3 {
                let mut sum = 0;
                for row in 0..BLUR_SHRINK {
                    let start = (y * BLUR_SHRINK + row) * width + x * BLUR_SHRINK;
                    let pixels = &rgb[start * 3..(start + BLUR_SHRINK) * 3];
                    sum += pixels
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .map(|pixel| u32::from(pixel[channel]))
                        .sum::<u32>();
                }
                small.push(average(sum, BLUR_SHRINK * BLUR_SHRINK));
            }
        }
    }
    // Two box blurs in each direction look like one smooth blur.
    for _ in 0..2 {
        small = box_blur(&small, small_w, small_h, true);
        small = box_blur(&small, small_w, small_h, false);
    }
    (small, (small_w, small_h))
}

fn average(sum: u32, count: usize) -> u8 {
    u8::try_from(sum / u32::try_from(count).unwrap_or(1)).unwrap_or(u8::MAX)
}

/// Each pixel becomes the average of its neighbours along one direction.
fn box_blur(rgb: &[u8], width: usize, height: usize, across: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgb.len());
    for y in 0..height {
        for x in 0..width {
            let (at, end) = if across { (x, width) } else { (y, height) };
            let near = at.saturating_sub(BLUR_REACH)..(at + BLUR_REACH + 1).min(end);
            for channel in 0..3 {
                let sum = near
                    .clone()
                    .map(|i| {
                        let pixel = if across { y * width + i } else { i * width + x };
                        u32::from(rgb[pixel * 3 + channel])
                    })
                    .sum();
                out.push(average(sum, near.len()));
            }
        }
    }
    out
}

/// The highest luminance (WCAG's relative luminance) of the photo's bright
/// parts. White text on `Medium` has a contrast of 6.8, the grey captions 3;
/// on `Strong` the captions have 4.6 (WCAG asks for 3 for large text).
fn luminance_limit(dim: Dim) -> f32 {
    match dim {
        Dim::Light => 0.16,
        Dim::Medium => 0.09,
        Dim::Strong => 0.045,
    }
}

/// The share of the photo that counts as its bright parts, in percent. A
/// small lamp or the sun may be brighter than the limit.
const BRIGHT_PERCENT: usize = 5;

/// The new value of each colour value: the photo's bright parts come down
/// to the limit, and all of it by the same factor.
fn dim_table(rgb: &[u8], dim: Dim) -> [u8; 256] {
    let linear: [f32; 256] = std::array::from_fn(|value| to_linear(value as f32 / 255.0));
    // A sample is enough: every 7th pixel (7 has no common factor with the
    // width, so the samples don't fall in columns).
    let mut levels = [0_usize; 256];
    let mut count = 0;
    for pixel in rgb.as_chunks::<3>().0.iter().step_by(7) {
        let [red, green, blue] = [0, 1, 2].map(|i| linear[usize::from(pixel[i])]);
        let luminance = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        levels[(luminance * 255.0) as usize] += 1;
        count += 1;
    }
    let mut brighter = 0;
    let bright = (0..256)
        .rev()
        .find(|&level| {
            brighter += levels[level];
            brighter * 100 > count * BRIGHT_PERCENT
        })
        .unwrap_or(0);
    let factor = (luminance_limit(dim) * 255.0 / bright.max(1) as f32).min(1.0);
    std::array::from_fn(|value| (to_srgb(linear[value] * factor) * 255.0).round() as u8)
}

/// A colour value (0..1) as light.
fn to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Light as a colour value (0..1).
fn to_srgb(light: f32) -> f32 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

/// Writes a photo of one colour, as `Wallpaper.kt` would.
#[cfg(test)]
pub(crate) fn write_test_photo(dir: &Path, kids: bool, colour: [u8; 3]) {
    fs::write(photo_file(dir, kids), colour.repeat(PHOTO_BYTES / 3)).unwrap();
}

#[cfg(test)]
mod tests {
    use rusttv_remote::settings::COLOURS;

    use super::*;

    /// `Theme.text` and `Theme.text-dim` (theme.slint).
    const TEXT: [u8; 3] = [0xF2, 0xF3, 0xF5];
    const TEXT_DIM: [u8; 3] = [0xA4, 0xA9, 0xB4];

    fn luminance(colour: [u8; 3]) -> f32 {
        let [red, green, blue] = colour.map(|value| to_linear(f32::from(value) / 255.0));
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    }

    fn contrast(text: [u8; 3], under: [u8; 3]) -> f32 {
        (luminance(text) + 0.05) / (luminance(under) + 0.05)
    }

    fn photo(source: &str, hours: u32) -> Look {
        Look::Photo {
            source: source.to_owned(),
            hours,
            dim: Dim::Medium,
            blur: false,
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rusttv-wall-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// WCAG AA for normal text on both ends of each ready background.
    #[test]
    fn text_is_readable_on_every_ready_background() {
        for (id, from, to) in COLOURS {
            for under in [from, to] {
                assert!(contrast(TEXT, under) >= 7.0, "{id}");
                assert!(contrast(TEXT_DIM, under) >= 4.5, "{id}");
            }
        }
    }

    #[test]
    fn bright_photos_become_dark_enough_and_dark_ones_stay() {
        let size = (64, 32);
        let one = |colour: [u8; 3], dim| {
            let rgb = prepare(colour.repeat(64 * 32), size, dim, false).rgb;
            assert!(
                rgb.as_chunks::<3>()
                    .0
                    .iter()
                    .all(|pixel| pixel == &rgb[..3])
            );
            [rgb[0], rgb[1], rgb[2]]
        };
        for (dim, text, captions) in [
            (Dim::Light, 4.5, 2.0),
            (Dim::Medium, 6.5, 3.0),
            (Dim::Strong, 9.5, 4.5),
        ] {
            let white = one([255, 255, 255], dim);
            assert!(contrast(TEXT, white) >= text, "{dim:?}: {white:?}");
            assert!(contrast(TEXT_DIM, white) >= captions, "{dim:?}: {white:?}");
            assert_eq!(one([20, 30, 25], dim), [20, 30, 25], "{dim:?}");
            assert_eq!(one([0, 0, 0], dim), [0, 0, 0], "{dim:?}");
        }
        // One bright spot (under 5 percent) doesn't darken a dark photo.
        let mut night = [10, 12, 20].repeat(64 * 32);
        night[..3 * 60].fill(255);
        assert_eq!(prepare(night.clone(), size, Dim::Medium, false).rgb, night);
    }

    #[test]
    fn a_blurred_photo_is_small_and_soft() {
        // Black on the left, dark grey on the right.
        let size = (640, 320);
        let mut rgb = Vec::new();
        for _ in 0..320 {
            rgb.extend([0, 0, 0].repeat(320));
            rgb.extend([40, 40, 40].repeat(320));
        }
        let soft = prepare(rgb, size, Dim::Light, true);
        assert_eq!((soft.width, soft.height), (160, 80));
        assert_eq!(soft.rgb.len(), 160 * 80 * 3);
        let row: Vec<u8> = soft.rgb.iter().step_by(3).take(160).copied().collect();
        assert_eq!(
            (row[0], row[159]),
            (0, 40),
            "far from the edge nothing changes"
        );
        assert!(row.is_sorted(), "{row:?}");
        assert!(row[79] > 5 && row[80] < 35, "the edge is soft: {row:?}");
    }

    #[test]
    fn only_a_photo_of_the_right_size_is_read() {
        let dir = temp_dir("size");
        let path = photo_file(&dir, false);
        assert!(read_photo(&path, Dim::Light, false).is_err(), "no file");
        fs::write(&path, [0; 100]).unwrap();
        assert!(read_photo(&path, Dim::Light, false).is_err());
        assert_eq!(photo_time(&dir, false), None);
        write_test_photo(&dir, false, [9, 8, 7]);
        let picture = read_photo(&path, Dim::Light, false).unwrap();
        assert_eq!((picture.width, picture.height), (1920, 1080));
        assert_eq!(picture.rgb[..3], [9, 8, 7]);
        assert!(photo_time(&dir, false).is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_photo_is_due_without_one_and_after_its_hours() {
        let dir = temp_dir("due");
        let settings = |hours| Settings {
            adult: photo("ambient", hours),
            kids: None,
        };
        let now = SystemTime::now();
        assert!(!Settings::default().photo_due(&dir, false, now), "the glow");
        assert!(settings(0).photo_due(&dir, false, now), "no photo yet");
        assert!(!settings(0).photo_due(&dir, true, now), "no own background");

        write_test_photo(&dir, false, [0; 3]);
        let hour = Duration::from_secs(3600);
        let now = photo_time(&dir, false).unwrap();
        assert!(!settings(3).photo_due(&dir, false, now + 2 * hour));
        assert!(settings(3).photo_due(&dir, false, now + 3 * hour));
        assert!(!settings(0).photo_due(&dir, false, now + 999 * hour));
        assert!(
            settings(3).photo_due(&dir, false, now - hour),
            "a wrong clock"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_photo_goes_with_its_source() {
        let dir = temp_dir("source");
        let has = |kids| photo_file(&dir, kids).exists();
        let save = |adult: Look, kids: Option<Look>| {
            Settings { adult, kids }.save(&dir).unwrap();
        };
        assert_eq!(Settings::load(&dir), Settings::default());
        save(photo("ambient", 3), Some(photo("lists", 3)));
        write_test_photo(&dir, false, [1; 3]);
        write_test_photo(&dir, true, [2; 3]);

        save(photo("ambient", 24), Some(photo("ambient", 3)));
        assert!(has(false), "the same source: only the time changed");
        assert!(!has(true), "another source");
        assert_eq!(Settings::load(&dir).adult, photo("ambient", 24));

        write_test_photo(&dir, true, [2; 3]);
        save(Look::default(), None);
        assert!(!has(false) && !has(true));
        // A broken file is the glow.
        fs::write(dir.join(FILE), "{").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_kids_have_the_adults_background_until_they_get_their_own() {
        let mut settings = Settings {
            adult: photo("ambient", 3),
            kids: None,
        };
        assert_eq!(settings.shown(true), (&photo("ambient", 3), false));
        settings.kids = Some(Look::default());
        assert_eq!(settings.shown(true), (&Look::default(), true));
        assert_eq!(settings.shown(false), (&photo("ambient", 3), false));
    }
}
