# Profiles and the adult PIN

*Fork branch `profiles-pin`, 2026-12-07. Not upstream yet: PANEL_STUDIO.md
§ 16 Q20 asks for a SECURITY.md decision first; SECURITY.md "Profiles and
the adult PIN" holds this branch's rules.*

RustTV has two profiles: **Adult** (every app and Settings) and **Kids**
(only the apps chosen for them). The kids' profile is optional. An adult
PIN of four digits guards the adult profile, with or without the kids'
profile.

## 1. The gate

The gate is the screen in front of Home: "Who is watching?" (Adult, Kids)
when the kids' profile is on, else only the PIN wheel.

| Kids' profile | PIN | After a start, after the TV slept, and on "Change profile" |
|---|---|---|
| off | off | Home, no gate |
| off | on | the PIN wheel; the adult profile after the right PIN |
| on | off | the choice; Adult and Kids both open on OK |
| on | on | the choice; Kids open on OK, Adult needs the PIN |

- **When it shows:** after every start of the launcher (nobody is signed
  in after a restart or a reboot); when the TV's screen goes off
  (standby: Android's `ACTION_SCREEN_OFF`) in the adult profile; from the
  "Change profile" tile; from Settings → PIN and sign-in → "Leave the
  adult profile".
- **The "Change profile" tile** (`panel:profiles`, *since 2026-12-21* also
  on the adult's Home): OK closes the profile in use and opens the choice
  with focus on Kids, so one more OK gives the TV to the children, and
  Adult needs the PIN again. On the kids' Home it is always the last tile.
  On the adult's Home it is there only while the kids' profile is on, after
  the other tiles at first; it moves, hides and goes into folders like
  RustTV's other tiles (PANELS.md § 6). With the kids' profile off it goes,
  and when that is on again it comes back at the end. The TV's history
  doesn't record the kids' switch, so its lists name only the tile's
  moves (HISTORY.md § 1).
- **When it doesn't:** the profile stays, as on Google TV, on a return to
  Home from an app, on the Home key, while the screensaver runs (it is not
  standby) and however long an app was in front. The kids' profile also
  stays when the TV sleeps: it opens without the PIN anyway, and its daily
  time and hours still end it (§ 2a). If Android ends the launcher's
  process (memory), the next start shows the gate again.
- **An app opened over the choice is the kids'** (*owner decision
  2026-12-28*). While "Who is watching?" or the PIN wheel shows, an app can
  come to the front without RustTV: with its own key on the remote (YouTube,
  Netflix …), by voice or by Cast. RustTV then opens the kids' profile, and
  the app stays: its time counts. When the kids' time is up or an adult
  locked the profile, the TV goes back to Home, which says so (§ 2c). This
  needs the kids' profile on and the RustTV Pointer service
  (REMOTE.md § 5): Android tells RustTV the app in front only through it. The
  TV's own channels and inputs, its screensaver and apps without a tile don't
  count. RustTV doesn't check that the app is one of the kids' (§ 7).
- **Keys:** the gate takes every key that Android gives it. The phone remote can't pick a
  profile or type: phones get an empty view and their input is dropped,
  as on the review screen. Holding Back (the safe look) does nothing there
  and on the kids' Home.
- **The PIN wheel**, as on Google TV: the remote's number keys type, or
  the wheel does. The wheel is a disc like the remote's D-pad and shows
  one row of digits: Left, OK and Right type the row's left, middle and
  right digit; Up and Down change the row (1 2 3 / 4 5 6 / 7 8 9). On the
  7 8 9 row, 0 is at Down, so Down types 0. A list of all rows at the side
  outlines the wheel's row. No digit lights up when it is typed, and the
  focus doesn't move over the digits: a person who sees the screen sees
  only the row and the dots. A held key types once. "Forgot the PIN?" and
  "Reset from the computer", when they show, are above the list of rows:
  Up on the 1 2 3 row goes there. Back erases a digit; with nothing typed
  it goes back to the choice. The fourth digit submits. The window is
  `FLAG_SECURE` while a PIN, a code or the arrows show.

## 2. The kids' Home

The plain Home of the safe look (PANEL_STUDIO.md § 10.4), with other
tiles: the kids' apps by label, then "Change profile" (§ 1). No Settings,
folders, menus, moves, hidden apps page, top-right menu, banners or idle
screen. The clock is in the corner, as on the adult's Home and on the
choice. Apps hidden on the adult Home still show if they are chosen for
the kids; uninstalled ones don't. The safe look can't bring the adult
apps back while the kids' profile is in use. Phones see only these tiles
and pictures of these apps.

## 2a. Time in the kids' profile

*Owner decision 2026-12-08: a daily limit and allowed hours, different
for each day of the week; at the end "Time is up", and an adult can add
time with the PIN; RustTV's accessibility service enforces it over other
apps.*

- **Settings:** only on the settings page in a browser (§ 8), which has a
  row for each day and "Every day like Monday": the daily limit in minutes
  (0: no limit, up to 24 hours) and the allowed hours (any from–until; an
  "until" before the "from" runs past midnight). The day of the week comes
  from the TV's clock: the limit and hours of that day apply.
- **Until an adult sets the days** (*owner decision 2026-12-22*): 1 hour
  a day, from 8:00 to 20:00, on every day. This also applies after an
  update to a TV where no day had a limit or hours. "No limit, any time"
  on every day, saved on the page, stays (`kids_unlimited` in
  `profiles.toml`; a version before this one can't read a file with it).
- **What counts:** the time the kids' profile is in use with the screen
  on, in RustTV and in any app in front, on the TV's own clock. The day
  starts at local midnight; `kids-time.toml` in the launcher's files keeps
  today's time across restarts. *Since 2026-12-28* a day without a limit
  or hours counts, too, and the time that an adult added is in the sum.
  The settings page (§ 8) shows the sum and the time left at the top of
  the kids' page, and whether the kids' profile is in use now.
- **The end:** the time left is the daily limit's rest or the time to the
  end of the allowed hours, whichever is first, or the time to an adult's
  lock (§ 2b). At the end the session closes: the TV goes to Home, which
  says that the time is over (§ 2c). An adult can add time there with the
  PIN, or with a link in a letter: that much from now, past the limit and
  the hours, for today only.
- **The signs before the end** (*owner decision 2026-12-28*), in the top
  left corner over any app (`KidsSignView.kt`):

  | Time left | Sign |
  |---|---|
  | 5 minutes | a yellow lock with the time left, for 30 seconds |
  | 1 minute | a red lock with the time left, for 15 seconds |
  | 15 seconds | the seconds count down to the end |

  Each shows once. With less time from the start only the most urgent one
  shows. After an adult adds time they come again. They take no key and no
  click.
- **How the signs blink** (*owner decision 2026-12-29*) is set on the
  settings page (§ 8), for each sign: how many times, and in how many
  seconds, at most 30; the countdown at most 15, because no more are left.
  The blinks are even: 10 times in 20 seconds is 1 second on, 1 second off.
  0 times: it doesn't blink. A lock goes after its seconds; the countdown
  stays to the end. Until an adult sets them, the yellow lock blinks 30
  times in 30 seconds, the red one 15 times in 15, and the countdown doesn't
  blink. More than 3 times a second is refused: faster blinking can start a
  seizure (WCAG 2.3.1). It is `kids_signs` in `profiles.toml`, only when it
  isn't the default; a version before this one can't read a file with it.
- **Without the service** (it is off until the person turns it on, as
  for the phone's pointer, REMOTE.md § 5) there are no signs: on its own
  Home RustTV says the same as a short message. The end closes another app
  only when RustTV is the TV's default Home app; else the app keeps playing
  until the child comes back to Home. Settings and the settings page say
  that the service is off. To turn it on: the RustTV Remote tile, "Pointer
  in other apps".
- **If Android ends the launcher** during the kids' session, nobody counts.
  Android starts the service again by itself; 5 seconds later the service
  sees that the launcher doesn't run and goes to Home. That starts the
  launcher, and the gate shows.

## 2b. An adult's lock from the settings page

*Owner decision 2026-12-28: lock the kids' profile from anywhere at home, at
once or in 5 minutes.*

- **Where:** the settings page (§ 8), Kids' profile, "Lock now" and "Lock in
  5 min"; then "Unlock", or "Don't lock" before it starts. It needs the kids'
  profile on and the page's sign-in with the adult PIN.
- **Now:** an open kids' session closes at once, as at the end of its time.
  Home shows "The kids' profile is locked", with the same button and keys as
  in § 2c.
- **In 5 minutes:** the same signs as before the end of the time (§ 2a), from
  the yellow lock on. If less of the kids' own time is left, that ends first.
- **How long:** until "Unlock", or until 5:00 in the morning, so that a lock
  late in the evening holds past midnight. It also holds after a restart
  (`kids-time.toml`) and on a day without a limit.
- **More time:** with the adult PIN on the TV, or with a link in a letter, as
  at the end of the time (§ 2c). The lock then starts again after those
  minutes.
- The adult's profile doesn't change: the lock doesn't close it and doesn't
  turn the TV off.

## 2c. The time is over: "Ask for more"

*Owner decision 2026-12-28: a screen that says so, a button that asks an adult
by mail, and any other key opens the PIN. Mail, so that it works without
Telegram; a mail bot carries the letter to Telegram, too.*

- **The screen** shows at the end of the time (§ 2a), after a lock (§ 2b), and
  on OK on Kids or an app's key at "Who is watching?" while there is no time.
  It says "The time for today is over" or "The kids' profile is locked", and has
  one button, "Ask for more". When there is time again (a new day, the start of
  the allowed hours, "Unlock", an adult's minutes), "Who is watching?" replaces
  it.
- **OK** sends the letter. The line under the button says how it went. The next
  letter can go 5 minutes later.
- **Any other key** opens the PIN wheel, and a number key already types its
  digit. The wheel has two more rows there, "Kids: +15 min" and "Kids: +30
  min": the PIN then opens the kids' profile, not the adult's. Back with nothing
  typed returns to the screen. Volume, brightness and power keep working as
  ever. Without a PIN another key leads to "Who is watching?" with focus on
  Adult.
- **The key's app waits for the PIN.** A key that opens an app (YouTube,
  Netflix …) shows the app for a moment; RustTV returns, asks for the PIN and
  then opens the app. The last such key counts. This needs the RustTV Pointer
  service (REMOTE.md § 5): only there the keys that Android keeps for itself
  reach RustTV (`PointerService.kt`), and only while this screen shows. RustTV
  learns that a key was pressed, not which one, and Android still acts on it.
  What isn't an app with a tile, for example Android's Settings, stays in
  front.
- **The letter** goes from the mail account on the settings page (§ 8, Mail) to
  the address there. It has a plain and an HTML part with five links: 5, 15, 30
  minutes and 1 hour more, and "Refuse".
- **In Telegram** a mail bot shows the request as a message with buttons: the
  attachment `telegram.json` has its text and the rows of buttons, `{"text": …,
  "buttons": [[{"text": …, "url": …}, …], …]}`. Each link is also in a header,
  `X-Telegram-Button: <label> <address>`, for a mail bot that doesn't know the
  attachment. The buttons are links: they open the page below, and the message
  doesn't change.
- **A link** opens a page of RustTV Remote's listener,
  `https://<name>.lan:8485/more/<code>/<minutes>`, or
  `http://<name>.local:8484/…` while there is no certificate (§ 8). It works in
  the home network or over the VPN, without a sign-in. The page's script asks
  for the minutes with a POST, so a mail program or a messenger that only looks
  at the link changes nothing.
- **"Refuse"** (`/more/<code>/no`) adds nothing and ends the letter's other
  links. The line under "Ask for more" says "An adult said no at 18:05", and the
  kids can ask again 5 minutes later.
- **The code** is 128 random bits and is the only guard: whoever has the letter
  can add time. The letters of a day have the same code until a link is used.
  The first link that is used ends it, and so does the end of the day (a letter from the last hour
  before midnight works for an hour). The links can add only these minutes, and
  only while the kids' profile is on. At "Who is watching?" the TV says "An
  adult added 15 min", and OK on Kids continues.
- **The mail account** (`mail.json` in the launcher's private files): the server
  with its port, the user, the password and the address for the letters. TLS
  from the start on port 465, STARTTLS on any other; never without TLS, and
  the server's certificate must be from an authority that Android trusts, for
  the server's name (`Mail.kt`). The page takes the password only over HTTPS
  and never shows it. For another server, port or user it must be typed again,
  so that nobody can send it to a server of their own. "Send a test letter"
  shows the server's own words when it refuses.

## 3. The PIN and the lockout

- **Storage:** `profiles.toml` in the launcher's private files, next to
  `order.toml`: the kids' switch, their apps, limits and hours, and the PIN and
  recovery code as PBKDF2-HMAC-SHA256 hashes (20 000 rounds, 16-byte
  random salt). Never in History, so a history sync never carries them to
  the computer. The manifest already has `allowBackup="false"`. A file
  that can't be read is kept as `.bak` and the defaults apply (no
  profiles, no PIN), as for `order.toml`.
- **Why a 4-digit PIN is enough here:** anyone with the hash finds the PIN
  in seconds; the guard is that only the launcher can read its files (a
  release build isn't debuggable, so `run-as` fails), and the lockout.
- **Lockout:** after 5 wrong entries in a row (PIN, recovery code or the
  computer reset's arrows) the gate locks for 1 minute, then 2, 4, … up
  to 24 hours. It runs on TV uptime: a restart or a reboot doesn't end it
  (`pin-lockout.toml`, the history thread's clock: boot count and
  `elapsedRealtime`). A right entry clears it.

## 4. Settings

Two sections, shown only in the adult profile:

- **Kids' profile:** only the switch, on or off (*owner decision
  2026-12-22*). The apps, the limits and the hours are set on the settings
  page in a browser (§ 8), which needs the PIN; a note gives its address,
  or says how to turn it on. With the kids' profile on and no PIN, a note
  says a child can open the adult profile too.
- **PIN and sign-in:** PIN protection on (choose a PIN twice, then the
  recovery code shows once) or off (the current PIN first); Change the PIN
  (the current PIN first; the recovery code stays); New recovery code (the
  current PIN first); Leave the adult profile. (Older versions also had
  "Ask for the profile"; its key in `profiles.toml` is read and dropped.)

## 5. A forgotten PIN

- **Recovery code:** 12 random digits, shown once when the PIN is first
  set, after a recovery and on "New recovery code". Under the PIN wheel,
  "Forgot the PIN?" takes it; the adult profile opens and asks for a new
  PIN, and a new code shows.
- **From the computer:** `rusttv launcher pin-reset` sends one door
  message (`kind = "pin_reset"`, counted in the door's hourly cap). For 15
  minutes of uptime in this boot the PIN wheel then offers "Reset from the
  computer": four random arrows show, and pressing them opens the adult
  profile and asks for a new PIN. The computer proves it is paired with
  adb; the arrows on a `FLAG_SECURE` screen prove someone sees the TV
  (SECURITY.md, "Approval on the TV"). The request works once.
- **Last resort:** clearing the launcher's data in Android Settings (it
  also loses the tile order and local History).

## 6. Acceptance criteria

| Criterion | Where |
|---|---|
| The kids' profile can be turned on and off | Settings → Kids' profile; `settings.rs` test `the_kids_and_pin_sections_follow_the_profiles` |
| The TV only turns it on or off; the rest is on the settings page | `ui.rs` `settings_on_the_tv_only_switch_the_kids_profile` |
| 1 hour a day, 8:00–20:00, until an adult sets the days | `profile.rs` `an_hour_a_day_from_8_to_20_until_the_days_are_set`, `no_limit_on_any_day_stays_when_an_adult_sets_it` |
| With it on, the choice of Adult or Kids shows | `profile.rs` `kids_open_without_the_pin_and_the_adult_needs_it`; `ui.rs` `the_gate_guards_home_and_the_kids_see_only_their_apps` |
| The adult profile needs the PIN when it is on | same tests |
| Kids open without the adult PIN | same tests |
| With the kids' profile off, the PIN still guards the adult profile | `profile.rs` `the_pin_alone_asks_for_it_without_a_profile_choice` |
| An app opened over the choice opens the kids' profile, with its time; not the TV's inputs, its screensaver or without the kids' profile | `profile.rs` `an_app_over_the_gate_opens_the_kids_profile`; `ui.rs` `an_app_opened_over_the_profile_choice_is_the_kids`, `only_an_app_over_the_profile_choice_opens_the_kids_profile` |
| When the time is over a screen says so; OK asks for more, any other key opens the PIN wheel | `profile.rs` `when_the_time_is_up_ok_asks_and_any_other_key_wants_the_pin` |
| With no time left an app gives way to Home, and opens after the PIN | `ui.rs` `once_the_kids_time_is_up_an_app_waits_for_the_pin` |
| "Ask for more" sends a letter with links for 5, 15, 30 and 60 minutes and "Refuse", one in 5 minutes; Telegram gets them as buttons | `ui.rs` `the_kids_ask_for_more_time_by_letter`; `ask.rs` `the_letter_has_its_links_in_all_parts_and_in_the_heads` |
| "Refuse" adds nothing, ends the other links and shows on the TV | `ui.rs` `the_kids_ask_for_more_time_by_letter`; `ask.rs` `the_code_lasts_a_day_and_works_once` |
| A link adds time once, that day, only from its own page | `ask.rs` `the_code_lasts_a_day_and_works_once`; `profile.rs` `a_grant_from_another_place_offers_the_kids_profile_again`; `server.rs` `a_link_of_the_letter_adds_time_only_from_its_page` |
| An adult adds 15 or 30 minutes on the TV with the PIN | `profile.rs` `when_the_time_is_up_the_adult_pin_adds_more` |
| The mail password stays with its server and user, and needs HTTPS | `ask.rs` `the_password_stays_with_its_server_and_user`; `settings.rs` `the_mail_account_is_checked` |
| The remote's YouTube key at the choice opens SmartTube for the kids | `ui.rs` `the_youtube_key_at_the_profile_choice_opens_smarttube_for_the_kids` |
| A yellow lock 5 minutes before the end, a red one a minute before, a countdown from 15 seconds, then Home | `profile.rs` `the_kids_time_warns_three_times_before_the_end_then_shuts`; `ui.rs` `the_kids_time_warns_over_the_app_and_ends_at_the_profile_choice` |
| Each sign blinks as an adult set it, at most 30 seconds and 3 times a second | `settings.rs` `requests_are_checked`; `profile.rs` `the_signs_blink_as_an_adult_sets_them`; `ui.rs` `the_kids_time_warns_over_the_app_and_ends_at_the_profile_choice` |
| Each day's time counts, also without a limit | `profile.rs` `each_day_of_the_week_has_its_own_limit` |
| The settings page locks the kids' profile now or in 5 minutes, until 5:00 or "Unlock" | `profile.rs` `an_adult_locks_the_kids_profile_now_or_in_5_minutes`, `a_lock_holds_until_the_morning`; `ui.rs` `the_settings_page_locks_the_kids_profile` |
| Kids → Adult needs the PIN | `profile.rs` `kids_open_without_the_pin_and_the_adult_needs_it` |
| Adult → the choice from a tile on Home, only while the kids' profile is on | `model.rs` `the_adult_home_has_change_profile_while_the_kids_profile_is_on`; `ui.rs` `the_adult_home_opens_the_profile_choice_while_the_kids_profile_is_on` |
| A return to Home from an app keeps the profile; the TV sleeping closes the adult one, not the kids' | `profile.rs` `only_the_tv_sleeping_closes_the_adult_profile`, `the_kids_profile_stays_when_the_tv_sleeps`; `ui.rs` `the_gate_guards_home_and_the_kids_see_only_their_apps` |
| The rules hold after a restart of the TV | `profile.rs` `the_lockout_survives_a_restart_and_runs_only_with_the_tv_on`, `the_settings_and_hashes_survive_a_restart` |
| The screen doesn't show which digit is typed (the PIN wheel) | `profile.rs` `the_wheel_types_the_rows_digits_and_up_and_down_change_the_row`, `on_the_7_8_9_row_down_types_0`; `ui.rs` `the_gate_guards_home_and_the_kids_see_only_their_apps` |
| Kodi opens in the kids' profile from the kids' Home and in the adult's from the adult's; one request for each change | `kodi.rs` `the_kids_profile_is_loaded_once_without_a_code`, `the_adults_profile_needs_its_code`; `ui.rs` `kodi_opens_in_the_profile_of_the_session` |
| Kids don't stay in a Kodi that isn't in their profile; the adult gets a message | `ui.rs` `a_kodi_in_a_wrong_profile_gives_way_to_home_for_the_kids_only` |
| Kodi's lock code goes only to Kodi, and over the network only with TLS | `kodi.rs` `another_app_on_the_port_never_gets_the_code`; `settings.rs` `kodis_profiles_are_checked_and_the_code_is_a_secret` |
| `/kids` says whether the kids' profile is in use | `tests/server.rs` `tells_the_home_whether_the_kids_profile_is_in_use` |

Checked on an Android TV emulator (2026-12-28) with the real service and a
stand-in for the launcher: the signs, the remote's app key, the way back to
Home after the launcher ended, the watch on the other keys (§ 2c), and letters
to a test server over TLS and STARTTLS, also with a wrong password, a wrong or
unknown certificate, no STARTTLS and a refused address.

Not yet tested on a TV: the changes of 2026-12-28 (§§ 1, 2a–2c), Kodi's
profiles (§ 9) and `/kids` (§ 10), the
remote's number keys reaching Slint as
`"0"`–`"9"` on the Philips, the PIN wheel with the remote's D-pad, and
`ACTION_SCREEN_OFF` on standby (and none for the screensaver), and the
whole flow on a release APK.

## 7. Research: apps started outside RustTV

*Read-only research, 2026-12-07; nothing here is measured on a device yet
(CLAUDE.md: no compatibility claim without a recorded test).*

The gate only guards RustTV's own Home. A child can start apps without
it:

1. **Remote keys** that open an app directly (Netflix, YouTube, Prime
   Video on many Philips remotes) and the TV's own menus (Sources, the
   Philips TV menu with its app list).
2. **Voice:** Google Assistant ("open YouTube") and the system search.
3. **Android Settings → Apps → an app → Open**, and Settings itself
   (clearing RustTV's data, turning services off).
4. **Casting:** Google Cast from a phone starts the app's receiver.
5. **Links between apps:** an allowed app opening a browser or the store.
6. **The Play Store** installs new apps.
7. **adb**, for anyone who has the computer.

Options, strongest first:

| Option | Covers | Cost | Fit for RustTV |
|---|---|---|---|
| A. Google TV's own kids profile | its own home screen with the allowed apps, exit with the parent's PIN, screen time; Google's help says nothing about 1–4 | the stock launcher must be Home, so it does not work with the Home takeover | rejected: this fork exists because that profile does not fit; do not recommend it |
| B. Device owner app (`DevicePolicyManager`: suspended packages, lock task, user restrictions) | 1–7 | `dpm set-device-owner` works only with no accounts on the device: a factory reset; RustTV becomes a device policy controller | too intrusive for "rootless, safe, reversible" |
| C. Accessibility watchdog: when the kids' profile is in use and an app outside their list (or Settings, the store) comes to the front, go Home and show the gate | 1–6 after a short flash | the person turns the service on once; RustTV already has one narrow service (`PointerService`, REMOTE.md § 5) | **recommended next step**: a separate, opt-in check in the same service, with an allowlist for the keyboard and system UI |
| D. `pm suspend` / `pm disable-user` of adult apps on every switch | 1–6 | needs the adb shell for every switch | not practical |
| E. Usage stats polling plus an overlay | 1–6, late | two special grants from adb, battery cost | weaker than C |

Two narrow forms of C are there already: YouTube gives way to SmartTube in
the kids' profile (§ 11), and an app that opens over "Who is watching?" is the
kids' (§ 1), so their time ends it. In the kids' session a remote's key still
opens an app that isn't in their list.

Open questions for C, to measure on the Philips before building it: how
fast `TYPE_WINDOW_STATE_CHANGED` reaches the service after a remote's app
key; whether `GLOBAL_ACTION_HOME` returns to RustTV with the stock
launcher disabled; which system packages need the allowlist (keyboard,
volume and input overlays, Cast receivers); whether a child can turn the
service off while Settings is blocked (the watchdog also blocks Settings
in the kids' profile).

## 8. The TV's name, HTTPS and settings in a browser

*Fork branch `profiles-pin`, 2026-12-07. Upstream decided "a fixed IP, no
mDNS" for RustTV Remote (REMOTE.md decision 6); this fork adds a name
for the settings page, which is opt-in.*

- **Settings → Network** on the TV: the name on the network (default
  `rusttv`; `a`–`z`, `0`–`9` and `-`), "Settings in a browser" (on only
  with an adult PIN; turning the PIN off turns it off), the page's
  address and the HTTPS certificate's state.
- **mDNS:** while the settings page is on, the launcher answers A queries
  for `<name>.local` with its IPv4 address (`rusttv_remote::mdns`; port
  5353 shared with the system's own responder through address and port
  reuse; on Android a Wi-Fi multicast lock). It announces the name twice
  at start and says goodbye when it stops. No conflict probing: two TVs
  must not share a name. Not measured on the Philips yet.
- **Always up:** while the settings page is on, the listener runs with
  or without paired phones. If it can't start (its port is taken), it
  tries again every 15 seconds.
- **The page:** `/settings` on RustTV Remote's listener
  (`http://<name>.local:8484/settings`, `https://<name>.lan:8485/settings`).
  Sign-in with the adult PIN, with the TV's own lockout (§ 3); a session
  cookie (`HttpOnly`, `SameSite=Strict`, `Secure` over HTTPS) ends after
  15 minutes without a request. Every request must come from the page
  itself: same `Origin`, the `X-RustTV: settings` header, JSON, at most
  24 KiB. Its pages: **Kids' profile** (on or off, today's time: § 2a, the
  lock: § 2b, the apps, each
  day's limit and hours, the signs before the end: § 2a, SmartTube in place
  of YouTube: § 11; one Save, but the lock acts at once), **Mail** (the account for the TV's letters, a test
  letter: § 2c), **Network and HTTPS** (the name, the certificate), **Background** (Home's colour or photo, for the adult and for
  the kids: WALLPAPER.md), **Kodi** (only on a TV with Kodi: § 9), **Air alarm**
  (ALARM.md), **Dashboard** (only on a TV with the dashboard app:
  DASHBOARD.md), **YouTube (Local)** (only on a TV with it: LOCALTUBE_TV.md),
  **Apps** and a page for each app that an adult allowed there (APPS.md) and **Screensaver** (the TV's choice of screensaver, SCREENSAVER.md § 4a,
  and the idle time before it, § 4b; the photo screensaver's settings,
  § 3; Home Assistant's token only over HTTPS). PIN changes stay on the TV.
- **HTTPS from the home certificate authority**, as other devices on the
  network get theirs: on the page, "Make key and request (CSR)" makes an
  ECDSA P-256 key (kept in the launcher's private files) and downloads
  `<name>.lan.csr`; the authority signs it (`lan-ca.sh sign`); "Install
  certificate" checks that it is for that key and not expired, keeps it
  and serves it from the next connection on. A browser that asks by name
  gets this certificate; a connection by address keeps the TV's own
  authority's (§ 2 of REMOTE.md), so paired phones are unchanged.
- **Over plain HTTP** the page warns that the PIN crosses the network as
  plain text; install the certificate and use the https address.
- **While the TV is off** the same page can be on the NAS (NAS_PAGE.md): the
  TV sends a service there its settings and takes the changes made there when
  it is on again. The TV's address opens that page by itself, with a service
  worker.

## 9. Kodi's own profiles

*Owner decisions 2026-12-08: RustTV changes Kodi's profile itself; the
master profile has a lock code that RustTV keeps; the kids' profile in Kodi
has its own sources and library; if RustTV can't confirm the kids' profile,
it goes back to Home and says why.*

Kodi has profiles with their own sources, library and settings. When Kodi
opens from RustTV's Home, RustTV brings it to the profile of the session
through Kodi's JSON-RPC on the same TV (`kodi.rs`).

- **Settings:** on the settings page (§ 8), "Kodi", only when Kodi is
  installed: on or off, the names of the two profiles, and the lock code of
  the adult's profile. They are in `kodi.toml` in the launcher's private
  files; off deletes the file, and the code with it. The TV takes the code
  only over HTTPS and never shows it again.
- **What happens:** RustTV opens Kodi as before. On a worker thread it
  waits for Kodi's answer (30 seconds at most, for a cold start), checks
  that the peer calls itself Kodi, and reads the current profile and window.
  If Kodi is already in the right profile, that is all. Else it stops what
  plays, sends `Profiles.LoadProfile` once, and waits until Kodi says that
  the profile is loaded (20 seconds at most).
- **Kids:** any failure (no answer, no such profile, a refusal, no
  confirmation) goes back to Home, and Home says why. This needs the
  RustTV Pointer service, or RustTV as the TV's default Home app: Android
  lets only that app start itself from the background.
- **Adult:** a failure is only a message, over Kodi with the service on,
  else on the next return to Home.
- **The gap:** Kodi starts in the profile that it had last, or comes back
  as it was. After an adult, a child sees the adult's Kodi for a moment
  before the change. In Kodi, Settings → Profiles, "Automatic login on
  startup" with the kids' profile closes the gap for a new start of Kodi.
  Keep "Show login screen on startup" off: with it Kodi asks for the master
  lock code (from Kodi 21's source, not tested on the TV). A Kodi that still
  runs shows its last screen.
- **Kodi started without RustTV** (§ 7) keeps the profile that it had last.

What to set in Kodi:

1. A lock for the master profile (Settings → Interface → Master lock →
   "Master lock code and settings"): else a child changes the profile in
   Kodi's own menu. **Not** "Ask for master lock code on startup": Kodi
   then waits for the code before it answers anybody.
2. A profile for the kids, without a lock, with its own media sources. In
   that profile, lock the settings, the file manager and the add-on manager.
3. In both profiles, Settings → Services → Control: "Allow remote control
   from applications on this system" (on by default) and "… on other
   systems" (off by default, so off in a new profile). Without the second
   one Kodi doesn't answer on the Philips TA5 (below). It opens Kodi's
   JSON-RPC to the home network without a password.

Facts about Kodi, from its source and from tests with the real Kodi 21.2
in a container (2026-12-22, `a_real_kodi_changes_its_profile` with
`RUSTTV_KODI`), not on the TV:

- `LoadProfile` for a profile that is already loaded stops Kodi's network
  services and doesn't start them again. So RustTV always looks first,
  asks once, and never in two threads.
- A change restarts the network services with the new profile's settings:
  the connection drops, and the next answer comes about a second later.
- `LoadProfile` doesn't stop a video or music from the profile before.
- On the login screen Kodi says that the master profile is current; the
  window (10029) tells the difference.
- With remote control from other systems off, Kodi listens on the addresses
  of `localhost`. On Android that is `127.0.0.1` only, and on the Philips
  TA5 another app (`org.droidtv.control4UcService`) holds
  `127.0.0.1:9090`: Kodi logs "Failed to create serversocket(s)" and
  answers nobody. With it on, Kodi listens on `[::]:9090`, and RustTV uses
  `[::1]:9090`. Tested in the container with Android's hosts file, after
  the owner's TV showed "Kodi didn't answer" in the kids' profile.

## 10. The kids' profile for the home's automations

`GET /kids` on RustTV Remote's listener (`http://<name>.lan:8484/kids`, also
over HTTPS) answers `{"kids":true}` while the kids' profile is in use, else
`{"kids":false}`. It needs no sign-in and changes nothing. The owner's use:
a phone call pauses what plays on the TV, but not for the kids. The listener
runs while the settings page is on or a phone is paired; without an answer
an automation should do what it did before.

## 11. SmartTube in place of YouTube

*Fork branch `profiles-pin`, 2026-12-22. Not measured on the Philips yet.*

A switch on the settings page (Kids' profile → YouTube), off until an adult
turns it on. While it is on and the kids' session is open:

- **The YouTube tile** on the kids' Home opens SmartTube.
- **The remote's YouTube key.** Android tells no app what this key does,
  and its code differs between remotes. So RustTV learns it: when YouTube
  comes to the front within 10 seconds after a key that isn't an ordinary
  one (arrows, OK, digits, volume …) and no other key came in between, that
  key is the YouTube key. From the next press the pointer's service takes
  the key and opens SmartTube itself: YouTube doesn't start. It learns only
  while SmartTube is on for the kids' session, and only one key. Turning the
  switch off forgets the key, for a new remote or a wrong guess. Whether the
  Philips passes this key to accessibility services isn't tested; if it
  doesn't, the next point still works.
- **YouTube opened without RustTV** (that key's first press, voice, Cast)
  comes to the front for a moment. The pointer's accessibility service
  (REMOTE.md § 5) tells the launcher which app is in front; the launcher
  then goes Home and opens SmartTube from there, so Back in SmartTube leads
  to Home and not to YouTube. This needs the RustTV Pointer service; without
  it only the tile changes, and the page says so.
- The adult's session and YouTube Kids (another app) don't change. The
  kids' time counts as before.
- **While "Who is watching?" is open** (*since 2026-12-28*) the same key
  opens the kids' profile, and SmartTube in it (§ 1). The service asks the
  launcher, which opens both, so YouTube doesn't start. When the kids' time
  is up or an adult locked their profile, nothing opens: the screen offers
  more time. If the launcher doesn't run, YouTube opens as before.
- Without SmartTube on the TV, YouTube stays and the page says so. RustTV
  doesn't install SmartTube. The first of these builds that is installed
  opens: `lan.localtube.tv` (LocalTube TV, the owner's own build of
  SmartTube), `org.smarttube.stable`, `org.smarttube.beta`,
  `app.smarttube.fdroid`, and the older `com.teamsmart.videomanager.tv` and
  `com.liskovsoft.smarttubetv.beta` (names from SmartTube's build file). A
  build installed or removed during the kids' session counts from the next
  return to Home, also for the remote's YouTube key.
- SmartTube opens on its own start screen: what was searched for or cast to
  YouTube is not passed on.
- LocalTube TV also learns that the kids' session is open and shows only the
  profiles that an adult chose for the kids; without one it doesn't open
  (LOCALTUBE_TV.md § 3).
