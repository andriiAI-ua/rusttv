// RustTV settings in a browser (PROFILES.md § 8): sign in with the adult
// PIN, the kids' profile, the TV's name, its HTTPS certificate, the photo
// screensaver (SCREENSAVER.md § 3), the air alarm (ALARM.md) and the
// dashboard app (DASHBOARD.md). Every request goes to POST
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
      today_none: "No limit and no hours today: the time isn't counted.",
      today: "Today: used {used}, left {left}.", h: "h", min: "min",
      service_off: "The RustTV Pointer accessibility service is off on the TV: the kids' time ends only while RustTV is in front. Turn it on on the TV: the RustTV Remote tile on Home, Pointer in other apps.",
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
      db_queue: "Label over the power, such as the outage queue (optional)",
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
      today_none: "Сьогодні ні ліміту, ні годин: час не рахується.",
      today: "Сьогодні: використано {used}, залишилось {left}.", h: "год", min: "хв",
      service_off: "Служба спеціальних можливостей RustTV Pointer на телевізорі вимкнена: час дітей закінчується лише тоді, коли на екрані RustTV. Увімкніть її на телевізорі: плитка RustTV Remote на Home, «Вказівник в інших застосунках».",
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
      db_queue: "Підпис біля світла, як-от черга відключень (необов'язково)",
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
      error: "Не вдалося ({})."
    }
  };
  var lang = /^uk\b/i.test(navigator.language || "") ? "uk" : "en";
  function t(key, value) {
    var text = TEXTS[lang][key] || TEXTS.en[key] || key;
    return value === undefined ? text : text.replace("{}", value);
  }
  function $(id) { return document.getElementById(id); }

  // A time span, as "1 h 30 min".
  function span(ms) {
    var minutes = Math.ceil((ms || 0) / 60000);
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

  function explain(error) {
    var code = (error && error.error) || "busy";
    if (code === "wrong") { return t("wrong", error.left); }
    if (code === "locked") { return t("locked", Math.ceil((error.ms || 0) / 60000)); }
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

  function showPage(name) {
    ["kids", "network", "screensaver", "alarm", "dashboard", "kodi"].forEach(function (page) {
      $("page_" + page).hidden = page !== name;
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

  function render() {
    $("kids_on").checked = state.kids;
    renderDays();
    var counted = state.left_ms !== null && state.left_ms !== undefined;
    $("today").textContent = counted
      ? t("today").replace("{used}", span(state.used_ms)).replace("{left}", span(state.left_ms))
      : t("today_none");
    $("service_off").hidden = !counted || state.service;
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
    renderScreensaver();
    renderCity();
    renderAlarm();
    renderDashboard();
    renderKodi();
  }

  // Values that the TV fetches after the answer (the city by the internet
  // address, Gotify's first answer): ask once more, and change only their
  // texts. The fields may hold what an adult is typing.
  function refreshLater() {
    setTimeout(function () {
      if ($("main").hidden) { return; }
      call({ op: "state" }).then(function (body) {
        state.city = body.city;
        state.alarm.state = body.alarm.state;
        state.alarm.region = body.alarm.region;
        renderCity();
        renderAlarmNow();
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
    $("ss_token_state").textContent = !secure ? t("ss_token_https")
      : kept ? t("ss_token_kept") : stored ? t("ss_token_again") : t("ss_token_new");
  }

  // The page's address by name over HTTPS, as the home certificate names it.
  function httpsAddress() {
    var port = state.secure_port ? ":" + state.secure_port : "";
    return "https://" + state.name + ".lan" + port + "/settings";
  }

  function load() {
    return call({ op: "state" }).then(function (body) {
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
    button.addEventListener("click", function () { showPage(button.getAttribute("data-page")); });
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
    // Without the 7 days the TV keeps the limits it has.
    call({ op: "kids", on: $("kids_on").checked, apps: apps, smarttube: $("smarttube").checked,
      days: days.length === 7 ? days : undefined })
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
      .then(function () { state.dream.after_ms = chosen; renderAfter(state.dream); status.textContent = t("ss_tv_done"); },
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

  showPage("kids");
  load().catch(function () { showLogin(""); });
})();
