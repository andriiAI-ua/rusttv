// RustTV settings in a browser (PROFILES.md § 8): sign in with the adult
// PIN, the kids' profile, the TV's name and its HTTPS certificate. Every
// request goes to POST /settings/api with the X-RustTV header; the TV
// checks the session cookie.
(function () {
  "use strict";

  var TEXTS = {
    en: {
      signin: "Sign in", signin_hint: "Enter the adult PIN of this TV.", signin_button: "Sign in",
      kids_tab: "Kids' profile", network_tab: "Network and HTTPS", logout: "Sign out",
      kids_title: "Kids' profile", kids_on: "The kids' profile is on",
      ask: "Ask for the profile", ask_every: "After every app", ask_away: "After 15 minutes away from RustTV",
      apps_hint: "Apps shown in the kids' profile:", save: "Save", saved: "Saved.",
      network_title: "Name on the network", name: "Name",
      https_title: "HTTPS", https_none: "No certificate from your home certificate authority yet.",
      https_until: "Certificate installed, valid until {}.", https_pending: "A key and request are waiting for their certificate.",
      https_step1: "1. Make a key and a certificate signing request (CSR), and have it signed by your home certificate authority (for example: lan-ca.sh sign <file>).",
      https_step2: "2. Choose the signed certificate (.crt) and install it.",
      csr: "Make key and request (CSR)", install: "Install certificate", installed: "Certificate installed. Open the address below.",
      insecure: "This page isn't on HTTPS: the PIN crosses the network as plain text. Install a certificate, then use the https address.",
      addresses: "Addresses: {}",
      wrong: "Wrong PIN. Tries left: {}.", locked: "Too many wrong tries. Try again in {} min.",
      no_pin: "Set an adult PIN on the TV first (Settings, PIN and sign-in).",
      login: "Signed out. Sign in again.", busy: "The TV didn't answer. Try again.",
      other_key: "This certificate is for another key. Sign the last request.", expired: "This certificate has expired.",
      not_certificate: "Not a certificate.", no_request: "Make a key and request first.", bad_name: "Use a-z, 0-9 and -.",
      error: "Couldn't do it ({})."
    },
    uk: {
      signin: "Вхід", signin_hint: "Введіть PIN дорослого цього телевізора.", signin_button: "Увійти",
      kids_tab: "Дитячий профіль", network_tab: "Мережа й HTTPS", logout: "Вийти",
      kids_title: "Дитячий профіль", kids_on: "Дитячий профіль увімкнено",
      ask: "Питати профіль", ask_every: "Після кожного додатка", ask_away: "Через 15 хвилин поза RustTV",
      apps_hint: "Додатки в дитячому профілі:", save: "Зберегти", saved: "Збережено.",
      network_title: "Ім'я в мережі", name: "Ім'я",
      https_title: "HTTPS", https_none: "Сертифіката від домашнього центру сертифікації ще немає.",
      https_until: "Сертифікат встановлено, дійсний до {}.", https_pending: "Ключ і запит чекають на сертифікат.",
      https_step1: "1. Створіть ключ і запит на сертифікат (CSR) і підпишіть його в домашньому центрі сертифікації (наприклад: lan-ca.sh sign <файл>).",
      https_step2: "2. Виберіть підписаний сертифікат (.crt) і встановіть його.",
      csr: "Створити ключ і запит (CSR)", install: "Встановити сертифікат", installed: "Сертифікат встановлено. Відкрийте адресу нижче.",
      insecure: "Ця сторінка відкрита не через HTTPS: PIN іде мережею відкритим текстом. Встановіть сертифікат і відкривайте адресу https.",
      addresses: "Адреси: {}",
      wrong: "Неправильний PIN. Залишилось спроб: {}.", locked: "Забагато невдалих спроб. Спробуйте через {} хв.",
      no_pin: "Спершу задайте PIN дорослого на телевізорі (Settings, PIN і вхід).",
      login: "Сеанс закінчився. Увійдіть знову.", busy: "Телевізор не відповів. Спробуйте ще раз.",
      other_key: "Цей сертифікат для іншого ключа. Підпишіть останній запит.", expired: "Строк дії сертифіката минув.",
      not_certificate: "Це не сертифікат.", no_request: "Спершу створіть ключ і запит.", bad_name: "Лише a-z, 0-9 і -.",
      error: "Не вдалося ({})."
    }
  };
  var lang = /^uk\b/i.test(navigator.language || "") ? "uk" : "en";
  function t(key, value) {
    var text = TEXTS[lang][key] || TEXTS.en[key] || key;
    return value === undefined ? text : text.replace("{}", value);
  }
  function $(id) { return document.getElementById(id); }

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
    ["kids", "network"].forEach(function (page) {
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

  function render() {
    $("kids_on").checked = state.kids;
    $("ask").value = state.every_return ? "every" : "away";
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
    var port = state.secure_port ? ":" + state.secure_port : "";
    var addresses = ["https://" + state.name + ".lan" + port + "/settings",
      "http://" + state.name + ".local:" + state.port + "/settings"];
    $("addresses").textContent = t("addresses", addresses.join("  ·  "));
    $("https_state").textContent = state.https.until ? t("https_until", state.https.until)
      : state.https.pending ? t("https_pending") : t("https_none");
  }

  function load() {
    return call({ op: "state" }).then(function (body) {
      state = body;
      $("login").hidden = true;
      $("main").hidden = false;
      render();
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

  $("kids_save").addEventListener("click", function () {
    var apps = [];
    $("apps").querySelectorAll("input:checked").forEach(function (box) { apps.push(box.value); });
    call({ op: "kids", on: $("kids_on").checked, every_return: $("ask").value === "every", apps: apps })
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
    }).then(function () { $("network_status").textContent = t("installed"); return load(); },
      function (error) { $("network_status").textContent = explain(error); });
  });

  showPage("kids");
  load().catch(function () { showLogin(""); });
})();
