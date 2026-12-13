import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1447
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
            page = browser.new_page(viewport={"width": 1280, "height": 800})
            errors: list[str] = []
            page.on("pageerror", lambda err: errors.append(f"PAGEERROR: {err}"))
            page.on(
                "console",
                lambda msg: errors.append(f"CONSOLE {msg.type}: {msg.text}")
                if msg.type == "error"
                else None,
            )

            # 1) Verify Video / Playlist mode in New URL dialog
            page.goto(f"{BASE_URL}/#/active", wait_until="networkidle")
            page.get_by_role("button", name="New URL").click()
            page.get_by_role("radio", name="Video / Playlist").click()
            page.wait_for_selector("text=yt-dlp ready", timeout=5000)
            page.wait_for_selector("text=FFmpeg ready", timeout=5000)

            page.get_by_label("Webpage, Playlist, or Channel URL").fill(
                "https://www.youtube.com/playlist?list=PL123"
            )
            page.get_by_role("button", name="Probe Media").click()
            page.wait_for_selector("text=Preview YouTube Playlist", timeout=5000)
            page.wait_for_selector("text=Episode 1 — Introduction", timeout=5000)

            # Toggle Audio-only & Subtitles
            page.locator("label:has-text('Download subtitles')").click()
            page.wait_for_selector("text=Subtitle Languages", timeout=5000)
            page.locator("label:has-text('Audio-only download')").click()
            page.wait_for_selector("text=Audio Conversion", timeout=5000)

            # Toggle back to video and start download
            page.locator("label:has-text('Audio-only download')").click()
            page.get_by_role("button", name="Start Download").click()
            page.wait_for_selector("text=Preview YouTube Playlist.mp4", timeout=5000)

            # 2) Open detail page and verify Progressive Media Preview
            page.get_by_role("button", name="Properties").first.click()
            page.wait_for_selector("text=Progressive Media Preview", timeout=5000)
            page.get_by_role("button", name="Preview Media").click()
            page.wait_for_selector("video", timeout=5000)

            # 3) Verify Floating Video Download Button in built extension content.js
            content_js = (ROOT / "extension" / "dist" / "chromium" / "content.js").read_text(
                encoding="utf-8"
            )
            ext_page = browser.new_page(viewport={"width": 800, "height": 600})
            ext_page.set_content(
                """
                <!doctype html>
                <html><body>
                  <video id="v" width="400" height="240" style="display:block;width:400px;height:240px;"></video>
                </body></html>
                """
            )
            ext_page.evaluate(
                """() => {
                    window.chrome = {
                        runtime: {
                            sendMessage: (msg, cb) => { window.__sentMsg = msg; if (cb) cb({}); }
                        }
                    };
                }"""
            )
            ext_page.evaluate(content_js)
            ext_page.locator("#v").hover()
            ext_page.wait_for_selector("#dropdock-floating-video-host", state="visible", timeout=5000)
            btn_text = ext_page.evaluate(
                "() => document.getElementById('dropdock-floating-video-host').shadowRoot.querySelector('button').textContent"
            )
            assert btn_text == "Download Video", f"Unexpected floating button text: {btn_text}"
            ext_page.close()

            assert not errors, f"Console/page errors: {errors}"
            browser.close()
            print("PASS: Media/yt-dlp/FFmpeg UI, Progressive Preview, and Floating Video Button verified.")
            return 0
    finally:
        proc.terminate()
        proc.wait(timeout=5)


if __name__ == "__main__":
    sys.exit(main())
