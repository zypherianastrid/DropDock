import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 4182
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
            page = browser.new_page(viewport={"width": 440, "height": 280})
            page.goto(f"{BASE_URL}/#/mini?url=https://example.org/bundle.zip", wait_until="networkidle")

            # Hover Cancel button in Detected mode and measure tooltip appearance
            cancel_btn = page.get_by_role("button", name="Cancel")
            cancel_btn.wait_for(timeout=5000)
            t0 = time.monotonic()
            cancel_btn.hover()
            page.get_by_role("tooltip").wait_for(state="visible", timeout=2000)
            elapsed_ms = (time.monotonic() - t0) * 1000
            print(f"TOOLTIP_ELAPSED_MS={elapsed_ms:.1f}")

            # Hover Schedule button and verify tooltip appears promptly
            sched_btn = page.get_by_test_id("mini-schedule-btn")
            sched_btn.hover()
            page.get_by_role("tooltip").wait_for(state="visible", timeout=1000)

            browser.close()
        print("PLAYWRIGHT_MINI_TOOLTIPS_OK")
        return 0
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except Exception:
            server.kill()


if __name__ == "__main__":
    sys.exit(main())
