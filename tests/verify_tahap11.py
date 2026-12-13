import shutil
from pathlib import Path
import subprocess
import sys
import time
import urllib.request
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1429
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


def toggle_switch(page, name: str) -> None:
    switch = page.get_by_role("switch", name=name)
    label = page.locator("label").filter(has=switch)
    if label.count() > 0:
        label.first.click()
    else:
        switch.click(force=True)


def main() -> int:
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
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

            page.goto(f"{BASE_URL}/#/settings", wait_until="domcontentloaded")
            page.get_by_role("heading", name="Settings & Rules").wait_for()

            # Scroll to bottom Application Updates card and test Check for Updates
            updates_heading = page.get_by_text("Application Updates")
            updates_heading.scroll_into_view_if_needed()
            updates_heading.wait_for()

            check_btn = page.get_by_role("button", name="Check for Updates")
            check_btn.click()
            page.get_by_text("Up to date (v1.0.0)").wait_for()

            # Verify system integration toggles persist across page reload
            toggle_switch(page, "Start at login")
            page.wait_for_timeout(150)
            page.screenshot(path=str(SHOT_DIR / "tahap11-updates.png"))

            page.reload(wait_until="domcontentloaded")
            start_login_switch = page.get_by_role("switch", name="Start at login")
            assert start_login_switch.is_checked(), "Expected Start at login to persist across reload"

            assert not console_errors, f"Console errors detected: {console_errors}"
            assert not page_errors, f"Uncaught page errors detected: {page_errors}"
            print("Tahap 11 Playwright E2E + updater UI verification PASSED!")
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
