import shutil
from pathlib import Path
from functools import partial
import http.server
import hashlib
import base64
import json
import subprocess
import sys
import threading
import time
import urllib.request
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1428
BASE_URL = f"http://127.0.0.1:{PORT}"
SHOT_DIR = ROOT / "test-results"


def wait_for_server(url: str, timeout_sec: float = 20.0) -> None:
    deadline = time.time() + timeout_sec
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=2.0) as resp:
                if resp.status == 200:
                    return
        except Exception:
            time.sleep(0.3)
    raise RuntimeError(f"Preview server did not respond within {timeout_sec}s: {url}")


def compute_chrome_ext_id(b64_key: str) -> str:
    der = base64.b64decode(b64_key)
    digest = hashlib.sha256(der).digest()[:16]
    chars = []
    for byte in digest:
        chars.append(chr(97 + (byte >> 4)))
        chars.append(chr(97 + (byte & 0x0F)))
    return "".join(chars)


def verify_extension_bundles() -> None:
    chromium_dir = ROOT / "extension" / "dist" / "chromium"
    firefox_dir = ROOT / "extension" / "dist" / "firefox"

    chromium_manifest = json.loads((chromium_dir / "manifest.json").read_text(encoding="utf-8"))
    firefox_manifest = json.loads((firefox_dir / "manifest.json").read_text(encoding="utf-8"))

    ext_id = compute_chrome_ext_id(chromium_manifest["key"])
    assert ext_id == "ffdpjpdblnadfdbgdmmmlhkkjmoldegn", f"Unexpected Chrome ID: {ext_id}"
    assert firefox_manifest["browser_specific_settings"]["gecko"]["id"] == "dropdock@dropdock.app"

    for bundle_dir in (chromium_dir, firefox_dir):
        for rel in ("background.js", "popup.js", "popup.html", "popup.css", "icons/icon-16.png", "icons/icon-32.png", "icons/icon-48.png", "icons/icon-128.png"):
            assert (bundle_dir / rel).is_file(), f"Missing extension asset: {bundle_dir / rel}"


def main() -> int:
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    verify_extension_bundles()

    proc = subprocess.Popen(
        [(shutil.which("pnpm") or "pnpm.cmd"), "vite", "preview", "--host", "127.0.0.1", "--port", str(PORT), "--strictPort"],
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    try:
        wait_for_server(BASE_URL)
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            context = browser.new_context(viewport={"width": 1232, "height": 820})
            page = context.new_page()

            console_errors: list[str] = []
            page_errors: list[str] = []
            page.on(
                "console",
                lambda msg: console_errors.append(msg.text)
                if msg.type == "error"
                else None,
            )
            page.on("pageerror", lambda err: page_errors.append(str(err)))

            # 1) Verify Settings -> Advanced shows Browser Extension & Native Messaging Host status
            page.goto(f"{BASE_URL}/#/settings", wait_until="domcontentloaded")
            page.get_by_role("heading", name="Settings & Rules").wait_for()
            page.get_by_role("tab", name="Advanced").click()
            page.get_by_text("Browser Extension & Native Host (HKCU)").wait_for()
            page.get_by_text("ffdpjpdblnadfdbgdmmmlhkkjmoldegn", exact=False).wait_for()
            page.get_by_text("Edge", exact=True).wait_for()
            page.get_by_text("Chrome", exact=True).wait_for()
            page.get_by_text("Brave", exact=True).wait_for()
            page.get_by_text("Firefox", exact=True).wait_for()
            page.wait_for_timeout(200)
            page.screenshot(path=str(SHOT_DIR / "tahap10-settings-advanced.png"))

            # 2) Verify built Extension Popup UI visually via local static server (avoids file:// ESM CORS block)
            ext_dir = ROOT / "extension" / "dist" / "chromium"
            handler = partial(http.server.SimpleHTTPRequestHandler, directory=str(ext_dir))
            ext_httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
            ext_port = ext_httpd.server_address[1]
            ext_thread = threading.Thread(target=ext_httpd.serve_forever, daemon=True)
            ext_thread.start()
            try:
                popup_page = browser.new_page(viewport={"width": 360, "height": 260})
                popup_page.goto(f"http://127.0.0.1:{ext_port}/popup.html", wait_until="domcontentloaded")
                popup_page.get_by_text("Offline (Fail-open)").wait_for()
                popup_page.get_by_text("1,024 KB").wait_for()
                popup_page.screenshot(path=str(SHOT_DIR / "tahap10-extension-popup.png"))
            finally:
                ext_httpd.shutdown()
                ext_httpd.server_close()

            assert not console_errors, f"Console errors detected: {console_errors}"
            assert not page_errors, f"Uncaught page errors detected: {page_errors}"
            print("Tahap 10 Playwright E2E + extension bundle verification PASSED!")
            browser.close()
        return 0
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


if __name__ == "__main__":
    sys.exit(main())
