// The page behind a link of the kids' letter (PROFILES.md § 2c):
// /more/<code>/<minutes>, or /more/<code>/no to refuse. A GET changes nothing,
// because a mail program can read a link by itself. This script sends the
// request that adds the time or refuses.
(function () {
  "use strict";
  var TEXTS = {
    en: {
      title: "RustTV: more time for the kids",
      adding: "Adding {} min…",
      added: "Added {} min. On the TV: OK on Kids.",
      refusing: "Refusing…",
      refused: "Refused. The TV tells the kids. They can ask again in 5 minutes.",
      again: "Try again",
      old: "This link was used already, or it is from another day. Open the newest letter.",
      kids_off: "The kids' profile is off on the TV.",
      storage: "The TV couldn't save it. Nothing changed.",
      silent: "The TV doesn't answer. Is it on, and is this phone in the home network or the VPN?"
    },
    uk: {
      title: "RustTV: ще час для дітей",
      adding: "Додаю {} хв…",
      added: "Додано {} хв. На телевізорі: OK на «Дитячий».",
      refusing: "Відмовляю…",
      refused: "Відмовлено. Телевізор скаже про це дітям. Знову попросити вони зможуть через 5 хвилин.",
      again: "Спробувати ще раз",
      old: "Це посилання вже спрацювало або воно за інший день. Відкрийте найновіший лист.",
      kids_off: "Дитячий профіль на телевізорі вимкнено.",
      storage: "Телевізор не зміг це зберегти. Нічого не змінилося.",
      silent: "Телевізор не відповідає. Він увімкнений, а телефон — у домашній мережі або VPN?"
    }
  };
  var texts = /^uk\b/i.test(navigator.language || "") ? TEXTS.uk : TEXTS.en;
  var minutes = location.pathname.split("/").pop();
  var refuses = minutes === "no";
  var status = document.getElementById("status");
  var again = document.getElementById("again");

  function show(key, retry) {
    status.textContent = texts[key].replace("{}", minutes);
    again.hidden = !retry;
  }

  function send() {
    show(refuses ? "refusing" : "adding", false);
    fetch(location.pathname, {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-RustTV": "settings" },
      body: "{}"
    }).then(function (response) {
      if (response.ok) { show(refuses ? "refused" : "added", false); return null; }
      return response.json().then(function (body) {
        var known = body.error === "old" || body.error === "kids_off" || body.error === "storage";
        show(known ? body.error : "silent", body.error !== "old");
      });
    }).catch(function () { show("silent", true); });
  }

  document.documentElement.lang = texts === TEXTS.uk ? "uk" : "en";
  document.getElementById("title").textContent = texts.title;
  again.textContent = texts.again;
  again.addEventListener("click", send);
  send();
})();
