import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1446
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

            # 1) Verify Settings -> Speed & Connection: Browser-like Mode & Site-Specific Network Rules
            page.goto(f"{BASE_URL}/#/settings", wait_until="networkidle")
            page.get_by_role("tab", name="Speed & Connection").click()
            page.get_by_text("Browser-like Connection Mode").first.scroll_into_view_if_needed()
            page.get_by_role("heading", name="Site-Specific Network Rules").scroll_into_view_if_needed()

            page.get_by_label("Domain Pattern").fill("cdn.example.com")
            page.get_by_role("button", name="Add Site Rule").click()
            page.wait_for_selector("text=cdn.example.com", timeout=5000)
            page.get_by_role("button", name="Remove").first.click()
            time.sleep(0.2)
            assert page.locator("text=cdn.example.com").count() == 0, "Site rule should be removed"

            # 2) Verify Add New URL dialog: FTP URL + Mirrors + Per-download Proxy + Browser Mode
            page.goto(f"{BASE_URL}/#/active", wait_until="networkidle")
            page.get_by_role("button", name="New URL").click()
            page.wait_for_selector("text=More Options", timeout=5000)
            page.get_by_role("button", name="More Options").click()

            page.wait_for_selector("text=Mirror URLs (Multi-source)", timeout=5000)
            page.wait_for_selector("text=Per-download Proxy", timeout=5000)
            page.wait_for_selector("text=Browser-like connection mode", timeout=5000)

            assert not errors, f"Console/page errors: {errors}"
            browser.close()
            print("PASS: Settings (Browser Mode + Site Rules) & Add URL (Mirrors + Per-download Proxy + Browser Mode) verified.")
            return 0
    finally:
        proc.terminate()
        proc.wait(timeout=5)


if __name__ == "__main__":
    sys.exit(main())
