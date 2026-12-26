# Dashboard app

*Fork branch `profiles-pin`, 2026-12-22. Checked in an Android emulator; not
tested on a TV yet.*

A separate Android app, `ai.rusttv.dashboard`: one screen with the date, the
weather, the air alarm, the power and the year. RustTV shows its tile like
any other app's. The picture is the one that the owner's TRMNL server sends
to Telegram, drawn by the TV itself for a 16:9 screen.

## Owner decisions (2026-12-22)

1. Its own app, not a part of the launcher, with its settings on RustTV's
   settings page.
2. The TV draws the board. The first picture comes from a copy on the TV, and
   the servers are asked at the same time.
3. The board refreshes once a minute; the weather is asked every 3 hours.
4. The weather comes from meteo.gov.ua by default (SCREENSAVER.md § 3a), so
   the app works without Home Assistant.

## 1. What it shows

- **Top:** the date, the weekday, the temperature outside, and tomorrow's
  weather.
- **The alarm's strip:** no alarm, yellow or red with its start (ALARM.md).
- **Air:** the humidity, and the air quality index with its level. Without
  an index: the sky's words.
- **Power:** whether there is power and whose it is, the outage queue, the
  next change by the schedule and the voltage. Without sensors for it: the
  forecast for up to 3 days.
- **Year:** how much of it has passed.
- **The last line:** when all sources answered last, or which one doesn't
  answer.

The board's words are Ukrainian only, as meteo.gov.ua's are. OK on the remote
asks the sources again at once.

The app doesn't keep the screen on: the TV's screensaver starts over it as
usual, so the still picture doesn't stay on an OLED screen.

## 2. Fast

`board.json` and the site's last answer stay in the app's private files. The
app draws them before it asks anything, then asks the settings, and then the
weather, the alarm and Home Assistant at the same time; each answer goes on
the board as it comes. No address, token or key is in that copy.

Kept values are at most a day old. Once their source answered or failed, a
sensor older than 30 minutes shows "н/д", and an observation older than 9
hours "—". A kept alarm older than 3 minutes doesn't show at all: the strip
says "Перевіряю тривогу…".

## 3. Home Assistant

Optional: its address, a long-lived token and, for each value, up to 4
sensors. The first sensor with a fresh value counts.

| Value | Sensor |
|---|---|
| Temperature, humidity, air quality | numbers; the change since this time yesterday comes from the history |
| Voltage | the UPS's input; from 100 V the home has power |
| UPS | NUT's status: `OL` power, `OB` battery |
| Power from the grid | `on` or `off`; without it the board doesn't say whose the power is |
| Next power-off, next power-on | a time, a number with a unit (`h`, `min`), or "1h 20m" |

Without a temperature or humidity here, meteo.gov.ua's are shown.

With Svitlo.live's `sensor.<name>_next_power_off` the app also asks
`calendar.<name>` and `binary_sensor.<name>_emergency_outages`, as
a TRMNL server does. They tell the queue ("черга 3.2"), emergency outages, and a
supplier that gives no schedule ("Графік: немає") from a schedule without
outages ("без вимкнень"). The page's label is for a home without them.

## 4. Settings

The launcher keeps them, because the settings page is the launcher's:
`dashboard.json` (`dashboard.rs`), `alarm.json` and the weather's city. The
page has a **Dashboard** tab only while the app is installed; its request is
`{"op":"dashboard","home":…}`.

The app reads them from the launcher's `SettingsProvider`
(`content://ai.rusttv.launcher.settings/`): one row, read only. The row can
hold Home Assistant's token and the alarm's key, so the provider answers only
an app with **the launcher's own signature**. Both APKs come from one build
with one key. With other keys the board says "Немає доступу до налаштувань
RustTV".

Without the launcher the app uses the defaults: the city of the TV's internet
address, no alarm, no Home Assistant.

## 5. Build and install

`android/build.sh` builds it with the launcher:
`android/dashboard/build/outputs/apk/release/dashboard-release.apk`, one APK
for every TV (no native code), with the launcher's version. Install it with
`adb install -r`; the launcher's own update doesn't install or update it.
The GitHub release workflows don't publish this APK.

## Code layout

- `android/dashboard/`: `DashboardActivity.kt` (when to ask), `Settings.kt`,
  `Home.kt` (Home Assistant), `Kept.kt` (the copy), `Board.kt` (the texts),
  `BoardView.kt` (the drawing).
- `android/shared/src/`: `Net.kt`, `Cities.kt`, `Meteo.kt` and `Alarm.kt`,
  compiled into both apps.
- `SettingsProvider.kt` in the launcher.
