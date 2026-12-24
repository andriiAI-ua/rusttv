# Apps with settings on RustTV's page

*Fork branch `profiles-pin`, 2026-12-24. Checked in an Android emulator with
an example app; no test on a TV is recorded yet.*

An app of the owner, with a key and a repository of its own, can have its
settings on RustTV's settings page. It brings a form in its APK. The launcher
reads the form, shows it as a tab, checks and keeps the values, and gives
them to the app. A new app, or a new field in one, needs no new launcher.

LocalTube TV (LOCALTUBE_TV.md) and the dashboard (DASHBOARD.md) have tabs of
their own that are older than this.

## Owner decision (2026-12-24)

New apps for the TV put their settings among RustTV's, and the launcher isn't
installed again for each of them.

## 1. Permission

The launcher can't know the keys of apps that don't exist yet, so an adult
decides. The **Apps** tab lists each app that has a form and an entry on Home,
with its package and the start of its certificate's SHA-256. **Allow** makes
the app's tab. Until then the page has only these three texts: the launcher
doesn't read the form.

The launcher remembers the certificate and compares it on every request. An
app with this package and another certificate gets nothing; the Apps tab asks
again, and the old values and secrets go when an adult allows it. An app
signed by several keys isn't in the list. An app that was removed and
installed again, with the same key, keeps its settings.

## 2. The form

The manifest names it:

```xml
<meta-data android:name="ai.rusttv.settings" android:resource="@raw/rusttv_settings" />
```

The tab has the app's own name, `android:label`. The form:

```json
{
  "version": 1,
  "sections": [
    {
      "title": { "uk": "Камери", "en": "Cameras" },
      "hint": { "uk": "Програма показує камери з сервера в домашній мережі.", "en": "The app shows the cameras of a server in the home network." },
      "fields": [
        { "key": "server", "type": "url", "title": { "uk": "Адреса сервера", "en": "Server address" } },
        { "key": "token", "type": "secret", "title": { "uk": "Токен", "en": "Token" } },
        { "key": "camera", "type": "choice", "options_from": "cameras", "title": { "uk": "Перша камера", "en": "First camera" } },
        { "key": "rotate", "type": "switch", "default": true, "title": { "uk": "Перемикати камери самостійно", "en": "Change the camera automatically" } },
        { "key": "rotate_s", "type": "number", "min": 5, "max": 300, "step": 5, "default": 20, "if": { "key": "rotate", "is": true }, "title": { "uk": "Секунд на камеру", "en": "Seconds for each camera" } }
      ]
    },
    {
      "title": { "uk": "Дитячий режим", "en": "Kids' mode" },
      "fields": [
        { "key": "kids_cameras", "type": "choices", "options_from": "cameras", "default": [], "title": { "uk": "Камери для дітей", "en": "Cameras for the kids" } }
      ]
    }
  ]
}
```

| `type` | Value | More |
|---|---|---|
| `switch` | `true`, `false` | |
| `number` | a whole number | `min` and `max` are needed; `step`, counted from `min` |
| `choice` | a text | `options` or `options_from` |
| `choices` | a list of texts | `options` or `options_from` |
| `text` | one line | `max` characters, at most 500 |
| `lines` | a list of texts | `max` lines, at most 100, each at most 500 characters |
| `time` | `"07:30"` | |
| `url` | a text | `https://`, or `http://` for a name in `.lan` |
| `secret` | a text of at most 500 characters | never goes back to the page; the page sends it only over HTTPS |

- `options` is `[{"value":"a","title":{"uk":"…","en":"…"}}]`;
  `options_from` is the name of a list in the app's report (§ 3).
- `if`: the field shows only while an **earlier** field has this value. A
  field that doesn't show keeps its value.
- `default` is what the page shows while nothing is saved. The launcher keeps
  and sends only what differs from it, so the app reads the defaults from its
  own form.
- A `title` or a `hint` is one text or a text for each language. It is plain
  text, never HTML.
- Limits: the form 32 KiB, 10 sections, 60 fields, a key
  `[a-z][a-z0-9_]{0,31}`, a title of 80 characters, a hint of 300, 100
  options in the form, 500 in a list from the report, all the values of one app
  20 KiB.

A `version` above 1, or a `type` that isn't in the table, belongs to a newer
RustTV: the page says so in place of the field, its value stays, and the other
fields work. Any other error in a form shows on that app's tab alone.

A secret here isn't tied to an address, as Home Assistant's token is
(SCREENSAVER.md): whoever changes the address in the form makes the app send
the secret there. Only an adult with the PIN can.

## 3. The exchange

The app talks to `SettingsProvider` at
`content://ai.rusttv.launcher.settings/app/<its package>`. Android tells the
launcher who asks, and another app's address is refused.

- `query`: one row. `settings` is a JSON object with the saved values and the
  secrets, or null; `kids` is 1 while the kids' session is in use. An app
  finds a column by its name: later there may be more.
- `call("app.report", <JSON>)`, at most 64 KiB, is what the app says to the
  page: `{"options":{"cameras":[{"value":"yard","title":"Yard"}]},"status":"1
  camera"}`. `status` is one line of at most 200 characters above the form.
- A change notice on this address: the values, the session or the permission
  changed, and the app asks again.
- `SecurityException`: no adult allowed this app yet. It works on with the
  last values it read, or with its defaults.

## 4. In the launcher

`app_settings.rs` and `AppSettings.kt` share a directory `apps` in the
launcher's files directory:

- `<package>.json`:
  `{"certificate":"<sha256>","values":{…},"secrets":{…}}`. The file is there:
  the app is allowed.
- `<package>-report.json`: the app's last report.

The page's requests (`settings.rs` in `rusttv-remote`):

- `{"op":"app_access","package":"…","certificate":"…","allow":true}`:
  `certificate` is the one that the page showed. With another app under this
  package by now the answer is `app_changed`. `false` deletes both files.
- `{"op":"app","package":"…","values":{…},"secrets":{…}}`: all the values,
  and only new secrets; `null` deletes one. The launcher checks them with the
  form that it reads from the APK at that moment, never with what the page
  says. `bad_value` names the field, and nothing is saved.
