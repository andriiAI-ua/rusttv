// RustTV settings in a browser (PROFILES.md § 8): sign in with the adult
// PIN, the kids' profile, the TV's name, its HTTPS certificate, Home's
// background (WALLPAPER.md), the photo
// screensaver (SCREENSAVER.md § 3), the air alarm (ALARM.md), the
// dashboard app (DASHBOARD.md), LocalTube TV (LOCALTUBE_TV.md) and the apps
// that bring a form (APPS.md). Every request goes to POST
// /settings/api with the X-RustTV header; the TV checks the session cookie.
(function () {
  "use strict";

  var TEXTS = {
    en: {
      signin: "Sign in", signin_hint: "Enter the adult PIN of this TV.", signin_button: "Sign in",
      kids_tab: "Kids' profile", network_tab: "Network and HTTPS", logout: "Sign out",
      kids_title: "Kids' profile", kids_on: "The kids' profile is on",
      apps_hint: "Apps shown in the kids' profile:", save: "Save", saved: "Saved.",
      time_title: "Time",
      days_hint: "For each day: the limit in minutes (0: no limit) and, when ticked, the allowed hours. Until you change them, every day has 1 hour, from 8:00 to 20:00.",
      days: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
      today_mark: "today", limit: "limit, min", hours_on: "only during these hours",
      hours_from: "from", hours_until: "until",
      copy_monday: "Every day like Monday", copied: "Copied. Press Save to keep it.",
      signs_title: "Signs before the end",
      signs_hint: "How many times each sign blinks, and in how many seconds: 10 times in 20 seconds is once every 2 seconds. 0 times: it doesn't blink. A lock goes after its seconds; the countdown stays to the end.",
      signs: ["5 minutes: yellow lock", "1 minute: red lock", "15 seconds: countdown"],
      sign_times: "times", sign_seconds: "s",
      sign_bad: "Check “{name}”: 1 to {seconds} seconds, and at most 3 times a second. Faster blinking can harm people with photosensitive epilepsy.",
      today_title: "Today", today: "Watched in the kids' profile today: {}", h: "h", min: "min",
      today_left: "Left: {}.", today_none: "No limit and no hours today.", today_over: "The time for today is up.",
      today_locked: "The kids' profile is locked. It opens again at 5:00 in the morning, or with the button below.",
      today_lock_soon: "The kids' profile locks in {}.", kids_now: "The kids' profile is in use on the TV now.",
      lock_now: "Lock now", lock_soon: "Lock in 5 min", unlock: "Unlock", lock_cancel: "Don't lock",
      lock_hint: "The TV closes the app in front and says that the profile is locked. With 5 minutes it warns first: a yellow lock, a red lock for the last minute, a countdown for the last 15 seconds. On the TV an adult can add time with the PIN. The adult profile stays as it is.",
      mail_tab: "Mail", mail_title: "Mail server",
      mail_hint: "The TV sends its letters through this server. When the kids' time is up, the TV shows \"Ask for more\". The letter has buttons that add 5, 15, 30 or 60 minutes, and one that refuses. One of them works, once, that day, in the home network or over the VPN.",
      mail_to: "Send to", mail_server: "Server for outgoing mail", mail_port: "Port", mail_user: "User", mail_password: "Password",
      mail_kept: "The TV has the password. Leave the field empty to keep it.",
      mail_new: "Enter the password: the TV has none for this server and user.",
      mail_https: "Enter the password only over https: open this page by its https address.",
      mail_test: "Send a test letter", mail_off: "Turn off", mail_off_ask: "Turn letters off? The TV deletes the account and its password.",
      mail_off_done: "Letters are off.", mail_sending: "Sending…", mail_sent: "The server took the letter. Check the mailbox.",
      mail_bad: "Check the addresses, the server (a name without https://) and the port (465, or 587 with STARTTLS).",
      no_mail: "Save a mail account first.", no_password: "Enter the password: the TV has none for this server and user.",
      mail_busy: "A letter is on its way already.", mail_failed: "The TV couldn't start the letter.",
      mail_connect: "The TV can't reach the mail server: {}", mail_tls: "No secure connection to the mail server: {}",
      mail_login: "The mail server refused the user or the password: {}", mail_refused: "The mail server refused the letter: {}",
      locked_done: "Locked.", lock_soon_done: "The kids' profile locks in 5 minutes.", unlocked_done: "Unlocked.",
      kids_off: "Turn the kids' profile on and save first.",
      service_off: "The RustTV Pointer accessibility service is off on the TV: the locks and the countdown don't show over other apps, and an app opened with a key of the remote on \"Who is watching?\" isn't stopped. Turn it on on the TV: the RustTV Remote tile on Home, Pointer in other apps.",
      youtube_title: "YouTube",
      smarttube: "Open SmartTube in place of YouTube in the kids' profile",
      smarttube_hint: "Also when YouTube is opened with its key on the remote or by voice: YouTube shows for a moment, then SmartTube opens. For the adult nothing changes.",
      smarttube_key: "RustTV knows the YouTube key of this remote: SmartTube opens at once, without YouTube. If the key does something else, turn this switch off and on again: RustTV then learns the key anew.",
      smarttube_no_key: "RustTV doesn't know the YouTube key of this remote yet. It learns the key at its first press in the kids' profile; from the second press SmartTube opens at once, without YouTube.",
      smarttube_none: "SmartTube isn't installed on the TV.",
      smarttube_service: "The RustTV Pointer accessibility service is off on the TV: SmartTube opens only from the YouTube tile in RustTV, and the key on the remote still opens YouTube. Turn it on on the TV: the RustTV Remote tile on Home, Pointer in other apps.",
      apps_title: "Apps",
      bad_time: "Check {}: the limit is 0 to 1440 minutes, and the hours can't start and end at the same time.",
      bad_request: "The TV refused these values.",
      network_title: "Name on the network", name: "Name",
      https_title: "HTTPS", https_none: "No certificate from your home certificate authority yet.",
      https_until: "Certificate installed, valid until {}.", https_pending: "A key and request are waiting for their certificate.",
      https_step1: "1. Make a key and a certificate signing request (CSR), and have it signed by your home certificate authority (for example: lan-ca.sh sign <file>).",
      https_step2: "2. Choose the signed certificate (.crt) and install it.",
      csr: "Make key and request (CSR)", install: "Install certificate", installed: "Certificate installed. Open the page over HTTPS:",
      insecure: "This page isn't on HTTPS: the PIN crosses the network as plain text. Install a certificate, then use the https address.",
      addresses: "Addresses: {}",
      wrong: "Wrong PIN. Tries left: {}.", locked: "Too many wrong tries. Try again in {} min.",
      no_pin: "Set an adult PIN on the TV first (Settings, PIN and sign-in).",
      login: "Signed out. Sign in again.", busy: "The TV didn't answer. Try again.",
      other_key: "This certificate is for another key. Sign the last request.", expired: "This certificate has expired.",
      not_certificate: "Not a certificate.", no_request: "Make a key and request first.", bad_name: "Use a-z, 0-9 and -.",
      wallpaper_tab: "Background", wp_title: "Home's background",
      wp_hint: "Each change here shows on the TV at once.",
      wp_kids_title: "In the kids' profile", wp_kids_own: "Another background in the kids' profile",
      wp_kind: "Background", wp_glow: "Glow in the colour of the chosen app", wp_colour: "Colour", wp_photo: "Photo",
      wp_colours: { black: "Black", navy: "Navy", graphite: "Graphite", blue: "Blue", ocean: "Ocean",
        forest: "Forest", violet: "Violet", wine: "Wine", sunset: "Sunset", coffee: "Coffee" },
      wp_source: "Photos from", wp_ambient: "Chromecast Ambient", wp_lists: "All your lists",
      wp_no_lists: "Your own photos: add a list on the Screensaver page.",
      wp_hours: "Another photo", wp_never: "Only with the button", wp_hour: "Every hour",
      wp_every: "Every {} hours", wp_day: "Once a day",
      wp_dim: "Dimming", wp_light: "Light", wp_medium: "Medium", wp_strong: "Strong: the text is the clearest",
      wp_blur: "Blur the photo", wp_next: "Another photo now",
      wp_busy: "The TV is getting a photo…", wp_failed: "No photo came. The TV tries again in 10 minutes while Home is on the screen.",
      wp_taken: "This photo is from {}.",
      no_lists: "There are no photo lists: add one on the Screensaver page.",
      no_photos: "This background has no photos.",
      screensaver_tab: "Screensaver", ss_title: "Photo screensaver",
      ss_hint: "Changes here apply the next time the screensaver starts.",
      ss_tv_title: "The TV's screensaver",
      ss_tv_ours: "Now: RustTV's photo screensaver.", ss_tv_default: "Now: the TV's default screensaver.",
      ss_tv_other: "Now: {}.", ss_tv_unknown: "The TV doesn't let RustTV read which screensaver is chosen.",
      ss_tv_on: "Use RustTV's screensaver", ss_tv_back: "Put the previous screensaver back",
      ss_tv_disabled: "The screensaver is off in the TV's settings: when idle, the TV turns the screen off instead. RustTV doesn't change that.",
      ss_tv_grant: "RustTV may not choose the screensaver yet. Android gives that permission only over adb: run this once on the computer with rusttv, and type allow when it asks.",
      ss_tv_done: "Done.",
      ss_after: "Start the screensaver after this long without a key",
      ss_after_hint: "It applies at once, to any screensaver. A Philips OLED TV shows its own moving logo after 2 to 5 minutes: a screensaver that starts earlier should keep the logo away.",
      ss_after_min: "{} min", ss_after_sec: "{} s", ss_after_never: "Never",
      no_grant: "RustTV has no permission to change the TV's settings.",
      dream_unreadable: "The TV doesn't let RustTV read its screensaver.",
      dream_unknown: "RustTV couldn't put the current screensaver back later, so it changed nothing.",
      dream_failed: "The TV didn't take the change.",
      ss_animation: "Animation", ss_fade: "Fade", ss_pan_zoom: "Fade, then a slow pan and zoom",
      ss_interval: "Each photo, seconds", ss_clock: "Clock", ss_date: "Date",
      ss_photos: "Photos", ss_ambient: "Chromecast Ambient photos",
      ss_lists: "Your photo lists, one address a line (at most 8). Plain http only for names under .lan.",
      ss_weather_title: "Weather", ss_weather: "Take the weather from", ss_weather_none: "No weather",
      city: "City", city_auto: "By the TV's internet address", city_hint: "The TV asks meteo.gov.ua for this city every 3 hours. The city is the same for the screensaver and the dashboard.",
      city_unknown: "RustTV can't tell the city by the internet address: choose it here.",
      alarm_tab: "Air alarm", alarm_title: "Air alarm",
      alarm_hint: "For the red rocket on the screen and for the dashboard.",
      alarm_from: "Take the alarm from", alarm_none: "Nowhere: no alarm", alarm_direct: "Directly from Ukraine Alarm, with my key",
      alarm_gotify_hint: "The TV reads the messages that your alarm service sends to Gotify. The region is the one of that service.",
      alarm_url: "Gotify address", alarm_token: "Client token",
      alarm_direct_hint: "Only for the dashboard: the rocket needs Gotify. The service allows one request a minute for a key, so this key must not be in use anywhere else, also not in your alarm service.",
      alarm_key: "API key", alarm_region: "Region",
      alarm_kept: "The TV has it. Leave the field empty to keep it.",
      alarm_token_new: "Gotify makes the token: Clients, Create a client. A token of an application (Apps) doesn't fit: it can't read messages.",
      alarm_token_again: "The TV's token is for another address: enter the token again.",
      alarm_key_new: "The TV has no key yet.",
      alarm_https: "Enter it only over https: open this page by its https address.",
      alarm_need: "Enter the token or the key.",
      alarm_state_none: "Gotify now: no alarm ({}).", alarm_state_yellow: "Gotify now: yellow alarm ({}).",
      alarm_state_red: "Gotify now: red alarm ({}).",
      alarm_state_empty: "Gotify answers, but it has no message about an alarm yet.",
      alarm_state_refused: "Gotify doesn't accept the token. It must be a client's token, not an application's.",
      alarm_state_silent: "Gotify doesn't answer the TV. Check the address: the TV must reach it by this name.",
      alarm_state_wait: "RustTV hasn't asked Gotify yet.",
      rocket_title: "Red rocket",
      rocket_hint: "When Gotify brings a red alarm, a red rocket blinks for 30 seconds in the top right corner, over any app.",
      rocket_test: "Show the rocket now", rocket_shown: "The rocket is on the TV now.",
      pointer_off: "The RustTV Pointer accessibility service is off on the TV: it draws the rocket and asks Gotify. Turn it on on the TV: the RustTV Remote tile on Home, Pointer in other apps.",
      dashboard_tab: "Dashboard", dashboard_title: "Dashboard",
      dashboard_hint: "The Dashboard app: weather, air alarm and power on one screen. Changes apply within a minute.",
      db_on: "Also show values from Home Assistant",
      db_queue: "Label over the outage schedule, such as the queue (optional; Svitlo.live gives its own)",
      db_entities: "Sensors: leave a field empty if there is none. Several, with commas: the first one with a fresh value counts.",
      db_temperature: "Outside temperature", db_humidity: "Outside humidity", db_air_quality: "Air quality index",
      db_voltage: "Input voltage", db_ups: "UPS status (OL, OB)", db_grid: "Power from the grid (on, off)",
      db_power_off: "Next power-off time", db_power_on: "Next power-on time",
      db_too_many: "At most 4 sensors in a field.",
      ss_ha_url: "Home Assistant address", ss_token: "Long-lived access token",
      ss_token_kept: "The TV has a token for this address. Leave the field empty to keep it.",
      ss_token_new: "Make one in Home Assistant: your profile, Security, Long-lived access tokens.",
      ss_token_again: "The TV's token is for another address: enter the token again.",
      ss_token_https: "Enter the token only over https: open this page by its https address.",
      ss_entity: "Weather entity (weather.*)", ss_temperature: "Temperature sensor (optional)",
      ss_bad_interval: "Each photo: 5 to 600 seconds.", ss_too_many: "At most 8 photo lists.",
      ss_bad_url: "Check the address {}: http:// or https://, no spaces; plain http only for names under .lan.",
      ss_bad_entity: "Check the entity {}: like weather.home or sensor.outside_temperature.",
      ss_bad_token: "A token has no spaces.",
      no_token: "Enter the token: the TV has none for this address.",
      https_only: "The TV takes tokens and codes only over https.",
      lt_title: "YouTube (Local)",
      lt_hint: "Rules for each profile of the app “YouTube (Local)”. A profile is a YouTube account that is signed in there. Changes apply at once if the app is open, else when it opens.",
      lt_first: "Open “YouTube (Local)” on the TV (33.02-lt3 or newer): it sends the list of its profiles here.",
      lt_old: "This version doesn't know which profiles to show in each mode: update “YouTube (Local)” to 33.02-lt3 or newer.",
      lt_app: "YouTube (Local) {} on the TV.",
      lt_modes: "Which profiles to show",
      lt_modes_hint: "The adult's mode is when an adult is signed in on the TV, the kids' mode is when the kids' profile is open. A new account is only in the adult's mode at first.",
      lt_adult: "Adult's mode", lt_kids: "Kids' mode",
      lt_modes_none: "No account is signed in to “YouTube (Local)”, so both modes work without an account. With the first account, the work without an account ends.",
      lt_no_adult: "No profile is chosen for the adult's mode: it shows all of them.",
      lt_no_kids: "No profile is chosen for the kids' mode: “YouTube (Local)” doesn't open in it.",
      lt_kids_hint: "In the kids' mode “YouTube (Local)” hides its settings and the sign-in. With several kids' profiles, the button at the top changes between them.",
      lt_kids_off: "The kids' profile of the TV is off now: turn it on in the Kids' profile tab.",
      lt_profile: "Rules of the profile", lt_none: "Without an account", lt_now: "{} (in use)",
      lt_language: "Language",
      lt_russian: "Hide videos in Russian",
      lt_dubbed: "Also Russian videos with a sound track in another language",
      lt_unknown: "Leave only videos that are surely Ukrainian (hides English, music and others too)",
      lt_language_hint: "The app tells the language by the title, the channel and the sound track. When the lists can't show it, the video closes as soon as its sound track is known.",
      lt_family_title: "Violence and content for adults",
      lt_family: "YouTube's family filter",
      lt_family_off: "Off", lt_family_moderate: "Moderate", lt_family_strict: "Strict",
      lt_family_hint: "YouTube's own filter. It finds most of such videos, but not all; it also hides comments.",
      lt_words: "Blocked words in titles, one on a line",
      lt_words_hint: "The beginning of a word is enough: “zomb” also blocks “zombies”.",
      lt_blocked: "Blocked channels, one on a line",
      lt_allowed_title: "Allowed channels",
      lt_allowed: "Allowed channels, one on a line",
      lt_channels_hint: "A channel's @name or its address on YouTube. The filters of language and words let an allowed channel through.",
      lt_only: "Show only the allowed channels",
      lt_only_hint: "For small children: the menu has these channels in place of YouTube's own sections.",
      lt_usual: "Other settings", lt_usual_hint: "“As on the TV” leaves what is set in “YouTube (Local)” itself.",
      lt_shorts: "Hide Shorts everywhere",
      lt_search: "Search", lt_autoplay: "Next video by itself", lt_sponsorblock: "Skip sponsors' parts (SponsorBlock)",
      lt_height: "Best quality", lt_speed: "Playback speed",
      lt_as_tv: "As on the TV", lt_on: "On", lt_off: "Off",
      lt_sections: "Sections in the menu:",
      lt_s_home: "Home", lt_s_shorts: "Shorts", lt_s_trending: "Trending", lt_s_kids: "Kids", lt_s_sports: "Sports",
      lt_s_live: "Live", lt_s_gaming: "Gaming", lt_s_news: "News", lt_s_music: "Music", lt_s_channels: "Channels",
      lt_s_subscriptions: "Subscriptions", lt_s_history: "History", lt_s_playlists: "Playlists",
      lt_s_my_videos: "My videos", lt_s_notifications: "Notifications",
      lt_found: "{key}: {name}", lt_missing: "{}: YouTube has no such channel.",
      lt_waiting: "{}: “YouTube (Local)” hasn't looked for it yet. It does when it is open.",
      lt_bad_channel: "Check the channel {}: like @name or https://www.youtube.com/@name.",
      lt_too_many: "At most 100 lines in a list, 60 characters in a word.",
      lt_no_allowed: "Add allowed channels first: without them this profile shows no videos.",
      lt_too_long: "The rules are too long: shorten the lists.",
      programs_tab: "Apps", programs_title: "Apps with settings",
      programs_hint: "Apps on this TV that bring settings for this page. After you allow one, its tab appears here, and the app can read its own settings and whether the kids' profile is open. It can't read anything else.",
      programs_none: "There is no such app on the TV.",
      program_none: "Not allowed yet. Allow it only if you installed it yourself.",
      program_other: "This app is signed with another key than the one that you allowed. Allow it only if you replaced it yourself: the old settings and passwords are deleted then.",
      program_allowed: "Allowed.", program_key: "Signing key: {}…",
      program_allow: "Allow", program_forget: "Take the permission back",
      program_done: "Allowed. The settings are in the tab “{}”.",
      program_forget_ask: "Take the permission back and delete the settings of “{}”?",
      program_forgotten: "The app has no permission now, and its settings are deleted.",
      app_changed: "The app on the TV has changed. Reload this page and check the tab “Apps”.",
      app_form_bad: "The form of this app has an error, so its settings can't be shown. The app itself needs a correction: {}",
      app_newer: "This app is for a newer RustTV. Update RustTV to see all of its settings.",
      app_unknown: "{}: update RustTV to change this.",
      app_no_list: "The app hasn't sent its list yet: open it on the TV, then reload this page.",
      app_gone: "{} (not in the list now)", app_not_set: "Not set",
      app_bad: "Check “{}”.", app_bad_number: "“{title}”: a whole number from {min} to {max}.",
      app_bad_step: "“{title}”: from {min} to {max}, in steps of {step}.",
      app_bad_lines: "“{title}”: at most {max} lines.",
      app_erase: "Delete the one on the TV", app_too_long: "The settings of this app are too long: shorten them.",
      kodi_title: "Kodi's profiles",
      kodi_hint: "Kodi has profiles of its own. When Kodi opens from the kids' Home, RustTV loads the kids' profile in Kodi; from the adult's Home, the adult's. If Kodi can't be brought to the kids' profile, the TV goes back to Home and says why.",
      kodi_on: "Change Kodi's profile with RustTV's",
      kodi_kids: "Kids' profile in Kodi", kodi_adult: "Adult's profile in Kodi",
      kodi_code: "Lock code of the adult's profile in Kodi",
      kodi_code_kept: "The TV has a code. Leave the field empty to keep it.",
      kodi_code_none: "No code yet. Without a lock in Kodi, children can change the profile in Kodi themselves.",
      kodi_code_https: "Enter the code only over https: open this page by its https address.",
      kodi_need: "In Kodi: the names are the same as here, the kids' profile has no lock, and in both profiles Settings, Services, Control allows remote control from applications on this system and on other systems. A new profile has the second one off, and then Kodi may not answer RustTV.",
      kodi_bad_names: "Enter both names; they must be different.",
      // The page's copy on the NAS (NAS_PAGE.md): the section on the TV.
      nas_title: "The page on the NAS",
      nas_hint: "The same settings while the TV is off: the TV sends the NAS a copy after each change. This address then opens the page on the NAS by itself, in a browser that opened it here before.",
      nas_none: "Not connected. While this TV is on, open the settings page on the NAS and sign in there with the adult PIN.",
      nas_linked: "Connected: {}", nas_at: "Last sent: {}",
      nas_off: "Disconnect", nas_off_ask: "Disconnect? The NAS deletes its copy and the changes that wait there.", nas_off_done: "Disconnected.",
      nas_unknown: "The NAS doesn't know this TV any more. Open the page on the NAS and sign in there again.",
      nas_tls: "The certificate of the NAS isn't from the home certificate authority.",
      nas_connect: "The NAS doesn't answer. The TV sends the copy when the NAS asks for it.",
      nas_answer: "The NAS gave an answer that the TV doesn't understand.",
      // And on the NAS. A text "on_nas_x" stands there in place of "x".
      on_nas_signin_hint: "This is the TV's settings page on the NAS: it works also while the TV is off. Enter the adult PIN of the TV.",
      on_nas_saved: "Saved on the NAS. What still waits for the TV is at the top of this page.",
      on_nas_ss_tv_done: "Saved on the NAS. What still waits for the TV is at the top of this page.",
      on_nas_busy: "The NAS didn't answer. Try again.",
      copy_off: "The TV is off. These are its settings as of {}. It takes your changes when it is on again.",
      copy_on: "The TV is on and takes your changes at once. All its settings are on its own page:",
      copy_lost: "The TV is on, but it doesn't know this page any more. Sign out and sign in here again.",
      copy_waiting: "Waiting for the TV", copy_drop: "Cancel",
      copy_refused: "The TV didn't take these changes", copy_seen: "Clear this list",
      copy_dream_back: "The TV will put its former screensaver back.",
      copy_secret: "Secrets can be entered only on the TV's own page, while the TV is on.",
      copy_token: "The TV has no token for this address. Enter both on the TV's own page, while the TV is on.",
      copy_value: "The app doesn't take one of these values.",
      tv_only: "This can be changed only on the TV's own page, while the TV is on.",
      nas_full: "Too many changes wait for the TV already.",
      never_linked: "The NAS has no copy any more. Reload this page.",
      nas_no_copy: "The PIN is right, but the TV couldn't send its settings to the NAS.",
      nas_old_tv: "RustTV on the TV is too old for the page on the NAS.",
      tv_certificate: "The TV's certificate isn't from the home certificate authority, or it has expired.",
      error: "Couldn't do it ({})."
    },
    uk: {
      signin: "Вхід", signin_hint: "Введіть PIN дорослого цього телевізора.", signin_button: "Увійти",
      kids_tab: "Дитячий профіль", network_tab: "Мережа й HTTPS", logout: "Вийти",
      kids_title: "Дитячий профіль", kids_on: "Дитячий профіль увімкнено",
      apps_hint: "Додатки в дитячому профілі:", save: "Зберегти", saved: "Збережено.",
      time_title: "Час",
      days_hint: "Для кожного дня: ліміт у хвилинах (0 — без ліміту) і, якщо позначено, дозволені години. Поки ви нічого не змінили, кожного дня діє 1 година, з 8:00 до 20:00.",
      days: ["Понеділок", "Вівторок", "Середа", "Четвер", "П’ятниця", "Субота", "Неділя"],
      today_mark: "сьогодні", limit: "ліміт, хв", hours_on: "лише в ці години",
      hours_from: "з", hours_until: "до",
      copy_monday: "Усім дням — як у понеділок", copied: "Скопійовано. Натисніть «Зберегти», щоб зберегти.",
      signs_title: "Сигнали перед кінцем часу",
      signs_hint: "Скільки разів блимає кожен сигнал і за скільки секунд: 10 разів за 20 секунд — це раз на 2 секунди. 0 разів — не блимає. Замочок зникає, коли мине його час; відлік лишається до кінця.",
      signs: ["За 5 хвилин: жовтий замочок", "За 1 хвилину: червоний замочок", "За 15 секунд: відлік"],
      sign_times: "разів", sign_seconds: "с",
      sign_bad: "Перевірте «{name}»: від 1 до {seconds} секунд і не більше 3 разів на секунду. Частіше блимання небезпечне для людей із фоточутливою епілепсією.",
      today_title: "Сьогодні", today: "Сьогодні в дитячому профілі: {}", h: "год", min: "хв",
      today_left: "Залишилось: {}.", today_none: "Сьогодні ні ліміту, ні годин.", today_over: "Час на сьогодні вичерпано.",
      today_locked: "Дитячий профіль заблоковано. Він відкриється о 5:00 ранку або кнопкою нижче.",
      today_lock_soon: "Дитячий профіль заблокується через {}.", kids_now: "Зараз на телевізорі відкрито дитячий профіль.",
      lock_now: "Заблокувати зараз", lock_soon: "Заблокувати через 5 хв", unlock: "Розблокувати", lock_cancel: "Не блокувати",
      mail_tab: "Пошта", mail_title: "Поштовий сервер",
      mail_hint: "Через цей сервер телевізор надсилає листи. Коли час дітей закінчиться, на телевізорі буде кнопка «Попросити ще». У листі — кнопки, які додають 5, 15, 30 або 60 хвилин, і кнопка «Відмовити». Спрацьовує одна з них, один раз, того самого дня, у домашній мережі або через VPN.",
      mail_to: "Кому надсилати", mail_server: "Сервер вихідної пошти", mail_port: "Порт", mail_user: "Користувач", mail_password: "Пароль",
      mail_kept: "Пароль на телевізорі є. Щоб його не міняти, залиште поле порожнім.",
      mail_new: "Введіть пароль: для цього сервера й користувача телевізор його не має.",
      mail_https: "Пароль вводьте лише через https: відкрийте цю сторінку за адресою https.",
      mail_test: "Надіслати пробний лист", mail_off: "Вимкнути", mail_off_ask: "Вимкнути листи? Телевізор видалить обліковий запис і пароль.",
      mail_off_done: "Листи вимкнено.", mail_sending: "Надсилаю…", mail_sent: "Сервер прийняв лист. Перевірте скриньку.",
      mail_bad: "Перевірте адреси, сервер (назва без https://) і порт (465, або 587 зі STARTTLS).",
      no_mail: "Спершу збережіть обліковий запис пошти.", no_password: "Введіть пароль: для цього сервера й користувача телевізор його не має.",
      mail_busy: "Один лист уже надсилається.", mail_failed: "Телевізор не зміг почати надсилання.",
      mail_connect: "Телевізор не може з'єднатися з поштовим сервером: {}", mail_tls: "Немає захищеного з'єднання з поштовим сервером: {}",
      mail_login: "Поштовий сервер не прийняв користувача або пароль: {}", mail_refused: "Поштовий сервер не прийняв лист: {}",
      lock_hint: "Телевізор закриє програму й напише, що профіль заблоковано. Якщо через 5 хвилин, то спершу попередить: жовтий замочок, на останній хвилині — червоний, на останніх 15 секундах — зворотний відлік. На самому телевізорі дорослий може додати час PIN-кодом. Дорослого профілю блокування не стосується.",
      locked_done: "Заблоковано.", lock_soon_done: "Дитячий профіль заблокується через 5 хвилин.", unlocked_done: "Розблоковано.",
      kids_off: "Спершу увімкніть дитячий профіль і збережіть.",
      service_off: "Служба спеціальних можливостей RustTV Pointer на телевізорі вимкнена: замочків і відліку поверх інших програм не буде, а програму, яку відкрили кнопкою пульта на екрані «Хто дивиться?», ніщо не зупинить. Увімкніть її на телевізорі: плитка RustTV Remote на Home, «Вказівник в інших застосунках».",
      youtube_title: "YouTube",
      smarttube: "У дитячому профілі замість YouTube відкривати SmartTube",
      smarttube_hint: "Також коли YouTube відкривають кнопкою на пульті чи голосом: на мить з’явиться YouTube, потім відкриється SmartTube. Для дорослого нічого не змінюється.",
      smarttube_key: "RustTV знає кнопку YouTube цього пульта: SmartTube відкривається одразу, без YouTube. Якщо кнопка робить щось інше, вимкніть і знову ввімкніть цей перемикач: RustTV вивчить кнопку заново.",
      smarttube_no_key: "RustTV ще не знає кнопки YouTube цього пульта. Він вивчить її після першого натискання в дитячому профілі; з другого натискання SmartTube відкриватиметься одразу, без YouTube.",
      smarttube_none: "SmartTube на телевізорі не встановлено.",
      smarttube_service: "Служба спеціальних можливостей RustTV Pointer на телевізорі вимкнена: SmartTube відкриється лише з плитки YouTube в RustTV, а кнопка на пульті й далі відкриватиме YouTube. Увімкніть її на телевізорі: плитка RustTV Remote на Home, «Вказівник в інших застосунках».",
      apps_title: "Додатки",
      bad_time: "Перевірте день «{}»: ліміт від 0 до 1440 хвилин, а години не можуть починатися й закінчуватися однаково.",
      bad_request: "Телевізор не прийняв ці значення.",
      network_title: "Ім'я в мережі", name: "Ім'я",
      https_title: "HTTPS", https_none: "Сертифіката від домашнього центру сертифікації ще немає.",
      https_until: "Сертифікат встановлено, дійсний до {}.", https_pending: "Ключ і запит чекають на сертифікат.",
      https_step1: "1. Створіть ключ і запит на сертифікат (CSR) і підпишіть його в домашньому центрі сертифікації (наприклад: lan-ca.sh sign <файл>).",
      https_step2: "2. Виберіть підписаний сертифікат (.crt) і встановіть його.",
      csr: "Створити ключ і запит (CSR)", install: "Встановити сертифікат", installed: "Сертифікат встановлено. Відкрийте сторінку через HTTPS:",
      insecure: "Ця сторінка відкрита не через HTTPS: PIN іде мережею відкритим текстом. Встановіть сертифікат і відкривайте адресу https.",
      addresses: "Адреси: {}",
      wrong: "Неправильний PIN. Залишилось спроб: {}.", locked: "Забагато невдалих спроб. Спробуйте через {} хв.",
      no_pin: "Спершу задайте PIN дорослого на телевізорі (Settings, PIN і вхід).",
      login: "Сеанс закінчився. Увійдіть знову.", busy: "Телевізор не відповів. Спробуйте ще раз.",
      other_key: "Цей сертифікат для іншого ключа. Підпишіть останній запит.", expired: "Строк дії сертифіката минув.",
      not_certificate: "Це не сертифікат.", no_request: "Спершу створіть ключ і запит.", bad_name: "Лише a-z, 0-9 і -.",
      wallpaper_tab: "Тло", wp_title: "Тло головного екрана",
      wp_hint: "Кожна зміна тут одразу з'являється на телевізорі.",
      wp_kids_title: "У дитячому профілі", wp_kids_own: "Інше тло в дитячому профілі",
      wp_kind: "Тло", wp_glow: "Сяйво кольору вибраного додатка", wp_colour: "Колір", wp_photo: "Фото",
      wp_colours: { black: "Чорний", navy: "Темно-синій", graphite: "Графіт", blue: "Синій", ocean: "Океан",
        forest: "Ліс", violet: "Фіолетовий", wine: "Вино", sunset: "Захід сонця", coffee: "Кава" },
      wp_source: "Звідки фото", wp_ambient: "Chromecast Ambient", wp_lists: "Усі ваші списки",
      wp_no_lists: "Власні фото: додайте список на сторінці «Скрінсейвер».",
      wp_hours: "Інше фото", wp_never: "Лише кнопкою", wp_hour: "Щогодини",
      wp_every: "Кожні {} год", wp_day: "Раз на добу",
      wp_dim: "Затемнення", wp_light: "Легке", wp_medium: "Середнє", wp_strong: "Сильне: текст найчіткіший",
      wp_blur: "Розмити фото", wp_next: "Інше фото зараз",
      wp_busy: "Телевізор завантажує фото…", wp_failed: "Фото не завантажилося. Телевізор спробує ще раз через 10 хвилин, поки на екрані головний екран.",
      wp_taken: "Це фото — від {}.",
      no_lists: "Списків фото немає: додайте список на сторінці «Скрінсейвер».",
      no_photos: "У цього тла немає фото.",
      screensaver_tab: "Скрінсейвер", ss_title: "Скрінсейвер з фото",
      ss_hint: "Зміни тут діють з наступного запуску скрінсейвера.",
      ss_tv_title: "Скрінсейвер телевізора",
      ss_tv_ours: "Зараз: скрінсейвер RustTV з фото.", ss_tv_default: "Зараз: типовий скрінсейвер телевізора.",
      ss_tv_other: "Зараз: {}.", ss_tv_unknown: "Телевізор не дає RustTV прочитати, який скрінсейвер вибрано.",
      ss_tv_on: "Увімкнути скрінсейвер RustTV", ss_tv_back: "Повернути попередній скрінсейвер",
      ss_tv_disabled: "У налаштуваннях телевізора скрінсейвер вимкнено: без дій телевізор гасить екран. RustTV цього не змінює.",
      ss_tv_grant: "RustTV ще не може вибирати скрінсейвер. Android дає такий дозвіл лише через adb: один раз виконайте цю команду на комп'ютері з rusttv і на запитання введіть allow.",
      ss_tv_done: "Готово.",
      ss_after: "Час до скрінсейвера, якщо не чіпати пульт",
      ss_after_hint: "Діє одразу й для будь-якого скрінсейвера. Телевізор Philips OLED через 2–5 хвилин показує власний рухомий логотип: якщо скрінсейвер починається раніше, логотип не має з'являтися.",
      ss_after_min: "{} хв", ss_after_sec: "{} с", ss_after_never: "Ніколи",
      no_grant: "RustTV не має дозволу змінювати налаштування телевізора.",
      dream_unreadable: "Телевізор не дає RustTV прочитати його скрінсейвер.",
      dream_unknown: "RustTV не зміг би потім повернути нинішній скрінсейвер, тому нічого не змінив.",
      dream_failed: "Телевізор не прийняв зміну.",
      ss_animation: "Анімація", ss_fade: "Плавний перехід", ss_pan_zoom: "Перехід, потім повільне наближення й рух",
      ss_interval: "Кожне фото, секунд", ss_clock: "Годинник", ss_date: "Дата",
      ss_photos: "Фото", ss_ambient: "Фото Chromecast Ambient",
      ss_lists: "Ваші списки фото, по одній адресі в рядку (до 8). Звичайний http — лише для імен у .lan.",
      ss_weather_title: "Погода", ss_weather: "Звідки брати погоду", ss_weather_none: "Без погоди",
      city: "Місто", city_auto: "За інтернет-адресою телевізора", city_hint: "Телевізор питає погоду для цього міста на meteo.gov.ua раз на 3 години. Місто спільне для скрінсейвера й дашборда.",
      city_unknown: "RustTV не може визначити місто за інтернет-адресою: виберіть його тут.",
      alarm_tab: "Тривога", alarm_title: "Повітряна тривога",
      alarm_hint: "Для червоної ракети на екрані й для дашборда.",
      alarm_from: "Звідки брати тривогу", alarm_none: "Нізвідки: без тривоги", alarm_direct: "Напряму з «Повітряної тривоги», зі своїм ключем",
      alarm_gotify_hint: "Телевізор читає повідомлення, які ваша служба тривог надсилає в Gotify. Регіон — той, що в цій службі.",
      alarm_url: "Адреса Gotify", alarm_token: "Токен клієнта",
      alarm_direct_hint: "Лише для дашборда: ракета працює тільки з Gotify. Сервіс дозволяє один запит на хвилину для ключа, тож цей ключ не може використовуватися ще десь, зокрема у вашій службі тривог.",
      alarm_key: "Ключ API", alarm_region: "Регіон",
      alarm_kept: "Телевізор його має. Залиште поле порожнім, щоб його лишити.",
      alarm_token_new: "Токен створюють у Gotify: Clients, Create a client. Токен застосунку (Apps) не підходить: з ним не можна читати повідомлення.",
      alarm_token_again: "Токен у телевізорі — для іншої адреси: введіть токен знову.",
      alarm_key_new: "Ключа в телевізорі ще немає.",
      alarm_https: "Вводьте його лише через https: відкрийте цю сторінку за адресою https.",
      alarm_need: "Введіть токен або ключ.",
      alarm_state_none: "Gotify зараз: тривоги немає ({}).", alarm_state_yellow: "Gotify зараз: жовта тривога ({}).",
      alarm_state_red: "Gotify зараз: червона тривога ({}).",
      alarm_state_empty: "Gotify відповідає, але повідомлень про тривогу в ньому ще немає.",
      alarm_state_refused: "Gotify не приймає токен. Потрібен токен клієнта, а не застосунку.",
      alarm_state_silent: "Gotify не відповідає телевізору. Перевірте адресу: телевізор має бачити її за цим іменем.",
      alarm_state_wait: "RustTV ще не питав Gotify.",
      rocket_title: "Червона ракета",
      rocket_hint: "Коли Gotify передає червону тривогу, у правому верхньому куті 30 секунд блимає червона ракета, поверх будь-якого застосунку.",
      rocket_test: "Показати ракету зараз", rocket_shown: "Ракета зараз на телевізорі.",
      pointer_off: "Служба спеціальних можливостей RustTV Pointer на телевізорі вимкнена: саме вона малює ракету й питає Gotify. Увімкніть її на телевізорі: плитка RustTV Remote на Home, «Вказівник в інших застосунках».",
      dashboard_tab: "Дашборд", dashboard_title: "Дашборд",
      dashboard_hint: "Застосунок «Дашборд»: погода, повітряна тривога і світло на одному екрані. Зміни діють протягом хвилини.",
      db_on: "Показувати також значення з Home Assistant",
      db_queue: "Підпис над графіком відключень, як-от черга (необов'язково; Svitlo.live дає свій)",
      db_entities: "Датчики: якщо датчика немає, залиште поле порожнім. Кілька — через кому: береться перший зі свіжим значенням.",
      db_temperature: "Температура надворі", db_humidity: "Вологість надворі", db_air_quality: "Індекс якості повітря",
      db_voltage: "Вхідна напруга", db_ups: "Стан ДБЖ (OL, OB)", db_grid: "Світло з мережі (on, off)",
      db_power_off: "Час наступного вимкнення", db_power_on: "Час наступного ввімкнення",
      db_too_many: "Не більше 4 датчиків у полі.",
      ss_ha_url: "Адреса Home Assistant", ss_token: "Довготривалий токен доступу (long-lived access token)",
      ss_token_kept: "Телевізор має токен для цієї адреси. Залиште поле порожнім, щоб його лишити.",
      ss_token_new: "Створіть його в Home Assistant: ваш профіль, Security (Безпека), Long-lived access tokens.",
      ss_token_again: "Токен у телевізорі — для іншої адреси: введіть токен знову.",
      ss_token_https: "Токен вводьте лише через https: відкрийте цю сторінку за адресою https.",
      ss_entity: "Сутність погоди (weather.*)", ss_temperature: "Датчик температури (необов'язково)",
      ss_bad_interval: "Кожне фото: від 5 до 600 секунд.", ss_too_many: "Не більше 8 списків фото.",
      ss_bad_url: "Перевірте адресу {}: http:// або https://, без пробілів; звичайний http — лише для імен у .lan.",
      ss_bad_entity: "Перевірте сутність {}: як-от weather.home чи sensor.outside_temperature.",
      ss_bad_token: "У токені не буває пробілів.",
      no_token: "Введіть токен: для цієї адреси телевізор його не має.",
      https_only: "Телевізор приймає токени й коди лише через https.",
      lt_title: "YouTube (Local)",
      lt_hint: "Правила для кожного профілю застосунку «YouTube (Local)». Профіль — це обліковий запис YouTube, з яким там увійшли. Зміни діють одразу, якщо застосунок відкрито, інакше — коли його відкриють.",
      lt_first: "Відкрийте на телевізорі «YouTube (Local)» (версію 33.02-lt3 або новішу): застосунок передасть сюди список своїх профілів.",
      lt_old: "Ця версія не знає, які профілі показувати в кожному режимі: оновіть «YouTube (Local)» до 33.02-lt3 або новішої.",
      lt_app: "На телевізорі YouTube (Local) {}.",
      lt_modes: "Які профілі показувати",
      lt_modes_hint: "Дорослий режим — коли на телевізорі увійшов дорослий, дитячий — коли відкрито дитячий профіль. Новий обліковий запис спершу є лише в дорослому режимі.",
      lt_adult: "Дорослий режим", lt_kids: "Дитячий режим",
      lt_modes_none: "У «YouTube (Local)» ще немає облікових записів, тож обидва режими працюють без облікового запису. Щойно ви додасте перший, роботи без облікового запису не буде.",
      lt_no_adult: "Для дорослого режиму не позначено жодного профілю: у ньому будуть усі.",
      lt_no_kids: "Для дитячого режиму не позначено жодного профілю: у ньому «YouTube (Local)» не відкриється.",
      lt_kids_hint: "У дитячому режимі «YouTube (Local)» ховає свої налаштування й вхід в облікові записи. Якщо дитячих профілів кілька, їх перемикає кнопка вгорі.",
      lt_kids_off: "Дитячий профіль телевізора зараз вимкнено: увімкніть його на вкладці «Дитячий профіль».",
      lt_profile: "Правила профілю", lt_none: "Без облікового запису", lt_now: "{} (зараз)",
      lt_language: "Мова",
      lt_russian: "Ховати відео російською",
      lt_dubbed: "Ховати й російські відео, які мають звук іншою мовою",
      lt_unknown: "Лишити тільки відео, що точно українською (сховає й англійські, музику та інші)",
      lt_language_hint: "Застосунок визначає мову за назвою, каналом і звуковою доріжкою. Якщо в списках її не видно, відео закриється, щойно стане відома мова звуку.",
      lt_family_title: "Жорстокість і контент для дорослих",
      lt_family: "Сімейний фільтр YouTube",
      lt_family_off: "Вимкнено", lt_family_moderate: "Помірний", lt_family_strict: "Суворий",
      lt_family_hint: "Це власний фільтр YouTube. Він знаходить більшість таких відео, але не всі; ще він ховає коментарі.",
      lt_words: "Заборонені слова в назвах, по одному в рядку",
      lt_words_hint: "Досить початку слова: «зомб» заборонить і «зомбі», і «зомбаків».",
      lt_blocked: "Заборонені канали, по одному в рядку",
      lt_allowed_title: "Дозволені канали",
      lt_allowed: "Дозволені канали, по одному в рядку",
      lt_channels_hint: "@назва каналу або його адреса на YouTube. Дозволений канал проходить повз фільтри мови й слів.",
      lt_only: "Показувати лише дозволені канали",
      lt_only_hint: "Для найменших: у меню будуть ці канали замість загальних розділів YouTube.",
      lt_usual: "Звичайні налаштування", lt_usual_hint: "«Як на телевізорі» лишає те, що задано в самому «YouTube (Local)».",
      lt_shorts: "Ховати Shorts скрізь",
      lt_search: "Пошук", lt_autoplay: "Наступне відео вмикається саме", lt_sponsorblock: "Пропускати рекламу спонсорів (SponsorBlock)",
      lt_height: "Найвища якість", lt_speed: "Швидкість відтворення",
      lt_as_tv: "Як на телевізорі", lt_on: "Увімкнено", lt_off: "Вимкнено",
      lt_sections: "Розділи в меню:",
      lt_s_home: "Головна", lt_s_shorts: "Shorts", lt_s_trending: "Популярне", lt_s_kids: "Дітям", lt_s_sports: "Спорт",
      lt_s_live: "Наживо", lt_s_gaming: "Ігри", lt_s_news: "Новини", lt_s_music: "Музика", lt_s_channels: "Канали",
      lt_s_subscriptions: "Підписки", lt_s_history: "Історія", lt_s_playlists: "Плейлисти",
      lt_s_my_videos: "Мої відео", lt_s_notifications: "Сповіщення",
      lt_found: "{key}: {name}", lt_missing: "{}: такого каналу на YouTube немає.",
      lt_waiting: "{}: «YouTube (Local)» його ще не шукав. Шукає, коли застосунок відкрито.",
      lt_bad_channel: "Перевірте канал {}: як-от @назва чи https://www.youtube.com/@назва.",
      lt_too_many: "Не більше 100 рядків у списку й 60 символів у слові.",
      lt_no_allowed: "Спершу додайте дозволені канали: без них цей профіль не покаже жодного відео.",
      lt_too_long: "Правила завеликі: скоротіть списки.",
      programs_tab: "Програми", programs_title: "Програми з налаштуваннями",
      programs_hint: "Програми на цьому телевізорі, які мають налаштування для цієї сторінки. Після дозволу тут з’явиться вкладка програми, а сама програма зможе прочитати свої налаштування й дізнатися, чи відкрито дитячий профіль. Нічого іншого вона не прочитає.",
      programs_none: "На телевізорі немає таких програм.",
      program_none: "Ще не дозволено. Дозволяйте, лише якщо самі встановили цю програму.",
      program_other: "Цю програму підписано іншим ключем, ніж ту, яку ви дозволили. Дозволяйте, лише якщо самі її замінили: старі налаштування й паролі буде стерто.",
      program_allowed: "Дозволено.", program_key: "Ключ підпису: {}…",
      program_allow: "Дозволити", program_forget: "Забрати дозвіл",
      program_done: "Дозволено. Налаштування — на вкладці «{}».",
      program_forget_ask: "Забрати дозвіл і стерти налаштування програми «{}»?",
      program_forgotten: "Програма більше не має дозволу, її налаштування стерто.",
      app_changed: "Програма на телевізорі змінилася. Оновіть цю сторінку й перевірте вкладку «Програми».",
      app_form_bad: "У формі цієї програми є помилка, тому її налаштування не можна показати. Виправити треба саму програму: {}",
      app_newer: "Ця програма розрахована на новіший RustTV. Оновіть RustTV, щоб бачити всі її налаштування.",
      app_unknown: "{}: оновіть RustTV, щоб це змінювати.",
      app_no_list: "Програма ще не передала свого списку: відкрийте її на телевізорі, а потім оновіть цю сторінку.",
      app_gone: "{} (зараз немає в списку)", app_not_set: "Не вибрано",
      app_bad: "Перевірте поле «{}».", app_bad_number: "«{title}»: ціле число від {min} до {max}.",
      app_bad_step: "«{title}»: від {min} до {max} з кроком {step}.",
      app_bad_lines: "«{title}»: не більше {max} рядків.",
      app_erase: "Стерти те, що є в телевізорі", app_too_long: "Налаштування цієї програми завеликі: скоротіть їх.",
      kodi_title: "Профілі Kodi",
      kodi_hint: "Kodi має власні профілі. Коли Kodi відкривають з дитячого Home, RustTV завантажує в Kodi дитячий профіль, а з дорослого — дорослий. Якщо перемкнути Kodi на дитячий профіль не вдалося, телевізор повертається на Home і каже чому.",
      kodi_on: "Перемикати профіль Kodi разом із профілем RustTV",
      kodi_kids: "Дитячий профіль у Kodi", kodi_adult: "Дорослий профіль у Kodi",
      kodi_code: "Код блокування дорослого профілю в Kodi",
      kodi_code_kept: "Телевізор має код. Залиште поле порожнім, щоб його лишити.",
      kodi_code_none: "Коду ще немає. Якщо профіль у Kodi не заблоковано, діти можуть самі змінити профіль у Kodi.",
      kodi_code_https: "Код вводьте лише через https: відкрийте цю сторінку за адресою https.",
      kodi_need: "У Kodi: назви такі самі, як тут; дитячий профіль без блокування; в обох профілях у «Налаштування → Служби → Керування» дозволено віддалене керування і з програм на цій системі, і з інших систем. У новому профілі друге вимкнено, і тоді Kodi може не відповідати RustTV.",
      kodi_bad_names: "Введіть обидві назви; вони мають бути різні.",
      nas_title: "Сторінка на NAS",
      nas_hint: "Ті самі налаштування, коли телевізор вимкнено: після кожної зміни телевізор надсилає копію на NAS. Ця адреса тоді сама відкриє сторінку на NAS, якщо в цьому браузері її вже відкривали тут.",
      nas_none: "Не з'єднано. Коли телевізор увімкнено, відкрийте сторінку налаштувань на NAS і ввійдіть там з PIN дорослого.",
      nas_linked: "З'єднано: {}", nas_at: "Останнє надсилання: {}",
      nas_off: "Від'єднати", nas_off_ask: "Від'єднати? NAS видалить копію й зміни, які там чекають.", nas_off_done: "Від'єднано.",
      nas_unknown: "NAS більше не впізнає цей телевізор. Відкрийте сторінку на NAS і ввійдіть там знову.",
      nas_tls: "Сертифікат NAS не від домашнього центру сертифікації.",
      nas_connect: "NAS не відповідає. Телевізор надішле копію, коли NAS її попросить.",
      nas_answer: "Відповідь NAS незрозуміла для телевізора.",
      on_nas_signin_hint: "Це сторінка налаштувань телевізора на NAS: вона працює, і коли телевізор вимкнено. Введіть PIN дорослого цього телевізора.",
      on_nas_saved: "Збережено на NAS. Що ще чекає на телевізор — угорі сторінки.",
      on_nas_ss_tv_done: "Збережено на NAS. Що ще чекає на телевізор — угорі сторінки.",
      on_nas_busy: "NAS не відповів. Спробуйте ще раз.",
      copy_off: "Телевізор вимкнено. Тут його налаштування станом на {}. Ваші зміни він візьме, коли ввімкнеться.",
      copy_on: "Телевізор увімкнено, зміни він бере одразу. Усі налаштування — на його власній сторінці:",
      copy_lost: "Телевізор увімкнено, але він більше не впізнає цю сторінку. Вийдіть і ввійдіть тут знову.",
      copy_waiting: "Чекає на телевізор", copy_drop: "Скасувати",
      copy_refused: "Ці зміни телевізор не прийняв", copy_seen: "Очистити список",
      copy_dream_back: "Телевізор поверне свій попередній скрінсейвер.",
      copy_secret: "Секрети можна ввести лише на сторінці самого телевізора, коли він увімкнений.",
      copy_token: "Для цієї адреси телевізор не має токена. Введіть адресу й токен на сторінці самого телевізора, коли він увімкнений.",
      copy_value: "Програма не приймає одне з цих значень.",
      tv_only: "Це можна змінити лише на сторінці самого телевізора, коли він увімкнений.",
      nas_full: "На телевізор уже чекає забагато змін.",
      never_linked: "На NAS більше немає копії. Оновіть цю сторінку.",
      nas_no_copy: "PIN правильний, але телевізор не зміг надіслати налаштування на NAS.",
      nas_old_tv: "Версія RustTV на телевізорі застара для сторінки на NAS.",
      tv_certificate: "Сертифікат телевізора не від домашнього центру сертифікації або вже недійсний.",
      error: "Не вдалося ({})."
    }
  };
  var lang = /^uk\b/i.test(navigator.language || "") ? "uk" : "en";
  // Whether this is the page's copy on the NAS (NAS_PAGE.md § 3): the
  // service there fills the mark in.
  var COPY = document.querySelector("meta[name=rusttv-copy]").content === "yes";
  document.body.classList.toggle("copy", COPY);
  function t(key, value) {
    if (COPY && TEXTS.en["on_nas_" + key]) { key = "on_nas_" + key; }
    var text = TEXTS[lang][key] || TEXTS.en[key] || key;
    return value === undefined ? text : text.replace("{}", value);
  }
  // A text with named places, as "{title}".
  function named(key, values) {
    return t(key).replace(/\{(\w+)\}/g, function (all, name) { return values[name]; });
  }
  function $(id) { return document.getElementById(id); }

  // A time span, as "1 h 30 min": the time left is rounded up, the time used down.
  function span(ms, used) {
    var minutes = (used ? Math.floor : Math.ceil)((ms || 0) / 60000);
    var hours = Math.floor(minutes / 60);
    minutes = minutes % 60;
    return (hours ? hours + " " + t("h") + " " : "") + minutes + " " + t("min");
  }
  // "HH:MM" for minutes after midnight, and back (null if not a time).
  function clock(minutes) {
    function two(n) { return (n < 10 ? "0" : "") + n; }
    return two(Math.floor(minutes / 60)) + ":" + two(minutes % 60);
  }
  function minutesOf(text) {
    var match = /^(\d{1,2}):(\d{2})/.exec(text || "");
    if (!match) { return null; }
    var minutes = Number(match[1]) * 60 + Number(match[2]);
    return minutes < 24 * 60 ? minutes : null;
  }

  document.querySelectorAll("[data-t]").forEach(function (node) {
    node.textContent = t(node.getAttribute("data-t"));
  });
  if (location.protocol !== "https:") {
    $("insecure").textContent = t("insecure");
    $("insecure").hidden = false;
  }

  var state = null;

  function call(request) {
    return fetch("/settings/api", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json", "X-RustTV": "settings" },
      body: JSON.stringify(request)
    }).then(function (response) {
      return response.text().then(function (text) {
        var body = {};
        try { body = text ? JSON.parse(text) : {}; } catch (e) { body = {}; }
        if (response.status === 401 && request.op !== "login") { showLogin(t("login")); }
        if (!response.ok) { throw body; }
        return body;
      });
    }, function () { throw { error: "busy" }; });
  }

  // The TV's settings; on the NAS, with the changes that wait there.
  function readState() {
    return call({ op: "state" }).then(function (body) {
      if (COPY) {
        // Old by now: the TV can be off since yesterday, and gets no photo.
        body.today = (new Date().getDay() + 6) % 7;
        body.wallpaper.states = ["", ""];
        body.copy.changes.forEach(function (change) { applyLater(body, change.request); });
        renderCopy(body);
      }
      return body;
    });
  }

  // The state as it is after the TV takes the change: one part for each `op`
  // that can wait (LATER in settings.rs).
  function applyLater(state, request) {
    if (request.op === "kids") {
      state.kids = request.on;
      state.apps.forEach(function (app) { app.shown = request.apps.indexOf(app.id) >= 0; });
      if (request.days) { state.days = request.days; }
      if (request.signs) { state.signs = request.signs; }
      if (typeof request.smarttube === "boolean") { state.smarttube.on = request.smarttube; }
    } else if (request.op === "screensaver") {
      var old = state.screensaver.weather;
      var weather = request.weather;
      ["interval_s", "pan_zoom", "ambient", "clock", "date", "lists", "meteo"].forEach(function (name) {
        state.screensaver[name] = request[name];
      });
      state.screensaver.weather = weather ? { url: weather.url, weather: weather.weather, temperature: weather.temperature,
        token: !!old && old.token && old.url === weather.url } : null;
    } else if (request.op === "city") {
      state.city.station = request.station;
    } else if (request.op === "wallpaper") {
      state.wallpaper.adult = request.adult;
      state.wallpaper.kids = request.kids || null;
      state.wallpaper.taken = [null, null];
    } else if (request.op === "localtube" && state.localtube) {
      state.localtube.settings.modes = request.modes;
      state.localtube.settings.profiles = request.profiles;
    } else if (request.op === "app") {
      state.programs.forEach(function (app) {
        if (app.package === request.package && app.form) { app.values = request.values; }
      });
    } else if (request.op === "dream") {
      state.dream.ours = request.on;
      state.dream.back = !request.on;
    } else if (request.op === "dream_after") {
      state.dream.after_ms = request.seconds * 1000;
    }
  }

  // What a change is about, for the lists on the NAS.
  var LATER_TITLES = { kids: "kids_tab", screensaver: "ss_title", city: "city", wallpaper: "wp_title",
    dream: "ss_tv_title", dream_after: "ss_after" };
  function changeRow(state, change, more, button) {
    var request = change.request;
    var app = state.programs.filter(function (app) { return app.package === request.package; })[0];
    var title = request.op === "localtube" ? "YouTube (Local)"
      : request.op === "app" ? (app ? app.label : request.package)
      : LATER_TITLES[request.op] ? t(LATER_TITLES[request.op]) : request.op;
    var row = node("li", "", "change");
    var name = node("span", title, "name");
    name.append(node("small", more));
    row.append(name);
    if (button) { row.append(button); }
    return row;
  }

  // The card on the NAS: whether the TV is on, what waits for it and what it
  // didn't take.
  function renderCopy(state) {
    var copy = state.copy;
    $("copy").hidden = false;
    var text = t(!copy.on ? "copy_off" : copy.lost ? "copy_lost" : "copy_on", when(copy.at));
    $("copy_state").textContent = text;
    if (copy.on) {
      var link = node("a", copy.tv);
      link.href = copy.tv;
      $("copy_state").append(" ", link);
    }
    $("copy_waiting").hidden = !copy.changes.length;
    $("copy_changes").replaceChildren.apply($("copy_changes"), copy.changes.map(function (change) {
      var drop = node("button", t("copy_drop"), "plain");
      drop.type = "button";
      drop.addEventListener("click", function () { copyCall({ op: "nas_drop", id: change.id }); });
      return changeRow(state, change, when(change.at), drop);
    }));
    $("copy_refused").hidden = !copy.refused.length;
    $("copy_refusals").replaceChildren.apply($("copy_refusals"), copy.refused.map(function (change) {
      return changeRow(state, change, change.error === "bad_value" ? t("copy_value") : explain(change));
    }));
  }
  function when(ms) { return new Date(ms).toLocaleString(); }
  function copyCall(request) {
    $("copy_status").textContent = "";
    call(request).then(load).catch(function (error) { $("copy_status").textContent = explain(error); });
  }
  $("copy_seen").addEventListener("click", function () { copyCall({ op: "nas_seen" }); });
  if (COPY) {
    // The TV can take the changes while an adult looks at another page. Only
    // the card changes: the fields may hold what an adult is typing.
    document.addEventListener("visibilitychange", function () {
      if (!document.hidden && !$("main").hidden) { readState().catch(function () {}); }
    });
  }

  // The page's copy on the NAS, as the TV's own page shows it.
  function renderNas() {
    var nas = state.nas;
    $("nas_state").textContent = !nas ? t("nas_none")
      : [t("nas_linked", nas.url), nas.error ? t(nas.error) : nas.at ? t("nas_at", when(nas.at)) : ""].join(" · ").replace(/ · $/, "");
    $("nas_off").hidden = !nas;
    // The browser keeps a worker that opens the page on the NAS when the TV
    // doesn't answer (NAS_PAGE.md § 4). It is an extra: the page works
    // without it, as on plain http, where a browser has no workers.
    var workers = navigator.serviceWorker;
    if (COPY || !workers) { return; }
    (nas ? workers.register("/settings-worker.js?nas=" + encodeURIComponent(nas.url + "/settings"), { scope: "/settings" })
      : workers.getRegistration("/settings").then(function (worker) { return worker && worker.unregister(); })
    ).catch(function (error) { console.warn("the worker for the page on the NAS:", error); });
  }
  $("nas_off").addEventListener("click", function () {
    if (!confirm(t("nas_off_ask"))) { return; }
    call({ op: "nas_off" }).then(function () { $("network_status").textContent = t("nas_off_done"); return load(); })
      .catch(function (error) { $("network_status").textContent = explain(error); });
  });

  function explain(error) {
    var code = (error && error.error) || "busy";
    if (code === "wrong") { return t("wrong", error.left); }
    if (code === "locked") { return t("locked", Math.ceil((error.ms || 0) / 60000)); }
    if (code === "bad_value") { return t("app_bad", error.key); }
    if (TEXTS.en[code]) { return t(code); }
    return t("error", code);
  }

  function showLogin(message) {
    $("main").hidden = true;
    $("login").hidden = false;
    $("login_status").textContent = message || "";
    $("pin").value = "";
    $("pin").focus();
  }

  var shown = "kids";
  function showPage(name) {
    // The page of an app goes with its permission.
    if (!$("page_" + name)) { name = COPY ? "kids" : "programs"; }
    shown = name;
    document.querySelectorAll("#main > section").forEach(function (page) {
      page.hidden = page.id !== "page_" + name;
    });
    document.querySelectorAll("[data-page]").forEach(function (button) {
      if (button.getAttribute("data-page") === name) {
        button.setAttribute("aria-current", "page");
      } else {
        button.removeAttribute("aria-current");
      }
    });
  }

  // A form field: an input with a hidden name for screen readers.
  function field(type, name, value) {
    var input = document.createElement("input");
    input.type = type;
    input.setAttribute("aria-label", name);
    if (type === "checkbox") { input.checked = value; } else { input.value = value; }
    return input;
  }

  // One row per day of the week, Monday first: the limit and the hours.
  function renderDays() {
    var list = $("days");
    list.textContent = "";
    (state.days || []).forEach(function (day, index) {
      var name = t("days")[index];
      var row = document.createElement("div");
      row.className = "day";
      var title = document.createElement("span");
      title.className = "name";
      title.textContent = name;
      if (index === state.today) {
        var mark = document.createElement("small");
        mark.textContent = t("today_mark");
        title.appendChild(mark);
      }
      var limit = document.createElement("label");
      var minutes = field("number", name + ": " + t("limit"), day.minutes || 0);
      minutes.min = "0";
      minutes.max = "1440";
      minutes.step = "1";
      minutes.inputMode = "numeric";
      minutes.className = "minutes";
      var unit = document.createElement("span");
      unit.textContent = t("min");
      limit.append(minutes, unit);
      var hours = document.createElement("div");
      hours.className = "hours";
      var on = field("checkbox", name + ": " + t("hours_on"), !!day.hours);
      on.className = "on";
      var from = field("time", name + ": " + t("hours_from"), clock(day.hours ? day.hours[0] : 8 * 60));
      from.className = "from";
      var until = field("time", name + ": " + t("hours_until"), clock(day.hours ? day.hours[1] : 20 * 60));
      until.className = "until";
      var dash = document.createElement("span");
      dash.textContent = "–";
      hours.append(on, from, dash, until);
      row.append(title, limit, hours);
      list.appendChild(row);
      on.addEventListener("change", function () { sync(row); });
      sync(row);
    });
  }

  // The hours can change only while their box is ticked.
  function sync(row) {
    var off = !row.querySelector(".on").checked;
    row.querySelector(".from").disabled = row.querySelector(".until").disabled = off;
  }

  // One row per sign before the end: how many times it blinks, and in how
  // many seconds (SIGN_SECONDS in settings.rs).
  var SIGN_SECONDS = [30, 30, 15];
  function renderSigns() {
    $("signs").replaceChildren.apply($("signs"), (state.signs || []).map(function (sign, index) {
      var name = t("signs")[index];
      var row = node("div", "", "sign");
      row.append(node("span", name, "name"));
      [["times", 0, 3 * SIGN_SECONDS[index]], ["seconds", 1, SIGN_SECONDS[index]]].forEach(function (part) {
        var input = field("number", name + ": " + t("sign_" + part[0]), sign[part[0]]);
        input.min = part[1];
        input.max = part[2];
        input.step = "1";
        input.inputMode = "numeric";
        input.className = part[0];
        var label = node("label");
        label.append(input, node("span", t("sign_" + part[0])));
        row.append(label);
      });
      return row;
    }));
  }

  // The kids' time today and an adult's lock.
  function renderToday() {
    var left = state.left_ms;
    var locked = state.lock_ms === 0;
    var lines = [locked ? t("today_locked")
      : left === 0 ? t("today_over")
      : state.lock_ms ? t("today_lock_soon", span(state.lock_ms))
      : left === null || left === undefined ? t("today_none") : t("today_left", span(left))];
    if (state.kids_now) { lines.push(t("kids_now")); }
    $("today").textContent = t("today", span(state.used_ms, true));
    $("today_left").textContent = lines.join(" ");
    $("lock_now").hidden = locked;
    $("lock_soon").hidden = locked || !!state.lock_ms;
    $("unlock").hidden = state.lock_ms === null || state.lock_ms === undefined;
    $("unlock").textContent = t(locked ? "unlock" : "lock_cancel");
    $("lock_now").disabled = $("lock_soon").disabled = !state.kids;
  }
  // Reads only these values again: the fields may hold what an adult is
  // typing. Not on a timer: each request keeps the sign-in alive.
  function readToday() {
    return readState().then(function (body) {
      ["used_ms", "left_ms", "lock_ms", "kids_now"].forEach(function (name) { state[name] = body[name]; });
      renderToday();
    });
  }
  function lock(request, done) {
    call(request).then(readToday).then(function () { $("lock_status").textContent = t(done); },
      function (error) { $("lock_status").textContent = explain(error); });
  }
  $("lock_now").addEventListener("click", function () { lock({ op: "kids_lock", minutes: 0 }, "locked_done"); });
  $("lock_soon").addEventListener("click", function () { lock({ op: "kids_lock", minutes: 5 }, "lock_soon_done"); });
  $("unlock").addEventListener("click", function () { lock({ op: "kids_unlock" }, "unlocked_done"); });
  // The mail account for "Ask for more" (PROFILES.md § 2c). The TV never tells
  // the password, and keeps it only for the same server, port and user.
  function mailAccount() {
    return { server: $("mail_server").value.trim(), port: Number($("mail_port").value),
      user: $("mail_user").value.trim(), to: $("mail_to").value.trim() };
  }
  function mailKept() {
    var old = state.mail && state.mail.account;
    var now = mailAccount();
    return !!old && old.server === now.server && old.port === now.port && old.user === now.user;
  }
  function renderMail() {
    var account = (state.mail && state.mail.account) || { server: "", port: 465, user: "", to: "" };
    ["server", "port", "user", "to"].forEach(function (name) { $("mail_" + name).value = account[name]; });
    $("mail_password").value = "";
    syncMail();
  }
  function syncMail() {
    var secure = location.protocol === "https:";
    var saved = !!(state.mail && state.mail.account);
    $("mail_password").disabled = !secure;
    $("mail_password_state").textContent = mailKept() ? t("mail_kept") : t(secure ? "mail_new" : "mail_https");
    $("mail_test").disabled = $("mail_off").disabled = !saved;
  }
  ["mail_server", "mail_port", "mail_user"].forEach(function (id) { $(id).addEventListener("input", syncMail); });
  function mailDone(error) { $("mail_status").textContent = explain(error); }
  $("mail_save").addEventListener("click", function () {
    var status = $("mail_status");
    var account = mailAccount();
    var password = $("mail_password").value;
    if (!account.server || !account.user || !account.to || !$("mail_port").checkValidity() || !account.port) {
      status.textContent = t("mail_bad");
      return;
    }
    if (password) { account.password = password; }
    else if (!mailKept()) { status.textContent = t("no_password"); return; }
    call({ op: "mail", mail: account }).then(readMail).then(function () {
      renderMail();
      status.textContent = t("saved");
    }).catch(function (error) {
      status.textContent = error && error.error === "bad_request" ? t("mail_bad") : explain(error);
    });
  });
  $("mail_off").addEventListener("click", function () {
    if (!confirm(t("mail_off_ask"))) { return; }
    call({ op: "mail", mail: null }).then(readMail).then(function () {
      renderMail();
      $("mail_status").textContent = t("mail_off_done");
    }).catch(mailDone);
  });
  function readMail() {
    return readState().then(function (body) { state.mail = body.mail; });
  }
  // The server's answer takes a moment: at most a minute of questions.
  function mailResult(left) {
    return readMail().then(function () {
      if (state.mail.sending && left > 0) {
        return new Promise(function (done) { setTimeout(done, 1500); }).then(function () { return mailResult(left - 1); });
      }
      var last = state.mail.last;
      $("mail_status").textContent = state.mail.sending || !last ? t("busy")
        : last.error ? t("mail_" + last.error, last.detail) : t("mail_sent");
    });
  }
  $("mail_test").addEventListener("click", function () {
    $("mail_status").textContent = t("mail_sending");
    $("mail_test").disabled = true;
    call({ op: "mail_test" }).then(function () { return mailResult(40); }).catch(mailDone).then(syncMail);
  });

  document.addEventListener("visibilitychange", function () {
    if (document.hidden || $("main").hidden || shown !== "kids") { return; }
    $("lock_status").textContent = "";
    readToday().catch(function () {});
  });

  function render() {
    $("kids_on").checked = state.kids;
    renderDays();
    renderSigns();
    renderToday();
    renderMail();
    $("service_off").hidden = !state.kids || state.service;
    $("smarttube").checked = state.smarttube.on;
    // Without SmartTube the switch can still go off.
    $("smarttube").disabled = !state.smarttube.installed && !state.smarttube.on;
    $("smarttube_state").textContent = state.smarttube.installed ? t("smarttube_service") : t("smarttube_none");
    $("smarttube_state").hidden = state.smarttube.installed && state.service;
    $("smarttube_key").textContent = t(state.smarttube.key ? "smarttube_key" : "smarttube_no_key");
    $("smarttube_key").hidden = !state.smarttube.on || !state.smarttube.installed || !state.service;
    var list = $("apps");
    list.textContent = "";
    state.apps.forEach(function (app) {
      var item = document.createElement("li");
      var label = document.createElement("label");
      var box = document.createElement("input");
      box.type = "checkbox";
      box.checked = app.shown;
      box.value = app.id;
      var text = document.createElement("span");
      text.textContent = app.label;
      label.appendChild(box);
      label.appendChild(text);
      item.appendChild(label);
      list.appendChild(item);
    });
    $("name").value = state.name;
    var addresses = [httpsAddress(), "http://" + state.name + ".local:" + state.port + "/settings"];
    $("addresses").textContent = t("addresses", addresses.join("  ·  "));
    $("https_state").textContent = state.https.until ? t("https_until", state.https.until)
      : state.https.pending ? t("https_pending") : t("https_none");
    renderWallpaper();
    renderScreensaver();
    renderCity();
    renderAlarm();
    renderDashboard();
    renderLocalTube();
    renderKodi();
    renderPrograms();
    renderNas();
  }

  // Values that the TV fetches after the answer (the city by the internet
  // address, Gotify's first answer, the channels that LocalTube TV looks
  // for, an app's lists and status): ask once more, and change only their
  // texts. The fields may hold what an adult is typing.
  function refreshLater() {
    setTimeout(function () {
      if ($("main").hidden) { return; }
      readState().then(function (body) {
        state.city = body.city;
        state.alarm.state = body.alarm.state;
        state.alarm.region = body.alarm.region;
        renderCity();
        renderAlarmNow();
        if (state.localtube && body.localtube) {
          state.localtube.report = body.localtube.report;
          renderChannels();
        }
        renderReports(body.programs);
      }, function () {});
    }, 5000);
  }

  // The weather's city (SCREENSAVER.md § 3a): one choice for the
  // screensaver and the dashboard, on both pages.
  function renderCity() {
    var city = state.city;
    var found = city.list.filter(function (entry) { return entry[0] === city.found; })[0];
    var auto = t("city_auto") + (found ? ": " + found[1] : "");
    document.querySelectorAll("select.city").forEach(function (select) {
      select.replaceChildren.apply(select, [[0, auto]].concat(city.list).map(function (entry) {
        return new Option(entry[1], entry[0], false, entry[0] === city.station);
      }));
    });
    // 0: the address isn't in Ukraine.
    cityStatus(city.station === 0 && city.found === 0 ? t("city_unknown") : "");
  }
  function cityStatus(text) {
    document.querySelectorAll(".city_status").forEach(function (node) { node.textContent = text; });
  }

  // The air alarm (ALARM.md). The TV never tells the token or the key.
  // The regions with their ids in the Ukraine Alarm service.
  var REGIONS = [
    [31, "м. Київ"], [4, "Вінницька область"], [8, "Волинська область"],
    [9, "Дніпропетровська область"], [28, "Донецька область"],
    [10, "Житомирська область"], [11, "Закарпатська область"],
    [12, "Запорізька область"], [13, "Івано-Франківська область"],
    [14, "Київська область"], [15, "Кіровоградська область"],
    [16, "Луганська область"], [27, "Львівська область"],
    [17, "Миколаївська область"], [18, "Одеська область"],
    [19, "Полтавська область"], [5, "Рівненська область"], [20, "Сумська область"],
    [21, "Тернопільська область"], [22, "Харківська область"],
    [23, "Херсонська область"], [3, "Хмельницька область"],
    [24, "Черкаська область"], [26, "Чернівецька область"],
    [25, "Чернігівська область"], [9999, "АР Крим"]
  ];
  function renderAlarm() {
    var source = state.alarm.source;
    $("alarm_from").value = source ? source.from : "none";
    $("alarm_url").value = source && source.url ? source.url : "";
    $("alarm_token").value = $("alarm_key").value = "";
    var region = source && source.region ? source.region : 31;
    $("alarm_region").replaceChildren.apply($("alarm_region"), REGIONS.map(function (entry) {
      return new Option(entry[1], entry[0], false, entry[0] === region);
    }));
    $("rocket_off").hidden = state.service;
    syncAlarm();
    renderAlarmNow();
  }
  // Whether the TV has the secret that the form needs.
  function alarmKept() {
    var source = state.alarm.source;
    var from = $("alarm_from").value;
    return !!source && source.from === from &&
      (from === "direct" || source.url === trimUrl($("alarm_url").value));
  }
  function syncAlarm() {
    var from = $("alarm_from").value;
    var secure = location.protocol === "https:";
    var source = state.alarm.source;
    $("alarm_gotify").hidden = from !== "gotify";
    $("alarm_key_group").hidden = from !== "direct";
    $("alarm_token").disabled = $("alarm_key").disabled = !secure;
    $("alarm_secret_state").textContent = from === "none" ? "" : !secure ? t("alarm_https")
      : alarmKept() ? t("alarm_kept") : from === "direct" ? t("alarm_key_new")
      : source && source.from === "gotify" ? t("alarm_token_again") : t("alarm_token_new");
  }
  function renderAlarmNow() {
    var alarm = state.alarm;
    $("alarm_now").textContent = !alarm.source || alarm.source.from !== "gotify" ? ""
      : t("alarm_state_" + (alarm.state || "wait"), alarm.region);
  }

  // The dashboard app's settings (DASHBOARD.md).
  var SENSORS = ["temperature", "humidity", "air_quality", "voltage", "ups", "grid", "power_off", "power_on"];
  SENSORS.forEach(function (name) {
    var label = document.createElement("label");
    label.className = "field";
    var title = document.createElement("span");
    title.textContent = t("db_" + name);
    var input = document.createElement("input");
    input.type = "text";
    input.id = "db_" + name;
    input.autocomplete = "off";
    input.spellcheck = false;
    label.append(title, input);
    $("db_fields").appendChild(label);
  });
  function renderDashboard() {
    var dashboard = state.dashboard;
    $("dashboard_tab").hidden = !dashboard;
    if (!dashboard) { return; }
    var home = dashboard.home;
    var saver = state.screensaver.weather;
    $("db_on").checked = !!home;
    $("db_url").value = home ? home.url : saver ? saver.url : "";
    $("db_token").value = "";
    $("db_queue").value = home ? home.queue : "";
    SENSORS.forEach(function (name) {
      $("db_" + name).value = home ? home.entities[name].join(", ") : "";
    });
    syncDashboard();
  }
  // The TV also uses the screensaver's token, for the same address.
  function syncDashboard() {
    var secure = location.protocol === "https:";
    var url = trimUrl($("db_url").value);
    var home = state.dashboard.home;
    var saver = state.screensaver.weather;
    var kept = (home && home.url === url) || (saver && saver.token && saver.url === url);
    $("db_home").hidden = !$("db_on").checked;
    $("db_token").disabled = !secure;
    $("db_token_state").textContent = !secure ? t("ss_token_https") : kept ? t("ss_token_kept") : t("ss_token_new");
  }

  // LocalTube TV's profiles (LOCALTUBE_TV.md). `tube.settings` holds the
  // changes of all the profiles until the button saves them.
  var TUBE_SECTIONS = ["home", "shorts", "trending", "kids", "sports", "live", "gaming", "news", "music",
    "channels", "subscriptions", "history", "playlists", "my_videos", "notifications"];
  var TUBE_CHOICES = ["search", "autoplay", "sponsorblock"];
  var tube = { settings: { modes: {}, profiles: {} }, profile: null };
  function option(text, value) { return new Option(text, value); }
  document.querySelectorAll("#page_localtube select.choice").forEach(function (select) {
    select.append(option(t("lt_as_tv"), ""), option(t("lt_on"), "true"), option(t("lt_off"), "false"));
  });
  $("lt_height").append.apply($("lt_height"), [option(t("lt_as_tv"), "")].concat(
    [360, 480, 720, 1080, 1440, 2160].map(function (height) { return option(height + "p", height); })));
  $("lt_speed").append.apply($("lt_speed"), [option(t("lt_as_tv"), "")].concat(
    [75, 100, 125, 150, 175, 200].map(function (speed) { return option(speed / 100 + "×", speed); })));
  TUBE_SECTIONS.forEach(function (name) {
    var label = document.createElement("label");
    var box = document.createElement("input");
    box.type = "checkbox";
    box.value = name;
    var text = document.createElement("span");
    text.textContent = t("lt_s_" + name);
    label.append(box, text);
    var item = document.createElement("li");
    item.append(label);
    $("lt_sections").append(item);
  });

  function renderLocalTube() {
    var shown = state.localtube;
    $("localtube_tab").hidden = !shown;
    if (!shown) { return; }
    var report = shown.report;
    $("lt_app").textContent = report ? t("lt_app", report.app) : t("lt_first");
    tube.settings = JSON.parse(JSON.stringify(shown.settings));
    $("lt_old").hidden = !report || report.version >= 2;
    // An account that signed out keeps its rules until it signs in again.
    var accounts = (report ? report.profiles : []).map(function (profile) {
      var name = profile.name + (profile.detail ? " · " + profile.detail : "");
      return [profile.id, profile.selected ? t("lt_now", name) : name];
    });
    $("lt_modes").replaceChildren.apply($("lt_modes"), accounts.map(function (entry) { return modeRow(entry[0], entry[1]); }));
    $("lt_modes_none").hidden = accounts.length > 0;
    // The app works without an account only until the first one.
    var profiles = accounts.length ? accounts : [["none", t("lt_none")]];
    var known = profiles.some(function (entry) { return entry[0] === tube.profile; });
    if (!known) { tube.profile = profiles[0][0]; }
    fillSelect("lt_profile", profiles, tube.profile);
    syncModes();
    renderRules();
  }

  // A profile and whose session shows it: "adult" (also without a value),
  // "kids", "both" or "hidden".
  function modeRow(id, name) {
    var mode = tube.settings.modes[id] || "adult";
    var row = document.createElement("li");
    row.className = "mode";
    var title = document.createElement("span");
    title.className = "name";
    title.textContent = name;
    row.append(title);
    var boxes = ["adult", "kids"].map(function (who) {
      var label = document.createElement("label");
      var box = document.createElement("input");
      box.type = "checkbox";
      box.checked = mode === who || mode === "both";
      var text = document.createElement("span");
      text.textContent = t("lt_" + who);
      label.append(box, text);
      row.append(label);
      return box;
    });
    row.addEventListener("change", function () {
      tube.settings.modes[id] = boxes[0].checked ? (boxes[1].checked ? "both" : "adult") : (boxes[1].checked ? "kids" : "hidden");
      syncModes();
    });
    return row;
  }
  function syncModes() {
    var modes = ((state.localtube.report || {}).profiles || []).map(function (profile) {
      return tube.settings.modes[profile.id] || "adult";
    });
    function some(who) { return modes.indexOf(who) >= 0 || modes.indexOf("both") >= 0; }
    $("lt_no_adult").hidden = !modes.length || some("adult");
    $("lt_no_kids").hidden = !modes.length || some("kids");
    $("lt_kids_off").hidden = state.kids || !some("kids");
  }
  function fillSelect(id, entries, chosen) {
    $(id).replaceChildren.apply($(id), entries.map(function (entry) { return option(entry[1], entry[0]); }));
    $(id).value = chosen;
  }

  // The form shows the rules of one profile.
  function renderRules() {
    var rules = tube.settings.profiles[tube.profile] || {};
    $("lt_russian").checked = !!rules.hide_russian;
    $("lt_dubbed").checked = rules.hide_dubbed !== false;
    $("lt_unknown").checked = !!rules.hide_unknown;
    $("lt_family").value = rules.family || "";
    ["words", "blocked", "allowed"].forEach(function (name) {
      $("lt_" + name).value = (rules[name] || []).join("\n");
    });
    $("lt_only").checked = !!rules.only_allowed;
    $("lt_shorts").checked = !!rules.hide_shorts;
    TUBE_CHOICES.forEach(function (name) {
      $("lt_" + name).value = rules[name] === undefined ? "" : String(rules[name]);
    });
    $("lt_height").value = rules.max_height || "";
    $("lt_speed").value = rules.speed || "";
    $("lt_sections").querySelectorAll("input").forEach(function (box) {
      box.checked = (rules.hidden_sections || []).indexOf(box.value) < 0;
    });
    syncLocalTube();
    renderChannels();
  }
  function syncLocalTube() { $("lt_russian_more").hidden = !$("lt_russian").checked; }

  // What LocalTube TV found for the saved channels.
  function renderChannels() {
    var rules = (state.localtube.settings.profiles || {})[tube.profile] || {};
    var found = (state.localtube.report || {}).channels || {};
    ["blocked", "allowed"].forEach(function (name) {
      var lines = (rules[name] || []).map(function (key) {
        var channel = found[key];
        var line = document.createElement("li");
        line.textContent = channel ? t("lt_found").replace("{key}", function () { return key; })
          .replace("{name}", function () { return channel.name; })
          : t(channel === null ? "lt_missing" : "lt_waiting", key);
        return line;
      });
      $("lt_" + name + "_state").replaceChildren.apply($("lt_" + name + "_state"), lines);
    });
  }

  // "@name" or a channel's id, from what an adult typed or copied; null if
  // it is neither (is_channel in rusttv-remote).
  function channelKey(text) {
    var match = /^(?:https?:\/\/)?(?:www\.|m\.)?youtube\.com\/(?:channel\/)?([^\/?#]+)/i.exec(text);
    var key = match ? match[1] : text;
    try { key = decodeURIComponent(key); } catch (e) { return null; }
    if (/^UC[\w-]{22}$/.test(key)) { return key; }
    if (!match && key.charAt(0) !== "@") { key = "@" + key; }
    return /^@[\p{L}\p{M}\p{N}_.·-]{1,60}$/u.test(key) ? key : null;
  }

  // Reads the form into the rules of its profile. Returns what is wrong, or
  // nothing.
  function readRules() {
    var rules = {};
    function once(list) {
      return list.filter(function (entry, index) { return list.indexOf(entry) === index; });
    }
    function lines(name) {
      return once($("lt_" + name).value.split("\n").map(function (line) { return line.trim(); }).filter(Boolean));
    }
    if ($("lt_russian").checked) {
      rules.hide_russian = true;
      if ($("lt_unknown").checked) { rules.hide_unknown = true; }
      if (!$("lt_dubbed").checked) { rules.hide_dubbed = false; }
    }
    if ($("lt_family").value) { rules.family = $("lt_family").value; }
    var words = lines("words");
    if (words.length) { rules.words = words; }
    if (words.length > 100 || words.some(function (word) { return word.length > 60; })) { return t("lt_too_many"); }
    var lists = ["blocked", "allowed"];
    for (var i = 0; i < lists.length; i++) {
      var typed = lines(lists[i]);
      var keys = typed.map(channelKey);
      if (keys.indexOf(null) >= 0) { return t("lt_bad_channel", typed[keys.indexOf(null)]); }
      if (keys.length > 100) { return t("lt_too_many"); }
      if (keys.length) { rules[lists[i]] = once(keys); }
    }
    if ($("lt_only").checked) {
      if (!rules.allowed) { return t("lt_no_allowed"); }
      rules.only_allowed = true;
    }
    if ($("lt_shorts").checked) { rules.hide_shorts = true; }
    TUBE_CHOICES.forEach(function (name) {
      if ($("lt_" + name).value) { rules[name] = $("lt_" + name).value === "true"; }
    });
    if ($("lt_height").value) { rules.max_height = Number($("lt_height").value); }
    if ($("lt_speed").value) { rules.speed = Number($("lt_speed").value); }
    var hidden = [];
    $("lt_sections").querySelectorAll("input").forEach(function (box) {
      if (!box.checked) { hidden.push(box.value); }
    });
    if (hidden.length) { rules.hidden_sections = hidden; }
    if (Object.keys(rules).length) {
      tube.settings.profiles[tube.profile] = rules;
    } else {
      delete tube.settings.profiles[tube.profile];
    }
    return "";
  }

  // Kodi's own profiles (PROFILES.md § 9). The TV never tells the lock code.
  function renderKodi() {
    var kodi = state.kodi;
    $("kodi_tab").hidden = !kodi;
    if (!kodi) { return; }
    $("kodi_on").checked = kodi.on;
    $("kodi_kids").value = kodi.kids;
    $("kodi_adult").value = kodi.adult;
    $("kodi_code").value = "";
    syncKodi();
  }
  function syncKodi() {
    var off = !$("kodi_on").checked;
    var secure = location.protocol === "https:";
    $("kodi_kids").disabled = $("kodi_adult").disabled = off;
    $("kodi_code").disabled = off || !secure;
    $("kodi_code_state").textContent = off ? "" : !secure ? t("kodi_code_https")
      : t(state.kodi.code ? "kodi_code_kept" : "kodi_code_none");
  }

  // The apps that bring a form (APPS.md). A form, a list and a status are
  // another app's text: they go to the page as text, never as HTML.
  var appPages = {};
  function own(text) { return (text && (typeof text === "string" ? text : text[lang] || text.en)) || ""; }
  function node(name, text, className) {
    var made = document.createElement(name);
    if (text) { made.textContent = text; }
    if (className) { made.className = className; }
    return made;
  }
  function same(a, b) { return JSON.stringify(a) === JSON.stringify(b); }

  function renderPrograms() {
    var programs = state.programs || [];
    $("programs_none").hidden = programs.length > 0;
    $("programs").replaceChildren.apply($("programs"), programs.map(programRow));
    document.querySelectorAll(".app_page").forEach(function (old) { old.remove(); });
    appPages = {};
    programs.forEach(function (app) {
      if (app.access !== "allowed") { return; }
      var name = "app:" + app.package;
      var tab = node("button", app.label, "plain app_page");
      tab.type = "button";
      tab.setAttribute("data-page", name);
      tab.addEventListener("click", function () { showPage(name); });
      $("programs_tab").before(tab);
      appPages[app.package] = appPage(app, name);
      $("main").append(appPages[app.package].section);
    });
    showPage(shown);
  }

  // An app and its permission.
  function programRow(app) {
    var row = node("li", "", "program");
    var allowed = app.access === "allowed";
    var button = node("button", t(allowed ? "program_forget" : "program_allow"), allowed ? "plain" : "");
    button.type = "button";
    button.addEventListener("click", function () {
      if (allowed && !confirm(t("program_forget_ask", app.label))) { return; }
      var status = $("programs_status");
      call({ op: "app_access", package: app.package, certificate: app.certificate, allow: !allowed })
        .then(load).then(function () {
          status.textContent = allowed ? t("program_forgotten") : t("program_done", app.label);
          if (!allowed) { refreshLater(); }
        }).catch(function (error) { status.textContent = explain(error); });
    });
    row.append(node("span", app.label, "name"), node("code", app.package),
      node("p", t("program_key", app.certificate.slice(0, 16))), node("p", t("program_" + app.access)), button);
    return row;
  }

  // The page of an app that an adult allowed, from its form.
  function appPage(app, name) {
    var page = { app: app, fields: [], section: node("section", "", "app_page") };
    page.section.id = "page_" + name;
    page.section.hidden = true;
    page.report = node("p");
    page.section.append(node("h2", app.label), page.report);
    if (!app.form) {
      page.section.append(node("p", t("app_form_bad", app.error), "status"));
      return page;
    }
    if (app.form.newer) { page.section.append(node("p", t("app_newer"), "status")); }
    page.groups = app.form.sections.map(function (part) {
      var group = node("div", "", "group");
      group.append(node("h2", own(part.title)));
      if (part.hint) { group.append(node("p", own(part.hint))); }
      var fields = part.fields.map(function (field) { return appField(page, field); });
      fields.forEach(function (item) { group.append(item.box); });
      page.fields = page.fields.concat(fields);
      page.section.append(group);
      return { node: group, fields: fields };
    });
    var save = node("button", t("save"));
    save.type = "button";
    save.addEventListener("click", function () { saveApp(page); });
    page.status = node("p", "", "status");
    page.status.setAttribute("role", "status");
    page.section.append(save, page.status);
    page.section.addEventListener("change", function () { syncApp(page); });
    renderReport(page);
    syncApp(page);
    return page;
  }

  // A field: its node, `now` with the value in it (undefined: not set) and
  // `wrong` with what is wrong with that.
  function appField(page, field) {
    var item = { field: field, box: node("div", "", "group") };
    var title = own(field.title);
    var saved = page.app.values[field.key];
    var value = saved === undefined ? field.default : saved;
    item.wrong = function () { return ""; };
    function labelled(input) {
      var label = node("label", "", "field");
      label.append(node("span", title), input);
      item.box.append(label);
      return input;
    }
    function typed(type, text) {
      var input = labelled(document.createElement(type === "lines" ? "textarea" : "input"));
      if (type !== "lines") { input.type = type; }
      input.autocomplete = "off";
      input.spellcheck = false;
      input.value = text === undefined ? "" : text;
      return input;
    }
    // The options, also the ones that were chosen and are not in the list.
    function options(chosen) {
      var list = field.options || (((page.app.report || {}).options || {})[field.options_from] || []);
      var entries = list.map(function (entry) { return [entry.value, own(entry.title)]; });
      chosen.forEach(function (value) {
        var known = entries.some(function (entry) { return entry[0] === value; });
        if (!known) { entries.push([value, t("app_gone", value)]); }
      });
      return entries;
    }
    var input;
    if (field.type === "switch") {
      input = document.createElement("input");
      input.type = "checkbox";
      input.checked = value === true;
      var label = node("label");
      label.append(input, node("span", title));
      item.box.append(label);
      item.now = function () { return input.checked; };
    } else if (field.type === "number") {
      input = typed("number", value);
      input.min = field.min;
      input.max = field.max;
      input.step = field.step || 1;
      input.inputMode = field.min < 0 ? "text" : "numeric";
      item.now = function () { return input.value === "" ? undefined : Number(input.value); };
      item.wrong = function () {
        return input.checkValidity() ? "" : named(field.step > 1 ? "app_bad_step" : "app_bad_number",
          { title: title, min: field.min, max: field.max, step: field.step });
      };
    } else if (field.type === "choice") {
      input = labelled(document.createElement("select"));
      item.now = function () { return input.value || undefined; };
      item.fill = function (chosen) {
        var entries = options(chosen ? [chosen] : []);
        // Without a default the setting can be empty.
        if (field.default === undefined || !chosen) { entries.unshift(["", t("app_not_set")]); }
        input.replaceChildren.apply(input, entries.map(function (entry) { return new Option(entry[1], entry[0]); }));
        input.value = chosen || "";
      };
    } else if (field.type === "choices") {
      input = node("ul");
      item.box.append(node("p", title), input);
      item.now = function () {
        return Array.prototype.map.call(input.querySelectorAll("input:checked"), function (box) { return box.value; });
      };
      item.fill = function (chosen) {
        input.replaceChildren.apply(input, options(chosen || []).map(function (entry) {
          var line = node("li");
          var label = node("label");
          var box = document.createElement("input");
          box.type = "checkbox";
          box.value = entry[0];
          box.checked = (chosen || []).indexOf(entry[0]) >= 0;
          label.append(box, node("span", entry[1]));
          line.append(label);
          return line;
        }));
      };
    } else if (field.type === "lines") {
      input = typed("lines", (value || []).join("\n"));
      input.rows = 4;
      item.now = function () {
        return input.value.split("\n").map(function (line) { return line.trim(); })
          .filter(function (line, index, all) { return line && all.indexOf(line) === index; });
      };
      item.wrong = function () {
        var most = Math.min(field.max || 100, 100);
        var lines = item.now();
        return lines.length > most ? named("app_bad_lines", { title: title, max: most })
          : lines.some(function (line) { return Array.from(line).length > 500; }) ? t("app_bad", title) : "";
      };
    } else if (field.type === "secret") {
      input = typed("password");
      input.disabled = COPY || location.protocol !== "https:";
      item.kept = page.app.secrets.indexOf(field.key) >= 0;
      item.box.append(node("p", COPY ? t("copy_secret") : input.disabled ? t("alarm_https") : item.kept ? t("alarm_kept") : ""));
      if (item.kept && !COPY) {
        item.erase = document.createElement("input");
        item.erase.type = "checkbox";
        var erase = node("label");
        erase.append(item.erase, node("span", t("app_erase")));
        item.box.append(erase);
      }
      item.secret = function () { return input.value.trim(); };
      item.now = function () { return undefined; };
    } else if (field.type === "unknown") {
      item.box.append(node("p", t("app_unknown", title)));
      item.now = function () { return undefined; };
    } else {
      input = typed(field.type === "time" ? "time" : "text", value);
      if (field.type === "url") { input.placeholder = "http://nas.example.lan"; }
      item.now = function () { return input.value.trim() || undefined; };
      item.wrong = function () {
        var text = item.now();
        if (text === undefined) { return ""; }
        if (field.type === "url") { return webUrl(text) ? "" : t("ss_bad_url", text); }
        return Array.from(text).length > Math.min(field.max || 500, 500) ? t("app_bad", title) : "";
      };
    }
    if (item.fill) {
      item.none = node("p", t("app_no_list"));
      item.box.append(item.none);
      item.fill(value);
    }
    if (field.hint) { item.box.append(node("p", own(field.hint))); }
    return item;
  }

  // Shows the fields whose "if" holds.
  function syncApp(page) {
    var earlier = {};
    page.fields.forEach(function (item) {
      var rule = item.field["if"];
      var other = rule && earlier[rule.key];
      item.shown = !other || other.field.type === "unknown" || (other.shown && same(other.now(), rule.is));
      item.box.hidden = !item.shown;
      earlier[item.field.key] = item;
    });
    page.groups.forEach(function (group) {
      group.node.hidden = !group.fields.some(function (item) { return item.shown; });
    });
  }

  // What the app said last: its status and its lists.
  function renderReport(page) {
    var report = page.app.report;
    page.report.textContent = report ? report.status : "";
    page.fields.forEach(function (item) {
      if (!item.fill) { return; }
      item.fill(item.now());
      item.none.hidden = !!item.field.options || !!(report && report.options[item.field.options_from]);
    });
  }
  function renderReports(programs) {
    (programs || []).forEach(function (app) {
      var page = appPages[app.package];
      if (!page || !app.report || same(page.app.report, app.report)) { return; }
      page.app.report = app.report;
      renderReport(page);
    });
  }

  function saveApp(page) {
    var app = page.app;
    var request = { op: "app", package: app.package, values: {}, secrets: {} };
    for (var i = 0; i < page.fields.length; i++) {
      var item = page.fields[i];
      var key = item.field.key;
      if (item.secret) {
        if (item.secret()) { request.secrets[key] = item.secret(); }
        else if (item.erase && item.erase.checked) { request.secrets[key] = null; }
      } else if (!item.shown) {
        // A hidden field keeps what the TV has.
        if (app.values[key] !== undefined) { request.values[key] = app.values[key]; }
      } else {
        var wrong = item.wrong();
        if (wrong) { page.status.textContent = wrong; return; }
        var value = item.now();
        // The TV has only what differs from the form. No default: empty.
        var usual = item.field.default === undefined && Array.isArray(value) ? [] : item.field.default;
        if (value !== undefined && !same(value, usual)) { request.values[key] = value; }
      }
    }
    // The TV's limit for a request (MAX_BODY).
    if (new Blob([JSON.stringify(request)]).size > 24 * 1024) { page.status.textContent = t("app_too_long"); return; }
    call(request).then(load).then(function () {
      var fresh = appPages[app.package];
      if (fresh && fresh.status) { fresh.status.textContent = t("saved"); }
      refreshLater();
    }).catch(function (error) {
      var bad = page.fields.filter(function (item) { return item.field.key === error.key; })[0];
      page.status.textContent = bad ? t("app_bad", own(bad.field.title)) : explain(error);
    });
  }

  // The TV's rules for an address the screensaver fetches (is_web_url in
  // rusttv-remote): http(s), no spaces or user name, plain http only to .lan.
  function webUrl(text) {
    var match = /^(https?):\/\/([^\/?#]*)/.exec(text);
    if (!match || text.length > 2048 || /[\s\u0000-\u001f\u007f]/.test(text)) { return false; }
    var authority = match[2];
    if (authority.indexOf("@") >= 0) { return false; }
    var host = authority.charAt(0) === "["
      ? authority.slice(0, authority.indexOf("]") + 1)
      : authority.split(":")[0];
    return host !== "" && (match[1] === "https" || host === "lan" || /\.lan$/.test(host));
  }
  var ENTITY = /^[a-z_]+\.[a-z0-9_]+$/;
  function trimUrl(text) { return text.trim().replace(/\/+$/, ""); }

  // Home's background (WALLPAPER.md): one form for the adult's Home and one
  // for the kids'. Each change goes to the TV at once.
  var LOOKS = [["wp_adult", "adult", 0], ["wp_kids", "kids", 1]];
  var HOURS = [1, 3, 6, 12, 24, 0];
  function hoursLabel(hours) {
    return hours === 0 ? t("wp_never") : hours === 1 ? t("wp_hour")
      : hours === 24 ? t("wp_day") : t("wp_every", hours);
  }

  // A select with a caption above it; `choose` gets the new value.
  function choice(title, options, value, choose) {
    var label = document.createElement("label");
    label.className = "field";
    var text = document.createElement("span");
    text.textContent = title;
    var select = document.createElement("select");
    options.forEach(function (option) {
      var item = new Option(option[1], option[0], false, option[0] === value);
      item.disabled = !!option[2];
      select.appendChild(item);
    });
    select.addEventListener("change", function () { choose(select.value); });
    label.append(text, select);
    return label;
  }

  function renderWallpaper() {
    var kids = state.wallpaper.kids;
    $("wp_kids_own").checked = !!kids;
    $("wp_kids").hidden = !kids;
    LOOKS.forEach(function (entry) {
      var look = state.wallpaper[entry[1]];
      $(entry[0]).replaceChildren.apply($(entry[0]), look ? lookForm(entry[1], entry[2], look) : []);
    });
  }

  // The first value of each kind.
  function firstLook(kind) {
    if (kind === "colour") { return { kind: kind, colour: state.wallpaper.colours[0][0] }; }
    if (kind === "photo") { return { kind: kind, source: "ambient", hours: 3, dim: "medium", blur: false }; }
    return { kind: "glow" };
  }

  function lookForm(who, index, look) {
    function change(values) {
      saveWallpaper(who, Object.assign({}, look, values));
    }
    var kinds = [["glow", t("wp_glow")], ["colour", t("wp_colour")]];
    // Null: this TV can't get photos.
    if (state.wallpaper.states[index] !== null || look.kind === "photo") { kinds.push(["photo", t("wp_photo")]); }
    var form = [choice(t("wp_kind"), kinds, look.kind, function (kind) { saveWallpaper(who, firstLook(kind)); })];
    if (look.kind === "colour") {
      var colours = document.createElement("div");
      colours.className = "colours";
      state.wallpaper.colours.forEach(function (entry) {
        var button = document.createElement("button");
        button.type = "button";
        button.style.background = "linear-gradient(135deg, " + entry[1] + ", " + entry[2] + ")";
        button.textContent = t("wp_colours")[entry[0]] || entry[0];
        button.setAttribute("aria-pressed", String(entry[0] === look.colour));
        button.addEventListener("click", function () { change({ colour: entry[0] }); });
        colours.appendChild(button);
      });
      form.push(colours);
    }
    if (look.kind === "photo") {
      var lists = state.screensaver.lists;
      var sources = [["ambient", t("wp_ambient")]];
      if (lists.length !== 1 || look.source === "lists") { sources.push(["lists", t("wp_lists"), !lists.length]); }
      lists.forEach(function (url) { sources.push([url, url]); });
      if (!sources.some(function (source) { return source[0] === look.source; })) {
        sources.push([look.source, look.source]);
      }
      form.push(choice(t("wp_source"), sources, look.source, function (source) { change({ source: source }); }));
      if (!lists.length) {
        var hint = document.createElement("p");
        hint.textContent = t("wp_no_lists");
        form.push(hint);
      }
      var hours = HOURS.indexOf(look.hours) < 0 ? [look.hours].concat(HOURS) : HOURS;
      form.push(choice(t("wp_hours"), hours.map(function (value) { return [String(value), hoursLabel(value)]; }),
        String(look.hours), function (value) { change({ hours: Number(value) }); }));
      form.push(choice(t("wp_dim"), ["light", "medium", "strong"].map(function (dim) { return [dim, t("wp_" + dim)]; }),
        look.dim, function (dim) { change({ dim: dim }); }));
      var blur = document.createElement("label");
      var box = field("checkbox", t("wp_blur"), look.blur);
      box.addEventListener("change", function () { change({ blur: box.checked }); });
      var text = document.createElement("span");
      text.textContent = t("wp_blur");
      blur.append(box, text);
      var next = document.createElement("button");
      next.type = "button";
      next.textContent = t("wp_next");
      next.setAttribute("data-tv", "");
      next.addEventListener("click", function () { askWallpaper({ op: "wallpaper_next", kids: who === "kids" }); });
      var now = document.createElement("p");
      now.id = "wp_now_" + who;
      form.push(blur, next, now);
      photoNow(now, index);
    }
    return form;
  }

  // Where the photo is: on its way, not there, or its time.
  function photoNow(node, index) {
    var status = state.wallpaper.states[index];
    var taken = state.wallpaper.taken[index];
    node.textContent = status ? t("wp_" + status)
      : taken ? t("wp_taken", new Date(taken * 1000).toLocaleString()) : "";
  }

  function saveWallpaper(who, look) {
    var request = { op: "wallpaper", adult: state.wallpaper.adult, kids: state.wallpaper.kids };
    request[who] = look;
    askWallpaper(request);
  }
  // Sends the change and shows the TV's state after it, only on this page:
  // the other pages may hold what an adult is typing.
  function askWallpaper(request) {
    call(request).then(readWallpaper).then(function () {
      renderWallpaper();
      $("wp_status").textContent = request.op === "wallpaper" ? t("saved") : "";
      followPhoto(30);
    }).catch(function (error) {
      renderWallpaper();
      $("wp_status").textContent = explain(error);
    });
  }
  function readWallpaper() {
    return readState().then(function (body) { state.wallpaper = body.wallpaper; });
  }
  // Asks again while the TV gets a photo: at most a minute.
  var followed = null;
  function followPhoto(times) {
    clearTimeout(followed);
    if (!times || state.wallpaper.states.indexOf("busy") < 0) { return; }
    followed = setTimeout(function () {
      if ($("main").hidden) { return; }
      readWallpaper().then(function () {
        LOOKS.forEach(function (entry) {
          var now = $("wp_now_" + entry[1]);
          if (now) { photoNow(now, entry[2]); }
        });
        followPhoto(times - 1);
      }, function () {});
    }, 2000);
  }
  $("wp_kids_own").addEventListener("change", function () {
    // It starts as the adult's.
    saveWallpaper("kids", $("wp_kids_own").checked ? state.wallpaper.adult : null);
  });

  function renderScreensaver() {
    var saver = state.screensaver;
    var weather = saver.weather;
    $("ss_animation").value = saver.pan_zoom ? "pan_zoom" : "fade";
    $("ss_interval").value = saver.interval_s;
    $("ss_clock").checked = saver.clock;
    $("ss_date").checked = saver.date;
    $("ss_ambient").checked = saver.ambient;
    $("ss_lists").value = saver.lists.join("\n");
    $("ss_weather").value = weather ? "home" : saver.meteo ? "meteo" : "none";
    $("ss_ha_url").value = weather ? weather.url : "";
    $("ss_entity").value = weather ? weather.weather : "";
    $("ss_temperature").value = weather && weather.temperature ? weather.temperature : "";
    $("ss_token").value = "";
    syncWeather();
    renderDream();
  }

  // The TV's screensaver (SCREENSAVER.md § 4a): which one is chosen, and
  // one button to choose RustTV's or put the one before it back.
  function renderDream() {
    var dream = state.dream || {};
    $("ss_tv_state").textContent = !dream.readable ? t("ss_tv_unknown")
      : dream.ours ? t("ss_tv_ours")
      : dream.back ? t("copy_dream_back")
      : dream.components ? t("ss_tv_other", dream.components) : t("ss_tv_default");
    $("ss_tv_off").hidden = dream.enabled !== false;
    $("ss_tv_grant").hidden = !!dream.grant;
    $("ss_tv").hidden = !dream.grant || !dream.readable;
    $("ss_tv").textContent = t(dream.ours ? "ss_tv_back" : "ss_tv_on");
    renderAfter(dream);
  }

  // The idle time before the screensaver (SCREENSAVER.md § 4b): these
  // choices, and the TV's own time when it is another one.
  var AFTER_S = [60, 90, 120, 180, 300, 600, 900, 1800];
  function afterLabel(ms) {
    if (ms >= 24 * 3600 * 1000) { return t("ss_after_never"); }
    var seconds = Math.round(ms / 1000);
    var parts = [];
    if (seconds >= 60) { parts.push(t("ss_after_min", Math.floor(seconds / 60))); }
    if (seconds % 60) { parts.push(t("ss_after_sec", seconds % 60)); }
    return parts.join(" ");
  }
  function renderAfter(dream) {
    var now = dream.after_ms;
    $("ss_after_row").hidden = !dream.grant || !dream.readable || now == null;
    if (now == null) { return; }
    var times = AFTER_S.map(function (seconds) { return seconds * 1000; });
    if (times.indexOf(now) < 0) { times.push(now); }
    times.sort(function (a, b) { return a - b; });
    $("ss_after").replaceChildren.apply($("ss_after"), times.map(function (ms) {
      return new Option(afterLabel(ms), ms, false, ms === now);
    }));
  }

  // The fields of the chosen source; the token only over https, and the TV
  // keeps its token only for the same address.
  function syncWeather() {
    var source = $("ss_weather").value;
    var secure = location.protocol === "https:";
    $("ss_meteo").hidden = source !== "meteo";
    $("ss_home").hidden = source !== "home";
    $("ss_token").disabled = !secure;
    var weather = state && state.screensaver.weather;
    var stored = !!(weather && weather.token);
    var kept = stored && trimUrl($("ss_ha_url").value) === weather.url;
    $("ss_token_state").textContent = COPY ? (kept ? "" : t("copy_token")) : !secure ? t("ss_token_https")
      : kept ? t("ss_token_kept") : stored ? t("ss_token_again") : t("ss_token_new");
  }

  // The page's address by name over HTTPS, as the home certificate names it.
  function httpsAddress() {
    var port = state.secure_port ? ":" + state.secure_port : "";
    return "https://" + state.name + ".lan" + port + "/settings";
  }

  function load() {
    return readState().then(function (body) {
      state = body;
      $("login").hidden = true;
      $("main").hidden = false;
      render();
      if (state.city.station === 0 && state.city.found === null) { refreshLater(); }
    });
  }

  $("login").addEventListener("submit", function (event) {
    event.preventDefault();
    $("login_status").textContent = "";
    call({ op: "login", pin: $("pin").value }).then(load, function (error) {
      $("login_status").textContent = explain(error);
      $("pin").value = "";
    });
  });

  document.querySelectorAll("[data-page]").forEach(function (button) {
    button.addEventListener("click", function () {
      var name = button.getAttribute("data-page");
      showPage(name);
      if (name === "kids") {
        $("lock_status").textContent = "";
        readToday().catch(function () {});
      }
    });
  });

  $("logout").addEventListener("click", function () {
    call({ op: "logout" }).then(function () { showLogin(""); }, function () { showLogin(""); });
  });

  $("copy_monday").addEventListener("click", function () {
    var rows = $("days").children;
    if (!rows.length) { return; }
    var first = rows[0];
    for (var i = 1; i < rows.length; i++) {
      ["minutes", "from", "until"].forEach(function (name) {
        rows[i].querySelector("." + name).value = first.querySelector("." + name).value;
      });
      rows[i].querySelector(".on").checked = first.querySelector(".on").checked;
      sync(rows[i]);
    }
    $("kids_status").textContent = t("copied");
  });

  $("kids_save").addEventListener("click", function () {
    var apps = [];
    $("apps").querySelectorAll("input:checked").forEach(function (box) { apps.push(box.value); });
    var days = [];
    var rows = $("days").children;
    for (var i = 0; i < rows.length; i++) {
      var minutes = Number(rows[i].querySelector(".minutes").value || 0);
      var hours = null;
      if (rows[i].querySelector(".on").checked) {
        hours = [minutesOf(rows[i].querySelector(".from").value), minutesOf(rows[i].querySelector(".until").value)];
      }
      var fine = Number.isInteger(minutes) && minutes >= 0 && minutes <= 24 * 60 &&
        (!hours || (hours[0] !== null && hours[1] !== null && hours[0] !== hours[1]));
      if (!fine) {
        $("kids_status").textContent = t("bad_time", t("days")[i]);
        return;
      }
      days.push({ minutes: minutes, hours: hours });
    }
    var signs = [];
    rows = $("signs").children;
    for (var j = 0; j < rows.length; j++) {
      var times = rows[j].querySelector(".times").valueAsNumber;
      var seconds = rows[j].querySelector(".seconds").valueAsNumber;
      if (!Number.isInteger(times) || !Number.isInteger(seconds) || seconds < 1 || seconds > SIGN_SECONDS[j] ||
        times < 0 || times > 3 * seconds) {
        $("kids_status").textContent = named("sign_bad", { name: t("signs")[j], seconds: SIGN_SECONDS[j] });
        return;
      }
      signs.push({ times: times, seconds: seconds });
    }
    // Without the 7 days or the 3 signs the TV keeps those that it has.
    call({ op: "kids", on: $("kids_on").checked, apps: apps, smarttube: $("smarttube").checked,
      days: days.length === 7 ? days : undefined, signs: signs.length === 3 ? signs : undefined })
      .then(function () { $("kids_status").textContent = t("saved"); return load(); },
        function (error) { $("kids_status").textContent = explain(error); });
  });

  $("name_save").addEventListener("click", function () {
    call({ op: "name", name: $("name").value.trim().toLowerCase() })
      .then(function () { $("network_status").textContent = t("saved"); return load(); },
        function (error) { $("network_status").textContent = explain(error); });
  });

  $("csr").addEventListener("click", function () {
    call({ op: "csr" }).then(function (body) {
      var link = document.createElement("a");
      link.href = URL.createObjectURL(new Blob([body.csr], { type: "application/pkcs10" }));
      link.download = state.name + ".lan.csr";
      document.body.appendChild(link);
      link.click();
      link.remove();
      return load();
    }, function (error) { $("network_status").textContent = explain(error); });
  });

  $("crt_install").addEventListener("click", function () {
    var file = $("crt").files[0];
    if (!file) { return; }
    file.text().then(function (pem) {
      return call({ op: "certificate", pem: pem });
    }).then(function () {
      $("network_status").textContent = t("installed");
      return load().then(function () {
        // Put the address next to the message, as a link.
        var link = document.createElement("a");
        link.href = httpsAddress();
        link.textContent = link.href;
        $("network_status").append(" ", link);
      });
    }, function (error) { $("network_status").textContent = explain(error); });
  });

  $("ss_tv").addEventListener("click", function () {
    var status = $("ss_tv_status");
    status.textContent = "";
    call({ op: "dream", on: !(state.dream && state.dream.ours) })
      .then(function () { status.textContent = t("ss_tv_done"); return load(); },
        // The TV may have changed in between: show what it has now.
        function (error) { status.textContent = explain(error); return load().catch(function () {}); });
  });

  $("ss_after").addEventListener("change", function () {
    var status = $("ss_tv_status");
    var now = state.dream.after_ms;
    var chosen = Number($("ss_after").value);
    status.textContent = "";
    // The TV's own time is in the list only as the time now.
    if (chosen === now) { return; }
    call({ op: "dream_after", seconds: chosen / 1000 })
      .then(function () {
        state.dream.after_ms = chosen;
        renderAfter(state.dream);
        status.textContent = t("ss_tv_done");
        if (COPY) { readState().catch(function () {}); }
      },
        function (error) { renderAfter(state.dream); status.textContent = explain(error); });
  });

  $("kodi_on").addEventListener("change", syncKodi);
  $("kodi_save").addEventListener("click", function () {
    var status = $("kodi_status");
    var request = { op: "kodi", on: $("kodi_on").checked };
    if (request.on) {
      request.adult = $("kodi_adult").value.trim();
      request.kids = $("kodi_kids").value.trim();
      if (!request.adult || !request.kids || request.adult.toLowerCase() === request.kids.toLowerCase()) {
        status.textContent = t("kodi_bad_names");
        return;
      }
      if ($("kodi_code").value) { request.code = $("kodi_code").value; }
    }
    call(request).then(function () { status.textContent = t("saved"); return load(); },
      function (error) { status.textContent = explain(error); });
  });

  $("ss_weather").addEventListener("change", syncWeather);
  $("ss_ha_url").addEventListener("input", syncWeather);

  $("ss_save").addEventListener("click", function () {
    var status = $("ss_status");
    function refuse(text) { status.textContent = text; }
    var interval = Number($("ss_interval").value);
    if (!Number.isInteger(interval) || interval < 5 || interval > 600) { return refuse(t("ss_bad_interval")); }
    var lists = $("ss_lists").value.split("\n").map(function (line) { return line.trim(); })
      .filter(function (line) { return line !== ""; });
    if (lists.length > 8) { return refuse(t("ss_too_many")); }
    for (var i = 0; i < lists.length; i++) {
      if (!webUrl(lists[i])) { return refuse(t("ss_bad_url", lists[i])); }
    }
    var weather = null;
    if ($("ss_weather").value === "home") {
      var url = trimUrl($("ss_ha_url").value);
      var entity = $("ss_entity").value.trim();
      var temperature = $("ss_temperature").value.trim();
      var token = $("ss_token").value.trim();
      if (!webUrl(url)) { return refuse(t("ss_bad_url", url || "—")); }
      if (!ENTITY.test(entity)) { return refuse(t("ss_bad_entity", entity || "—")); }
      if (temperature && !ENTITY.test(temperature)) { return refuse(t("ss_bad_entity", temperature)); }
      if (/\s/.test(token)) { return refuse(t("ss_bad_token")); }
      var old = state.screensaver.weather;
      if (COPY && !(old && old.token && old.url === url)) { return refuse(t("copy_token")); }
      weather = { url: url, weather: entity };
      if (temperature) { weather.temperature = temperature; }
      if (token) { weather.token = token; }
    }
    call({ op: "screensaver", interval_s: interval, pan_zoom: $("ss_animation").value === "pan_zoom",
      ambient: $("ss_ambient").checked, clock: $("ss_clock").checked, date: $("ss_date").checked,
      lists: lists, weather: weather, meteo: $("ss_weather").value === "meteo" })
      .then(function () { status.textContent = t("saved"); return load(); },
        function (error) { status.textContent = explain(error); });
  });

  // The city applies at once.
  document.querySelectorAll("select.city").forEach(function (select) {
    select.addEventListener("change", function () {
      call({ op: "city", station: Number(select.value) }).then(load).then(function () {
        cityStatus(t("saved"));
        if (state.city.station === 0) { refreshLater(); }
      }).catch(function (error) { renderCity(); cityStatus(explain(error)); });
    });
  });

  $("alarm_from").addEventListener("change", syncAlarm);
  $("alarm_url").addEventListener("input", syncAlarm);
  $("alarm_save").addEventListener("click", function () {
    var status = $("alarm_status");
    var from = $("alarm_from").value;
    var secret = $(from === "direct" ? "alarm_key" : "alarm_token").value.trim();
    var source = null;
    if (from !== "none") {
      source = { from: from };
      if (from === "gotify") {
        source.url = trimUrl($("alarm_url").value);
        if (!webUrl(source.url)) { status.textContent = t("ss_bad_url", source.url || "—"); return; }
      } else {
        source.region = Number($("alarm_region").value);
      }
      if (/\s/.test(secret)) { status.textContent = t("ss_bad_token"); return; }
      if (secret) { source[from === "direct" ? "key" : "token"] = secret; }
      else if (!alarmKept()) { status.textContent = t("alarm_need"); return; }
    }
    call({ op: "alarm", source: source })
      .then(function () { status.textContent = t("saved"); return load(); })
      .then(refreshLater)
      .catch(function (error) { status.textContent = explain(error); });
  });
  $("rocket_test").addEventListener("click", function () {
    call({ op: "alarm_test" }).then(function () { $("rocket_status").textContent = t("rocket_shown"); },
      function (error) { $("rocket_status").textContent = explain(error); });
  });

  $("db_on").addEventListener("change", syncDashboard);
  $("db_url").addEventListener("input", syncDashboard);
  $("db_save").addEventListener("click", function () {
    var status = $("db_status");
    var home = null;
    if ($("db_on").checked) {
      var url = trimUrl($("db_url").value);
      var token = $("db_token").value.trim();
      if (!webUrl(url)) { status.textContent = t("ss_bad_url", url || "—"); return; }
      if (/\s/.test(token)) { status.textContent = t("ss_bad_token"); return; }
      home = { url: url, queue: $("db_queue").value.trim(), entities: {} };
      if (token) { home.token = token; }
      for (var i = 0; i < SENSORS.length; i++) {
        var ids = $("db_" + SENSORS[i]).value.split(/[\s,;]+/).filter(Boolean);
        var bad = ids.filter(function (id) { return !ENTITY.test(id); })[0];
        if (bad) { status.textContent = t("ss_bad_entity", bad); return; }
        if (ids.length > 4) { status.textContent = t("db_too_many"); return; }
        home.entities[SENSORS[i]] = ids;
      }
    }
    call({ op: "dashboard", home: home })
      .then(function () { status.textContent = t("saved"); return load(); })
      .catch(function (error) { status.textContent = explain(error); });
  });

  $("lt_russian").addEventListener("change", syncLocalTube);
  $("lt_profile").addEventListener("change", function () {
    var wrong = readRules();
    $("lt_status").textContent = wrong;
    if (wrong) {
      $("lt_profile").value = tube.profile;
      return;
    }
    tube.profile = $("lt_profile").value;
    renderRules();
  });
  $("lt_save").addEventListener("click", function () {
    var status = $("lt_status");
    var wrong = readRules();
    if (wrong) { status.textContent = wrong; return; }
    var request = { op: "localtube", modes: tube.settings.modes, profiles: tube.settings.profiles };
    // The TV's limit for a request (MAX_BODY).
    if (new Blob([JSON.stringify(request)]).size > 24 * 1024) { status.textContent = t("lt_too_long"); return; }
    call(request)
      .then(function () { status.textContent = t("saved"); return load(); })
      .then(refreshLater)
      .catch(function (error) { status.textContent = explain(error); });
  });

  showPage("kids");
  load().catch(function () { showLogin(""); });
})();
