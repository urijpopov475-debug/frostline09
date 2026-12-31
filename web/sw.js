// FROSTLINE 09: LAST EXPRESS — service worker для установки на домашний экран и офлайн-запуска.
// Стратегия network-first: онлайн всегда свежая сборка, офлайн — ответ из кэша.
"use strict";

const CACHE = "frostline09-v5";
const CORE = [
  "./",
  "./index.html",
  "./frostline09.wasm",
  "./manifest.webmanifest",
  "./mq_js_bundle.js",
  "./sapp_jsutils.js",
  "./quad-storage.js",
  "./icon-192.png",
  "./icon-512.png",
  "./apple-touch-icon.png"
];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(CACHE).then((cache) =>
      cache.addAll(CORE.map((url) => new Request(url, { cache: "reload" })))
    ).then(() => self.skipWaiting())
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches.keys()
      .then((keys) => Promise.all(keys.filter((k) => k.startsWith("frostline09-") && k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim())
  );
});

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET") return;

  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;

  event.respondWith(
    fetch(req)
      .then((res) => {
        if (res && res.ok) {
          const copy = res.clone();
          caches.open(CACHE).then((cache) => cache.put(req, copy)).catch(() => {});
        }
        return res;
      })
      .catch(() =>
        caches.match(req, { ignoreSearch: true }).then((hit) => {
          if (hit) return hit;
          // Навигация на start_url в офлайне всегда отдаёт оболочку.
          if (req.mode === "navigate") {
            return caches.match("./index.html").then((shell) => shell || Response.error());
          }
          return Response.error();
        })
      )
  );
});
