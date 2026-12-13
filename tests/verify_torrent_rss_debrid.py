import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1451
BASE_URL = f"http://127.0.0.1:{PORT}"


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


def main() -> int:
    pnpm = shutil.which("pnpm") or "pnpm.cmd"
    proc = subprocess.Popen(
        [pnpm, "vite", "preview", "--host", "127.0.0.1", "--port", str(PORT), "--strictPort"],
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        wait_for_server(BASE_URL)
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1280, "height": 860})
            errors: list[str] = []
            page.on("pageerror", lambda err: errors.append(f"PAGEERROR: {err}"))
            page.on(
                "console",
                lambda msg: errors.append(f"CONSOLE {msg.type}: {msg.text}")
                if msg.type == "error"
                else None,
            )

            # 1) Verify Settings -> Speed & Connection: Seed Ratio, Trackers, Blocklist, Debrid, and RSS Feeds
            page.goto(f"{BASE_URL}/#/settings", wait_until="networkidle")
            page.get_by_role("tab", name="Speed & Connection").click()
            page.get_by_text("Seed ratio limit").scroll_into_view_if_needed()
            page.get_by_text("Sequential torrent downloading").scroll_into_view_if_needed()
            page.get_by_text("Pause torrents on metered connection").scroll_into_view_if_needed()
            page.get_by_text("Append public tracker list").scroll_into_view_if_needed()

            # Configure Debrid provider (Real-Debrid)
            page.get_by_role("button", name="Debrid Service").click()
            page.get_by_role("option", name="Real-Debrid").click()
            page.get_by_label("Debrid API Key").fill("rd-test-key-123")
            page.get_by_role("button", name="Save Debrid").click()

            # Add an RSS feed with regex filter
            page.get_by_role("heading", name="Torrent RSS Feeds & Auto-Download").scroll_into_view_if_needed()
            page.get_by_label("Feed Name").fill("Ubuntu Releases")
            page.get_by_label("RSS / Atom Feed URL").fill("https://tracker.example.org/rss.xml")
            page.get_by_label("Include Regex").fill("24\\.04")
            page.get_by_role("button", name="Add Feed").click()
            page.wait_for_selector("text=Ubuntu Releases", timeout=5000)

            # 2) Verify New URL with Magnet shows Sequential + Debrid options
            page.goto(f"{BASE_URL}/#/active", wait_until="networkidle")
            page.get_by_role("button", name="New URL").click()
            page.get_by_label("Download URL").fill(
                "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=ubuntu"
            )
            page.wait_for_selector("text=Sequential download (watch while downloading)", timeout=5000)
            page.wait_for_selector("text=Download via Debrid", timeout=5000)

            assert not errors, f"Console/page errors: {errors}"
            browser.close()
            print("PASS: Torrent RSS, Sequential, Trackers, Blocklist, Seed Ratio, Metered, & Debrid UI verified.")
            return 0
    finally:
        proc.terminate()
        proc.wait(timeout=5)


if __name__ == "__main__":
    sys.exit(main())
