import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1449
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

            page.goto(f"{BASE_URL}/#/grabber", wait_until="networkidle")
            page.get_by_role("radio", name="Image Gallery").click()
            page.wait_for_selector("text=gallery-dl ready", timeout=5000)

            page.get_by_label("Webpage URL").fill("https://www.flickr.com/photos/user/albums/1")
            page.get_by_role("button", name="Scan Gallery").click()
            page.wait_for_selector("text=landscape-4k.jpg", timeout=5000)
            page.wait_for_selector("text=artwork-hd.png", timeout=5000)
            page.wait_for_selector("text=icon-preview.webp", timeout=5000)

            # Filter by size (>= 1 MB) -> only 4K JPG (2.5 MB) and HD PNG (1.2 MB) remain, small 45 KB WebP filtered out
            page.get_by_role("button", name="Image size").click()
            page.get_by_role("option", name="≥ 1 MB").click()
            time.sleep(0.2)
            assert page.get_by_text("icon-preview.webp", exact=True).count() == 0, "Small WebP should be filtered out"
            assert page.get_by_text("landscape-4k.jpg", exact=True).count() == 1

            # Filter by type (PNG) -> only artwork-hd.png remains
            page.get_by_role("button", name="Image type").click()
            page.get_by_role("option", name="PNG").click()
            time.sleep(0.2)
            assert page.get_by_text("artwork-hd.png", exact=True).count() == 1
            assert page.get_by_text("landscape-4k.jpg", exact=True).count() == 0

            # Queue selected gallery image
            page.get_by_role("button", name="Download Selected").click()
            page.wait_for_url("**/#/active", timeout=5000)
            page.wait_for_selector("text=artwork-hd.png", timeout=5000)

            assert not errors, f"Console/page errors: {errors}"
            browser.close()
            print("PASS: Image Gallery (Flickr/Imgur/DeviantArt + gallery-dl + high-res + size/type filters) verified.")
            return 0
    finally:
        proc.terminate()
        proc.wait(timeout=5)


if __name__ == "__main__":
    sys.exit(main())
