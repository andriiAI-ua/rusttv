// The page behind a link of the kids' letter (PROFILES.md § 2c):
// /more/<code>/<minutes>. A GET changes nothing, because a mail program can
// read a link by itself. This script sends the request that adds the time.
(function () {
  "use strict";
  var TEXTS = {
    en: {
      title: "RustTV: more time for the kids",
      adding: "Adding {} min…",
      added: "Added {} min. On the TV: OK on Kids.",
      again: "Try again",
      old: "This link was used already, or it is from another day. Open the newest letter.",
      kids_off: "The kids' profile is off on the TV.",
      storage: "The TV couldn't save it. Nothing was added.",
      silent: "The TV doesn't answer. Is it on, and is this phone in the home network or the VPN?"
    },
    uk: {
      title: "RustTV: ще час для дітей",
      adding: "Додаю {} хв…",
      added: "Додано {} хв. На телевізорі: OK на «Дитячий».",
      again: "Спробувати ще раз",
      old: "Це посилання вже спрацювало або воно за інший день. Відкрийте найновіший лист.",
      kids_off: "Дитячий профіль на телевізорі вимкнено.",
      storage: "Телевізор не зміг це зберегти. Час не додано.",
      silent: "Телевізор не відповідає. Він увімкнений, а телефон — у домашній мережі або VPN?"
    }
  };
  var texts = /^uk\b/i.test(navigator.language || "") ? TEXTS.uk : TEXTS.en;
  var minutes = location.pathname.split("/").pop();
  var status = document.getElementById("status");
  var again = document.getElementById("again");

  function show(key, retry) {
    status.textContent = texts[key].replace("{}", minutes);
    again.hidden = !retry;
  }

  function add() {
    show("adding", false);
    fetch(location.pathname, {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-RustTV": "settings" },
      body: "{}"
    }).then(function (response) {
      if (response.ok) { show("added", false); return null; }
      return response.json().then(function (body) {
        var known = body.error === "old" || body.error === "kids_off" || body.error === "storage";
        show(known ? body.error : "silent", body.error !== "old");
      });
    }).catch(function () { show("silent", true); });
  }

  document.documentElement.lang = texts === TEXTS.uk ? "uk" : "en";
  document.getElementById("title").textContent = texts.title;
  again.textContent = texts.again;
  again.addEventListener("click", add);
  add();
})();
