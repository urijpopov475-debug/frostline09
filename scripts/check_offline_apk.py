"""Smoke-test an APK's bundled assets offline in mobile Chromium, without an Android emulator."""
import argparse
import mimetypes
import re
import shutil
from pathlib import Path
from urllib.parse import urlsplit
from zipfile import ZipFile

from playwright.sync_api import sync_playwright

ORIGIN = "https://appassets.androidplatform.net"
ASSET = re.compile(r"/(?:[A-Za-z0-9_-]+/)*[A-Za-z0-9_-]+\.[a-z0-9]+")


def check_assets(apk, screenshot):
    errors = []
    loaded = set()

    def intercept(route):
        req = route.request
        url = urlsplit(req.url)
        path = "/index.html" if url.path == "/" else url.path
        if (req.method != "GET" or f"{url.scheme}://{url.netloc}" != ORIGIN
                or not ASSET.fullmatch(path) or "assets" + path not in apk.namelist()):
            errors.append(f"Unbundled request: {path}")
            route.abort()
            return
        loaded.add(path)
        mime = "application/wasm" if path.endswith(".wasm") else mimetypes.guess_type(path)[0]
        route.fulfill(body=apk.read("assets" + path), content_type=mime or "application/octet-stream")

    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=shutil.which("chromium"),
                                     args=["--enable-unsafe-swiftshader"])
        context = browser.new_context(offline=True, is_mobile=True, has_touch=True, locale="ru-RU",
                                      viewport={"width": 360, "height": 800}, device_scale_factor=2)
        context.route("**/*", intercept)
        # Count texture bindings across the actual game startup, since a successful Wasm download alone isn't a frame.
        context.add_init_script("""
            window.FrostlineAndroid = {vibrate(ms) { window.pulse = ms; }};
            window.painted = 0;
            for (const gl of [WebGLRenderingContext, WebGL2RenderingContext]) {
                const original = gl.prototype.bindTexture;
                gl.prototype.bindTexture = function(...args) {
                    window.painted += 1;
                    return original.apply(this, args);
                };
            }
        """)
        page = context.new_page()
        page.on("pageerror", lambda exc: errors.append(str(exc)))
        page.on("console", lambda msg: errors.append(msg.text) if msg.type == "error" else None)
        page.goto(ORIGIN + "/index.html")
        page.wait_for_selector("#boot", state="detached")
        page.wait_for_function("window.painted > 10")
        if page.locator("html").get_attribute("lang") != "ru":
            errors.append("Fresh ru-RU profile did not select Russian")
        if page.is_visible("#fatal") or "/frostline09.wasm" not in loaded:
            errors.append("Game failed to start")
        if screenshot:
            page.screenshot(path=str(screenshot), scale="css")
        # Exercise the Android bridge and two actual touch IDs at device scale 2.
        page.wait_for_function("window.frostlineAtMenu")
        page.touchscreen.tap(263, 690)
        page.wait_for_function("!window.frostlineAtMenu")
        settings = "JSON.parse(localStorage.getItem('frostline.v1.settings'))"
        page.touchscreen.tap(185, 470)
        page.wait_for_function(f"{settings}?.vibration === false")
        page.touchscreen.tap(185, 470)
        page.wait_for_function("window.pulse > 0")
        page.evaluate("window.dispatchEvent(new Event('frostline:back'))")
        page.wait_for_function("window.frostlineAtMenu")
        page.touchscreen.tap(180, 640)
        page.wait_for_function("!window.frostlineAtMenu")
        page.touchscreen.tap(235, 676)
        saved = "JSON.parse(localStorage.getItem('frostline.v1.run'))"
        page.wait_for_function(saved)
        cdp = context.new_cdp_session(page)
        thrust = {"x": 265, "y": 675, "id": 1}
        brake = {"x": 265, "y": 750, "id": 2}
        cdp.send("Input.dispatchTouchEvent", {"type": "touchStart", "touchPoints": [thrust]})
        page.wait_for_function(f"{saved}.throttle > 0.5")
        cdp.send("Input.dispatchTouchEvent", {"type": "touchStart", "touchPoints": [thrust, brake]})
        page.wait_for_function(f"{saved}.brake > 0.5 && {saved}.throttle < 0.2")
        cdp.send("Input.dispatchTouchEvent", {"type": "touchEnd", "touchPoints": []})
        browser.close()
    if errors:
        raise RuntimeError("\n".join(errors[:10]))
    print("Offline WebGL, haptics bridge, Back and multi-touch OK. Bundled resources loaded:", ", ".join(sorted(loaded)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("apk", nargs="?", default="dist/frostline09-debug.apk")
    parser.add_argument("--screenshot", type=Path)
    args = parser.parse_args()
    with ZipFile(args.apk) as archive:
        check_assets(archive, args.screenshot)
