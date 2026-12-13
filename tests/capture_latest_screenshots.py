import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
ARTIFACTS_DIR = Path(
    r"C:\Users\Administrator\.gemini\antigravity\brain\c8f0d99a-f1ea-4ed5-aa8d-2826e7ff8ed1\screenshots"
)
ARTIFACTS_DIR.mkdir(parents=True, exist_ok=True)
PORT = 4180
BASE_URL = f"http://127.0.0.1:{PORT}"


def wait_for_server(url: str, timeout: float = 20.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=1.0) as resp:
                if resp.status == 200:
                    return
        except Exception:
            time.sleep(0.25)
    raise RuntimeError(f"Preview server did not start at {url}")


def main() -> int:
    server = subprocess.Popen(
        ["pnpm", "exec", "vite", "preview", "--port", str(PORT), "--strictPort", "--host", "127.0.0.1"],
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        shell=True,
    )
    try:
        wait_for_server(BASE_URL)
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            context = browser.new_context(permissions=["clipboard-read", "clipboard-write"])
            page = context.new_page()
            page.set_viewport_size({"width": 1440, "height": 900})

            # 1. Settings -> Extensions (Open Folder + Copy Path)
            page.goto(f"{BASE_URL}/#/settings", wait_until="networkidle")
            page.get_by_role("tab", name="Extensions").click()
            page.get_by_role("button", name="Copy Path", exact=True).wait_for(timeout=5000)
            page.get_by_role("button", name="Copy Path", exact=True).click()
            page.get_by_text("Extension path copied to clipboard").wait_for(timeout=5000)
            page.screenshot(path=str(ARTIFACTS_DIR / "13-settings-extensions-copypath.png"))

            # 2. Link Grabber 12-item pagination (fresh page directly at #/grabber)
            page2 = context.new_page()
            page2.set_viewport_size({"width": 1440, "height": 900})
            page2.add_init_script("window.localStorage.setItem('dropdock_preview_expand', '1');")
            page2.goto(f"{BASE_URL}/#/grabber", wait_until="networkidle")
            url_input = page2.locator("input[type='url'], input[placeholder*='http']").first
            url_input.wait_for(timeout=5000)
            url_input.fill("https://releases.example.org/bundle/")
            page2.get_by_role("button", name="Scan Links").click()
            page2.get_by_text("Showing 1–12 of 15").wait_for(state="visible", timeout=5000)
            page2.get_by_text("Showing 1–12 of 15").scroll_into_view_if_needed()
            page2.wait_for_timeout(300)
            page2.screenshot(path=str(ARTIFACTS_DIR / "14-grabber-pagination-12.png"))

            browser.close()
        print("CAPTURED_LATEST_SCREENSHOTS_OK")
        return 0
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except Exception:
            server.kill()


if __name__ == "__main__":
    sys.exit(main())
