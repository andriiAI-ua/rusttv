// The settings page while the TV is off (NAS_PAGE.md § 4). The page registers
// this worker over HTTPS while the TV is on. The browser keeps it, and it
// opens the settings page on the NAS when the TV doesn't answer. It looks only
// at the page's address, never at the page's requests, and keeps no answer.
"use strict";

// The page gives the address on the NAS with the worker's own address.
const NAS = new URL(self.location.href).searchParams.get("nas");
// A TV that is off doesn't refuse the connection: it says nothing.
const WAIT_MS = 3000;

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

self.addEventListener("fetch", (event) => {
  if (event.request.mode !== "navigate") { return; }
  const limit = new AbortController();
  const timer = setTimeout(() => limit.abort(), WAIT_MS);
  event.respondWith(
    fetch(event.request.url, { signal: limit.signal, credentials: "same-origin", cache: "no-store" })
      .catch(() => Response.redirect(NAS, 302))
      .finally(() => clearTimeout(timer))
  );
});
