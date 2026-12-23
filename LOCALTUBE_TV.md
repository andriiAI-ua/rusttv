# LocalTube TV

*Fork branch `profiles-pin`, 2026-12-23. Checked in an Android emulator; not
tested on a TV yet.*

LocalTube TV (`lan.localtube.tv`) is the owner's own build of SmartTube, an
app for YouTube, in a repository of its own. Its settings that an adult
changes from a phone or a computer are on RustTV's settings page, next to
the TV's. This document describes them and the exchange between the two
apps.

## Owner decisions (2026-12-23)

1. The remote settings are where RustTV's are, as the dashboard's
   (DASHBOARD.md), not on a server.
2. Each profile of LocalTube TV has rules of its own: the language of the
   videos, violence and content for adults, and some ordinary settings.
3. The kids' session of RustTV switches LocalTube TV to the kids' profile.

## 1. Profiles

A profile is a YouTube account that is signed in to LocalTube TV, or the app
without an account (`none`). The app makes the id of an account: the first
16 hexadecimal digits of a SHA-256 of what YouTube says about the account.
The launcher never gets an account's token, and gets an e-mail address only
to tell apart two accounts with one name.

A profile without rules is as SmartTube is.

## 2. Rules

The page's **LocalTube TV** tab shows only while the app is installed.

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

## 3. The kids' session

The page names one profile for the kids. From the choice of the kids'
profile on RustTV's Home (PROFILES.md § 1) until an adult signs in there,
LocalTube TV shows that profile and hides its settings and the change of
account. Then the profile before it comes back. "Who is watching?" on the
screen, sleep and a restart don't end the kids' session.

LocalTube TV opens for the kids in place of YouTube with the switch of
PROFILES.md § 11.

## 4. The exchange

The launcher keeps three files in its files directory (`localtube.rs`):

- `localtube.json`: the settings, `{"kids":"<id>","profiles":{"<id>":{…}}}`;
- `localtube-kids`: there while the kids' session is in use;
- `localtube-profiles.json`: the app's last report, at most 64 KiB:

  ```json
  {"version":1,"app":"33.02-lt2",
   "profiles":[{"id":"0123456789abcdef","name":"Діти","selected":true}],
   "channels":{"@name":{"id":"UC…","name":"Name"},"@other":null}}
  ```

  `null`: YouTube has no such channel.

The app talks to the launcher's `SettingsProvider` at
`content://ai.rusttv.launcher.settings/localtube`:

- `query`: one row, `settings` (the first file, or null) and `kids` (0, 1);
- `call("localtube.profiles", <report>)`: keeps the report;
- a change notice on this address: the settings or the session changed, and
  the app reads them again.

The page's request is `{"op":"localtube","kids":…,"profiles":{…}}`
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
