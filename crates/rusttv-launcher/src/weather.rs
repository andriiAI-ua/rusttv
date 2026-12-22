//! The weather's city (SCREENSAVER.md § 3a), in the launcher's files
//! directory: the adult's choice from the settings page, and the city that
//! the TV found by its internet address (`Cities` in Cities.kt, which reads
//! the one and writes the other).

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::screensaver::write_atomic;

/// The adult's choice.
const CHOSEN_FILE: &str = "weather-city.json";
/// The city of the internet address.
const FOUND_FILE: &str = "weather-city-found.json";

#[derive(Serialize, Deserialize)]
struct City {
    station: u32,
}

fn read(path: &Path) -> Option<u32> {
    let text = std::fs::read(path).ok()?;
    let city: City = serde_json::from_slice(&text).ok()?;
    Some(city.station)
}

/// The chosen city's station; 0: by the internet address.
pub(crate) fn chosen(dir: &Path) -> u32 {
    read(&dir.join(CHOSEN_FILE)).unwrap_or(0)
}

/// The station of the city found last; 0: the address isn't in Ukraine;
/// `None`: not looked for yet.
pub(crate) fn found(dir: &Path) -> Option<u32> {
    read(&dir.join(FOUND_FILE))
}

/// Keeps the choice; 0 goes back to the internet address.
pub(crate) fn choose(dir: &Path, station: u32) -> io::Result<()> {
    let text = serde_json::to_vec(&City { station }).map_err(io::Error::other)?;
    write_atomic(&dir.join(CHOSEN_FILE), &text)
}

#[cfg(test)]
mod tests {
    use rusttv_remote::settings::CITIES;

    /// The page's list and the TV's have the same cities.
    #[test]
    fn the_cities_are_the_tvs() {
        let kotlin = include_str!("../../../android/shared/src/ai/rusttv/shared/Cities.kt")
            .replace('\r', "");
        let cities: Vec<(u32, String)> = kotlin
            .lines()
            .filter_map(|line| {
                let mut parts = line.trim().strip_prefix("City(")?.split(", ");
                let station = parts.next()?.parse().ok()?;
                Some((station, parts.next()?.trim_matches('"').to_owned()))
            })
            .collect();
        let page: Vec<(u32, String)> = CITIES
            .iter()
            .map(|(station, name)| (*station, (*name).to_owned()))
            .collect();
        assert_eq!(cities, page);
    }
}
