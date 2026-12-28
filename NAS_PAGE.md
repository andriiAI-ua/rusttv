# The settings page on the NAS

*Fork branch `profiles-pin`, 2026-12-28. Checked on a computer: the real
listener and launcher with a fake platform, the real service and a browser.
No test on a TV is recorded yet.*

## Owner decisions (2026-12-28)

- A TV that is off doesn't answer, so its settings address opens nothing. A
  service worker of the settings page then opens the page on the NAS.
- An adult can change settings there, not only read them. The TV takes the
  changes when it is on again.
- The page on the NAS asks for the same adult PIN. The NAS therefore keeps the
  PIN's hash (§ 5).

The service is not a part of this repository. It is a small program on the
owner's NAS. It doesn't know what the settings mean: this document is all that
it needs.

## 1. The link

The service starts it, while the TV is on and an adult signs in on the page on
the NAS. It uses the API of the settings page (PROFILES.md § 8), over HTTPS:

1. `{"op":"login","pin":"…"}`: the TV checks the PIN, with its own lockout.
2. `{"op":"nas","url":"https://nas.example.lan:8487","token":"…","ca":"…"}`. `url` is
   `https://` and a host, without a path. `token` is 64 lower-case hexadecimal
   digits. `ca` is the certificate (PEM, at most 8 KiB) of the authority that
   signed the service's certificate.
3. `{"op":"logout"}`.

The launcher keeps the three values in `nas.toml` in its private files. Each
sign-in on the NAS while the TV is on does this again, so a TV that lost the
link gets it back.

**Network and HTTPS** on the TV's page shows the address, the time of the last
exchange and its error. "Disconnect" (`nas_off`) removes `nas.toml`, and the
TV asks the service with `POST <url>/tv/forget` to delete everything it has.

## 2. The exchange

The TV asks, the service answers: `POST <url>/tv/exchange` with
`Authorization: Bearer <token>`.

```json
{ "v": 1,
  "state": { },
  "later": ["kids", "screensaver", "…"],
  "pin": { "salt": "…", "hash": "…", "rounds": 20000 },
  "page": { "sha256": "…", "html": "" },
  "results": [{ "id": "…", "error": null }] }
```

- `state`: what the TV's page gets from `{"op":"state"}`. It has no secrets.
- `later`: the requests that the service may keep (§ 3).
- `page`: the settings page itself. `html` is empty until the service asks.
- `results`: how the changes of the last answer ended; `error` is a code of
  the settings page.

The answer is `{"v":1,"changes":[{"id":"…","request":{"op":"…"}}],"page":false}`.
The TV makes the changes in their order and sends the results with the new
state at once. `"page":true`: the TV sends the exchange again with the page.
One reason gives at most 6 requests.

The TV starts an exchange:

- after the link and after each change on its settings page;
- when its screen goes off;
- when the service rings: `{"op":"nas_ring","token":"…"}`, over HTTPS only and
  without a session. The token says who asks. The answer carries nothing.

The service rings after it gets a change, every 20 seconds while a change
waits, and else every 5 minutes. The TV therefore needs no timer of its own.

A lost answer does no harm: the TV sends the results again until the service
has them, and doesn't make a change with a known `id` twice.

## 3. What can change while the TV is off

`LATER` in `rusttv-remote/src/settings.rs`: `kids`, `screensaver`, `city`,
`wallpaper`, `localtube`, `app`, `dream` and `dream_after`. These requests
carry whole settings, so a later one replaces an earlier one.

Each change goes through the checks of a request from the TV's own page
(`Request::parse`, `Request::can_wait`, then the launcher). The TV refuses a
change that doesn't fit any more, and the page on the NAS shows why.

Only on the TV's own page: every password, token and code, the certificate,
the network name, the lock that acts now, the tests, mail, Kodi, the air
alarm, the dashboard's Home Assistant and the permission of an app.

The page on the NAS is the TV's own page. The service fills
`<meta name="rusttv-copy" content="">` with `yes`, and the page then:

- hides what is only for a TV that is on (`data-tv`);
- shows what waits, with "Cancel", and what the TV refused;
- shows the settings as they are after the TV takes the changes
  (`applyLater` in `settings.js`: one part for each `op` of `LATER`).

## 4. The service worker

`/settings-worker.js` on the TV. The page registers it over HTTPS, with the
address on the NAS in `?nas=`, and removes it when there is no link. It looks
only at opening the page: when the TV doesn't answer in 3 seconds, or refuses
the connection, the browser goes to the page on the NAS. It keeps no answer.

- It works in a browser that opened the TV's page after the link, by the same
  address, and that trusts the home certificate authority.
- The page on the NAS never goes to the TV by itself: it shows a link while
  the TV is on. The two pages can't send a browser back and forth.

## 5. Security

- Both connections are HTTPS, and both sides trust only the home certificate
  authority. The launcher trusts it for this address only; it isn't added to
  Android's certificates.
- The PIN's hash leaves the TV (salted PBKDF2-HMAC-SHA256, 20 000 rounds). A
  PIN has 10 000 values: who can read the service's files can find it. The
  owner accepted this on 2026-12-28. The service has the same lockout as the
  TV, and only its own user can read its files.
- The token and the hash never appear in a log (`Debug` hides them). No
  password or token of the settings goes to the NAS, in either direction.
- A service that is not honest can do what an adult can do on the page with
  the requests of § 3, and no more.
