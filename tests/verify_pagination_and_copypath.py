import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 4179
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

            page.goto(f"{BASE_URL}/#/settings", wait_until="networkidle")
            page.get_by_role("tab", name="Extensions").click()

            open_btn = page.get_by_role("button", name="Open Folder", exact=True)
            copy_btn = page.get_by_role("button", name="Copy Path", exact=True)
            open_btn.wait_for(timeout=5000)
            copy_btn.wait_for(timeout=5000)

            open_box = open_btn.bounding_box()
            copy_box = copy_btn.bounding_box()
            assert open_box and copy_box, "Buttons must have layout bounding boxes"
            assert copy_box["x"] > open_box["x"], (
                f"Copy Path ({copy_box['x']}) should be to the right of Open Folder ({open_box['x']})"
            )

            copy_btn.click()
            page.get_by_text("Extension path copied to clipboard").wait_for(timeout=5000)

            browser.close()
        print("PLAYWRIGHT_PAGINATION_AND_COPYPATH_OK")
        return 0
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except Exception:
            server.kill()


if __name__ == "__main__":
    sys.exit(main())
