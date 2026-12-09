# Photo screensaver — design

Status (2026-12-09): **phases 1 and 2a built, not tested on a TV.**
Phase 1 is the screensaver itself and the `rusttv screensaver` commands
that choose it. Phase 2a is its settings on the settings page in a
browser. Phase 2b (§ 7), photo lists on the NAS, is still to come.

The idea comes from Kodi's *Kaster* screensaver add-on (Chromecast-style
photos with a clock). RustTV has none of its code: the screensaver is an
Android *dream* in the launcher's APK, so it also shows over other apps,
when the TV is idle.

## Owner decisions (2026-12-08)

1. **An Android screensaver** (`DreamService`) in the RustTV APK, not a
   screen inside Home. Google TV has no menu to choose a screensaver of
   another app, so the computer chooses it with a typed, reversible
   command (§ 4).
2. **Photos:** the Chromecast Ambient list, and the owner's own photos
   from the NAS (§ 5).
3. **Over the photo:** a clock, the date, and the sky and temperature from
   Home Assistant. No photo credits.
4. **Animation:** a choice in the settings. A fade is the default; a slow
   pan and zoom is the option.

## 1. What it shows

- One photo at a time, full screen (cropped to fill it), for 20 s by
  default. The next photo comes with a 1 s fade, or, with pan and zoom,
  each photo also zooms from 110 % to 125 % and moves up to 4 % of the
  screen while it shows.
- Bottom left, over a dark gradient: the weather (a symbol for the sky and
  the temperature, e.g. "☁️ 3°"), the clock (`h:mm` or `HH:mm`, as the TV's
  24-hour setting says) and the date (the weekday, the day and the month,
  in the TV's language). The weather updates every 10 minutes.
- The clock and the date move by up to 12 dp each minute, so they don't
  stay on the same pixels of an OLED screen.
- Photos come from each source in turn (the Ambient list, then each list
  of the owner's), each source in a shuffled order. The sources load again
  every 6 hours.
- When 10 photos in a row fail (no network, a bad list), it shows "No
  photos to show. Check the TV's network: RustTV tries again in a minute."
  and tries again after 60 s.
- Any key on the remote ends it (the dream isn't interactive).

## 2. How Android starts it

The launcher's APK has the dream service `ai.rusttv.launcher/.PhotoDream`.
Only the system can bind it (`android.permission.BIND_DREAM_SERVICE`).

Android starts the dream that the secure setting `screensaver_components`
names, when the TV is idle for the time set in the TV's own settings. On
Google TV that setting is Google's slideshow (`dreamx`, "Backdrop") by
default, and the TV's settings offer no other screensaver. `rusttv
screensaver set` changes it (§ 4); the timeout stays the TV's.

When `screensaver_enabled` is `0`, the TV turns the screen off instead of
starting a screensaver. `screensaver set` doesn't change that: the plan
has a note, and `screensaver status` shows it.

## 3. The settings file

The dream reads `screensaver.json` in the launcher's private files
(`/data/user/0/ai.rusttv.launcher/files/`) each time it starts. A missing
file, a file over 64 KiB, or a file that isn't valid JSON gives the
defaults. A field that is missing or out of range takes its default.

| Field | Type | Default | Meaning |
|---|---|---|---|
| `interval_s` | number | `20` | How long each photo shows, 5–600 s |
| `animation` | string | `"fade"` | `"pan_zoom"` for pan and zoom; any other value is a fade |
| `ambient` | boolean | `true` | Photos from the Chromecast Ambient list (§ 6) |
| `lists` | array of strings | `[]` | Photo lists on the home network (§ 5): at most 8 `http://` or `https://` URLs; other entries are ignored |
| `clock` | boolean | `true` | Show the clock |
| `date` | boolean | `true` | Show the date |
| `weather` | object | none | Home Assistant: `url` (`http(s)://…`), `token` (a long-lived access token), `weather` (a `weather.*` entity), `temperature` (optional: a sensor to show instead of the weather entity's temperature) |

An entity id must match `^[a-z_]+\.[a-z0-9_]+$`, because it goes into the
request path. A `weather` object with a bad URL, an empty token, a token
with spaces or a bad entity id counts as no weather.

```json
{
  "interval_s": 30,
  "animation": "pan_zoom",
  "ambient": true,
  "lists": ["http://nas.example.lan/photos/list.json"],
  "weather": {
    "url": "http://homeassistant.example.lan:8123",
    "token": "<long-lived access token>",
    "weather": "weather.home",
    "temperature": "sensor.outside_temperature"
  }
}
```

The launcher writes this file from the settings page in a browser
(PROFILES.md § 8), page **Screensaver**: the animation, the seconds per
photo, the clock, the date, the Ambient photos, the photo lists and the
weather. The file is written whole (a temporary file, then a rename), so
the dream never reads half of it. The TV's own Settings has no rows for
the screensaver: addresses and a token are hard to type with a remote.
Until the page saves, the defaults apply: Ambient photos, the clock and
the date, a fade every 20 s.

The token is entered on the page only, never in a chat, a command line
or a file in git:

- The TV takes a token only over HTTPS (`https_only` over plain http);
  the page also disables the token field there.
- The page never gets the token back: its state says only that there is
  one.
- Without a new token the TV keeps its token, but only for the same Home
  Assistant address. A new address needs the token again (`no_token`),
  so the page can't send the stored token to another server.
- The page and the TV check the addresses (http or https, no spaces or
  user name, plain http only to `.lan`) and the entity ids as the dream
  does (`is_web_url`, `is_entity` in `rusttv-remote`).

## 4. The command and the setting

`rusttv screensaver status | set | restore` (CLI.md):

- `status` reads `screensaver_components` and `screensaver_enabled` and
  checks that the installed launcher has the dream. Read-only.
- `set` is a plan with one R2 step: `settings put secure
  screensaver_components ai.rusttv.launcher/.PhotoDream`. Its undo puts
  back the value read first: `settings put secure screensaver_components
  <value>`, or `settings delete secure screensaver_components` when it was
  unset. The step is verified by reading the setting back. The typed
  confirmation is `screensaver`; the journal is
  `<ms>-screensaver-set.toml`.
- `restore` undoes the newest restorable `screensaver-set` journal for the
  TV's firmware (or the one `--journal` names): a `screensaver-set-restore`
  plan, confirmation `restore`. A value already back is skipped. A value
  changed since (in the TV's settings, or by another app) is left as it is
  and named. When nothing is left to undo, the journal is marked restored
  and the command fails with `PRECONDITION_FAILED`.

`set` refuses (`PRECONDITION_FAILED`) when the launcher isn't installed,
when the installed launcher has no dream (upgrade it first), when the
screensaver is already RustTV's, and when the current value can't be put
back later: a value that isn't a list of components (`package/class`,
comma-separated, at most 1024 characters).

The command layer has no free-form setting here (SECURITY.md § Risk
classes): `ScreensaverKey` allows the two keys above, and
`DreamComponents` allows only a validated component list. `set` only ever
writes RustTV's dream; any other value is written only by an undo, and
only the value that the journal recorded.

Restore the screensaver before `rusttv launcher uninstall`. What a TV
does when `screensaver_components` names a dream that isn't installed
isn't tested.

## 5. Photo lists on the home network

A photo list is a JSON array, served over http(s) on the home network. An
entry is a URL string, or an object with a `url` field (other fields are
ignored). A relative URL counts from the list's own URL.

```json
[
  "2024/sea.jpg",
  {"url": "2025/hills.jpg"},
  "http://nas.example.lan/photos/2023/snow.jpg"
]
```

- A list is at most 8 MiB; a photo is at most 24 MiB.
- The TV decodes the photos itself: JPEG, PNG and WebP, and any other
  format the TV's Android decodes. The EXIF orientation is applied.
- A photo is decoded at about the screen's size, so large photos use
  little memory.

Phase 2 adds a script on the NAS that writes such a list from a photo
folder, and a web server location that only the home network can open.

## 6. Network and privacy

The dream connects only while it runs, and only to these addresses:

| Address | What | When |
|---|---|---|
| `raw.githubusercontent.com` | The Chromecast Ambient list, a third party's list on GitHub (`guss77/chromecast-ambient-scapper`) | At most once a week; the copy is kept in the app's cache, and an older copy is used when GitHub doesn't answer |
| `*.googleusercontent.com` | The Ambient photos | Each photo; URLs in the list for any other host, or not https, are dropped |
| The `lists` URLs and their photos | The owner's photos | Each list every 6 hours, each photo when it shows |
| Home Assistant's `url` | `GET /api/states/<entity>` with the token as a bearer token | Every 10 minutes |

- Plain http goes only to names under `.lan` (`res/xml/network_security_config.xml`);
  every other address needs https, with the system's certificate
  authorities. A certificate from the home certificate authority
  (PROFILES.md § 8) isn't trusted here, so use http for `.lan` names.
- A request with the token doesn't follow redirects, so the token goes
  only to the address in the settings.
- Each request has a 10 s connect and a 20 s read timeout, and a size
  limit: 8 MiB for a list, 24 MiB for a photo, 64 KiB for a Home
  Assistant answer.
- The token is in the launcher's private files only. It isn't logged, it
  isn't in the TV's history, and the settings page never gets it back
  (§ 3).
- Nothing is sent but these requests: no account, no statistics.

The Ambient list is a third party's work. If it changes, Ambient photos
can stop; the owner's lists still show.

## 7. Phases

1. **Built (2026-12-08):** the dream with the default settings, the
   `rusttv screensaver` commands, and the `.lan` cleartext rule.
2. **2a, built (2026-12-09):** the settings (§ 3) on the settings page
   (PROFILES.md § 8): Home Assistant's address, the token, the entities,
   the lists, the interval, the animation and the switches.
   **2b, next:** a photo-list script for the NAS and a web server
   location that only the home network can open. The owner's data for
   it (the photo folder, names the TV can resolve) is still to come.

## 8. Tests

- `rusttv-core`: the command, its undo and its validation; the plan and
  the restore plan against a fake TV (`screensaver.rs`).
- `rusttv-cli`: `screensaver set` and `restore` against `rusttv-fake-tv`,
  with the journal (`tests/history.rs`).
- `rusttv-remote`: the page's request and its checks (`settings.rs`); a
  token over plain http is refused (`server.rs`).
- `rusttv-launcher`: the file has the dream's fields and no `null`; a bad
  file gives the defaults; the page and the log never get the token
  (`screensaver.rs`); the token stays with its address (`ui.rs`).
- The page in a browser, against a stub of the TV (not in the
  repository): the checks' messages, the token field over http and over
  https, the token kept for the same address and asked again for
  another.
- Android: the Kotlin code and the resources build (`assembleRelease`
  without the Rust library), lint has no error, `check-dex.sh` passes.
- On a TV (not done yet): `screensaver set`, then the TV idle for its
  timeout shows the photos, the clock and the date; any key ends it;
  `screensaver restore` brings the TV's own screensaver back.

## Open questions

- The kids' time (PROFILES.md § 2a) counts while the screen is on. A
  dream keeps the screen on, so the time may also count while the
  screensaver shows. Check on the TV.

## Code layout

| Part | Where |
|---|---|
| Commands and checks | `crates/rusttv-core/src/command.rs` (`ScreensaverSetting`, `SetScreensaver`, `DreamComponents`), `plan.rs` (`Check::ScreensaverIs`) |
| Plans | `crates/rusttv-core/src/screensaver.rs` |
| CLI | `crates/rusttv-cli/src/screensaver.rs` |
| The settings file | `crates/rusttv-launcher/src/screensaver.rs`, `src/ui/web_view.rs` |
| The settings page | `crates/rusttv-remote/src/settings.rs` (`Request::Screensaver`), `page/settings.html`, `page/settings.js` |
| The dream | `android/app/src/main/java/ai/rusttv/launcher/PhotoDream.kt` |
| Settings, network, decoding | `android/app/src/main/java/ai/rusttv/launcher/DreamPhotos.kt` |
| Manifest and resources | `AndroidManifest.xml` (`.PhotoDream`), `res/xml/photo_dream.xml`, `res/xml/network_security_config.xml` |
