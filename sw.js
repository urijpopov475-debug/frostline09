// FROSTLINE 09: LAST EXPRESS — service worker для установки на домашний экран и офлайн-запуска.
// Кэшируем страницу и Wasm одним набором. Обновление вступает в силу после закрытия предыдущей версии.
"use strict";

const CACHE = "frostline09-1.2.0";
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
    )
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

  event.respondWith((async () => {
    const cache = await caches.open(CACHE);
    const hit = await cache.match(req, { ignoreSearch: true });
    if (hit) return hit;
    if (req.mode === "navigate") {
      const shell = await cache.match("./index.html");
      if (shell) return shell;
    }
    return fetch(req);
  })());
});
