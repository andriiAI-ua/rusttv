// Checks the settings page's texts and its service worker (NAS_PAGE.md § 4).
// Run with `node page/settings.test.mjs`.
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const read = (name) => fs.readFileSync(new URL(name, import.meta.url), "utf8");

// The two languages have the same texts with the same places for values.
const script = read("settings.js");
const start = script.indexOf("var TEXTS = {");
const end = script.indexOf("\n  };", script.search(/\n {2}};\r?\n {2}var lang/));
const TEXTS = vm.runInNewContext(`${script.slice(start, end)}\n}; TEXTS`);
const holes = (text) => [...String(text).matchAll(/\{\w*\}/g)].map(String).sort();
assert.deepEqual(Object.keys(TEXTS.uk).sort(), Object.keys(TEXTS.en).sort());
for (const [key, text] of Object.entries(TEXTS.en)) {
  assert.deepEqual(holes(TEXTS.uk[key]), holes(text), key);
}
for (const match of read("settings.html").matchAll(/data-t="(\w+)"/g)) {
  assert.ok(TEXTS.en[match[1]], `no text ${match[1]}`);
}

// The worker, with a TV that answers, fails or says nothing.
const nas = "https://nas.example.lan:8487/settings";
function worker(fetch) {
  const events = {};
  const self = {
    location: { href: `https://rusttv.example.lan:8485/settings-worker.js?nas=${encodeURIComponent(nas)}` },
    addEventListener: (name, listener) => { events[name] = listener; },
  };
  const Response = { redirect: (url, status) => ({ url, status }) };
  // The limit of 3 s ends at once here.
  const soon = (done) => setTimeout(done, 1);
  vm.runInNewContext(read("settings-worker.js"),
    { self, fetch, Response, URL, AbortController, setTimeout: soon, clearTimeout });
  return (mode) => {
    let answer;
    events.fetch({
      request: { mode, url: "https://rusttv.example.lan:8485/settings" },
      respondWith: (promise) => { answer = promise; },
    });
    return answer;
  };
}
const page = { status: 200 };
assert.equal(await worker(async () => page)("navigate"), page);
assert.equal(worker(async () => page)("cors"), undefined, "the page's own requests");
const there = { url: nas, status: 302 };
assert.deepEqual(await worker(async () => { throw new TypeError("refused"); })("navigate"), there);
const silent = (url, { signal }) => new Promise((_, fail) => {
  signal.addEventListener("abort", () => fail(signal.reason));
});
assert.deepEqual(await worker(silent)("navigate"), there);

console.log(`settings: ${Object.keys(TEXTS.en).length} texts and the worker ok`);
