# LocalTube TV

*Fork branch `profiles-pin`, 2026-12-23. Checked in an Android emulator; no
test on a TV is recorded yet.*

LocalTube TV (`lan.localtube.tv`) is the owner's own build of SmartTube, an
app for YouTube, in a repository of its own. On the TV and on the settings
page its name is **YouTube (Local)** (owner decision 2026-12-28); LocalTube TV
is the name of the project. Its settings that an adult
changes from a phone or a computer are on RustTV's settings page, next to
the TV's. This document describes them and the exchange between the two
apps.

## Owner decisions (2026-12-23)

1. The remote settings are where RustTV's are, as the dashboard's
   (DASHBOARD.md), not on a server.
2. Each profile of LocalTube TV has rules of its own: the language of the
   videos, violence and content for adults, and some ordinary settings.
3. The kids' session of RustTV switches LocalTube TV to the kids' profile.
4. The adult's and the kids' session each show the profiles that an adult
   ticked for them on the settings page. The app works without an account
   only until the first account is signed in, an adult's or the kids'.

## 1. Profiles

A profile is a YouTube account that is signed in to LocalTube TV. Until the
first one the app works without an account, and that is a profile too
(`none`), for both sessions; with an account on the TV it is gone. The app makes the id of an account: the first
16 hexadecimal digits of a SHA-256 of what YouTube says about the account.
The launcher never gets an account's token, and gets an e-mail address only
to tell apart two accounts with one name.

A profile without rules is as SmartTube is.

## 2. Rules

The page's **YouTube (Local)** tab shows only while the app is installed.

| Rule | What the app does |
|---|---|
| `hide_russian` | hides videos in Russian: by the title, the channel, the original title and, when a video opens, its sound track |
| `hide_dubbed` (on by default) | hides also Russian videos that have a sound track in another language |
| `hide_unknown` | leaves only videos that are surely Ukrainian |
| `family` | `moderate` or `strict`: YouTube's own family filter |
| `words` | hides titles with a word that begins so |
| `blocked`, `allowed` | channels, `@handle` or a `UC…` id; the filters of language and words let an allowed channel through |
| `only_allowed` | shows only the allowed channels, and puts them in the menu |
| `hide_shorts`, `hidden_sections` | hides Shorts, sections of the menu |
| `search`, `autoplay`, `sponsorblock`, `max_height`, `speed` | an ordinary setting; without a value it is as on the TV. `speed` is in percent |

The app decides on the TV. No server learns what anyone watches.

The filters find most of what they look for, not all: a title with no
language in it (a name, music) shows until the video opens, and YouTube's
family filter is only as good as YouTube's. For a small child
`only_allowed` is the one sure rule.

## 3. The adult's and the kids' session

The page has two checkboxes for each account: whether the adult's session
shows it, and whether the kids' does. A new account is the adult's until an
adult changes that.

The kids' session lasts from the choice of the kids' profile on RustTV's
Home, or from an app opened over "Who is watching?" (PROFILES.md § 1), until
an adult signs in there. "Who is watching?" on
the screen, sleep and a restart don't end it. When the session changes,
LocalTube TV closes the open video and search and selects the profile that
the other session had the last time, or the first one it may show.

In the kids' session the app hides its settings and the sign-in. With two or
more kids' profiles its account button stays and changes between them.

- **No profile for the kids**, but an account on the TV: the app doesn't
  open in the kids' session and says why. It never falls back to an adult's
  profile.
- **No profile for the adult**: the adult's session shows all of them, so an
  adult can always open the app and add an account.

LocalTube TV opens for the kids in place of YouTube with the switch of
PROFILES.md § 11.

## 4. The exchange

The launcher keeps three files in its files directory (`localtube.rs`):

- `localtube.json`: the settings,
  `{"modes":{"<id>":"kids"},"profiles":{"<id>":{…}}}`. A mode is `adult`
  (also without an entry), `kids`, `both` or `hidden`. A file from before
  the modes has `"kids":"<id>"` in their place; both sides read it as that
  one profile for the kids and the others for the adult;
- `localtube-kids`: there while the kids' session is in use;
- `localtube-profiles.json`: the app's last report, at most 64 KiB:

  ```json
  {"version":2,"app":"33.02-lt3",
   "profiles":[{"id":"0123456789abcdef","name":"Діти","selected":true}],
   "channels":{"@name":{"id":"UC…","name":"Name"},"@other":null}}
  ```

  `null`: YouTube has no such channel. Version 1 doesn't know the modes: the
  page then asks for an update of the app.

The app talks to the launcher's `SettingsProvider` at
`content://ai.rusttv.launcher.settings/localtube`:

- `query`: one row, `settings` (the first file, or null) and `kids` (0, 1);
- `call("localtube.profiles", <report>)`: keeps the report;
- a change notice on this address: the settings or the session changed, and
  the app reads them again.

The page's request is `{"op":"localtube","modes":{…},"profiles":{…}}`
(`settings.rs` in `rusttv-remote`, with every limit). The two sides have a
test with one text: `localtube_tvs_rules_are_checked_and_keep_their_names`
there and `RemoteSettingsTest` in the app.

**Who may ask.** LocalTube TV has a signing key of its own, so the provider
compares the caller's package and its certificate with the one compiled into
`LocalTube.kt`. A build signed with the launcher's key passes too, for
tests. This address never gives the dashboard's row, which holds secrets,
and the dashboard's address refuses LocalTube TV.

Without RustTV, or with an older one, LocalTube TV keeps the last settings
it read; without any it works as SmartTube does.
