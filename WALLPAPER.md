# Home's background

*Fork branch `profiles-pin`, 2026-12-25. Checked with unit tests and pictures
of Home from the desktop build; no test on a TV is recorded yet.*

## Owner decision (2026-12-25)

Home's background can change in the settings: colours and photos. No video:
it costs the TV's GPU and memory all the time that Home is on the screen.

## 1. What an adult can choose

On the settings page in a browser (PROFILES.md § 8), tab **Background**. Each
change goes to the TV at once.

| Kind | What Home shows |
|---|---|
| `glow` (default) | the glow of the focused app's main colour, as before |
| `colour` | one of 10 ready colours and gradients (`COLOURS` in `rusttv-remote/src/settings.rs`); `black` is pure black, for an OLED panel |
| `photo` | a photo that covers the screen |

A photo has these settings:

| Setting | Values |
|---|---|
| `source` | `ambient` (the Chromecast Ambient photos), `lists` (all photo lists of the Screensaver page), or the address of one list |
| `hours` | another photo after 1, 3, 6, 12 or 24 hours; 0: only with the button "Another photo now" |
| `dim` | `light`, `medium` (default), `strong` |
| `blur` | on or off |

The kids' Home has the adult's background until an adult gives it its own.

The own photo lists are on the Screensaver page (SCREENSAVER.md § 3, § 5): the
background has no list of its own.

## 2. Readable text

White titles and grey captions lie on the background without a plate, so it
must stay dark:

- Each ready colour gives white text a contrast of at least 7 and the grey
  captions at least 4.5 (WCAG AA); a test checks each one.
- A photo becomes darker only as much as it needs: its brightest 5 percent
  come down to a fixed luminance, and the whole photo by the same factor. A
  night photo stays as it is. On `strong` the captions also have 4.5 on a
  white photo, on `medium` 3, on `light` 2 (the titles 4.5).

## 3. The photo

`Wallpaper.kt` picks a photo from the source (not the last one again),
downloads and decodes it with the screensaver's code (`DreamPhotos`), cuts it
to 1920 x 1080 around its middle and writes the pixels to
`wallpaper-adult.rgb` or `wallpaper-kids.rgb` (6 MB each) in the launcher's
private files. `wallpaper.rs` reads that file on a thread, blurs and dims it.
So another dimming or blur needs no network, and the photo is there at once
after a restart.

The launcher looks once a minute, while Home is on the screen, whether a new
photo is due. Without a network, or when the list has no photo that decodes,
the last photo stays and the launcher asks again after 10 minutes; before the
first photo, the glow shows. Another source removes the old photo.

## 4. What it costs

With a colour or a photo Home draws one opaque full-screen layer in place of
the glow's (up to 6 with the cross-fade). A photo takes about 8 MB of the
GPU's memory while Home is on the screen, a blurred one 0.5 MB. No
measurement on a TV is recorded yet.
