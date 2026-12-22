# Air alarm

*Fork branch `profiles-pin`, 2026-12-22. Checked in an Android emulator
with a pretend Gotify server; not tested on a TV yet.*

Where RustTV gets the air alarm of the TV's region, and the red rocket that
it shows over other apps. The dashboard app (DASHBOARD.md) shows the same
alarm. Off until an adult chooses a source on the settings page in a browser
(PROFILES.md § 8), page **Air alarm**.

## Owner decisions (2026-12-22)

1. The alarm comes from the owner's own alarm service: through **Gotify** when there is one, or
   **directly** from the Ukraine Alarm service with a key that is entered in
   the settings.
2. When Gotify brings a **red** alarm, a red rocket blinks in the top right
   corner of the screen for 30 seconds and then goes away.

## 1. The sources

| | Gotify | Directly |
|---|---|---|
| Asks | `GET <url>/message` on the owner's server | `GET https://api.ukrainealarm.com/api/v3/alerts/<region>` |
| Secret | a **client's** token (`X-Gotify-Key`); an application's token can't read | an API key (`Authorization`) |
| Region | the one of the alarm service | chosen on the page |
| How often | the rocket: every 10 s while the screen is on; the dashboard: once a minute while it is open | the dashboard: at most once a minute |
| Rocket | yes | no |

**Gotify** has events, not a state: the newest message about the alarm is
the state. The title's start names the event, as the alarm service writes
it: "🔴 Червона тривога:", "🟡 Жовта тривога:", "🔴
Тривога стала червоною:", "🟡 Тривога стала жовтою:", "🔴 / 🟡 … триває:",
"🟢 Відбій тривоги:" and "📍 Регіон змінено:". Other messages are skipped, up
to 500. If that service stops, no event comes and the last state stays:
RustTV can't tell.

**Directly:** a key allows one request a minute for everything that uses it,
so a key that the alarm service uses doesn't fit here (HTTP 429). That is
also why only the dashboard uses this source, and only while it is open. An
alert without a level, or with a level that RustTV doesn't know, counts as
red. The region ids on the page are those of the JAAM project's
`regions.json`; the ids of Kyiv, Kyiv region and Crimea are also in
the alarm service's tests. The answer names its region.

## 2. The red rocket

`AlarmWatch.kt` runs in the RustTV Pointer accessibility service (REMOTE.md
§ 5), because that service lives while the TV is on and may draw over other
apps. Without the service there is no rocket, and the page says so.

- It shows for a new red alarm: one that started red, or turned from yellow
  to red. Each red alarm shows once, also after a restart.
- A red alarm older than 10 minutes (the TV was off) is no news: no rocket.
- The window takes no touches, keys or focus, so the app in front goes on.
- It blinks half a second on, half a second off. That isn't an Android
  animation, because the TV's animation scale can be 0.
- "Show the rocket now" on the page shows it without an alarm.

The rocket is a help for the eyes, not a warning system: a TV that is off,
without network or with a stopped alarm service shows nothing.

## 3. Settings and privacy

`alarm.json` in the launcher's private files, written by `alarm.rs`:
`{"from":"gotify","url":…,"token":…}` or
`{"from":"direct","key":…,"region":…}`. No file: no alarm.

- The page's requests are `{"op":"alarm","source":…}` (none: off, and the
  secret goes with the file) and `{"op":"alarm_test"}`.
- The TV takes the token or the key only over HTTPS, and never gives it back
  to the page or to a log. Without a new token it keeps the one it has, but
  only for the same Gotify address.
- Plain http only to names under `.lan`, as for the screensaver
  (SCREENSAVER.md § 6). A request with a secret follows no redirect.

## Code layout

- `android/shared/src/ai/rusttv/shared/Alarm.kt`: both sources; the launcher
  and the dashboard app compile it in.
- `AlarmWatch.kt`, `RocketView.kt`, `PointerService.kt` in the launcher.
- `crates/rusttv-launcher/src/alarm.rs`: the settings file.
