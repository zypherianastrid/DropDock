import os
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
PORT = 4176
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
            page = browser.new_page(viewport={"width": 1440, "height": 900})

            # 1. Link Grabber: FTP / Index-of / Package grouping / Preserve folder structure / SHA-256
            page.goto(f"{BASE_URL}/#/grabber", wait_until="networkidle")
            url_input = page.locator("input[type='url'], input[placeholder*='http']").first
            url_input.fill("ftp://mirrors.example.org/releases/v1.3.1/")
            page.get_by_role("button", name="Scan Links").click()

            page.get_by_text("DropDock v1.3.1").first.wait_for(timeout=5000)
            assert page.get_by_text("Media Pack").first.is_visible(), "Package group Media Pack should be visible"
            assert page.get_by_text("SHA-256").first.is_visible(), "SHA-256 manifest badge should be visible"
            assert page.get_by_text("releases/v1.3.1/dropdock-installer-win64.exe").first.is_visible(), (
                "Preserved relativePath should be visible when Preserve folder structure is checked"
            )

            page.screenshot(path=str(ARTIFACTS_DIR / "10-grabber-packages-sha256.png"))

            # Toggle Group by package off and verify flat list still shows items
            page.get_by_text("Group by package").click()
            assert page.get_by_text("dropdock-installer-win64.exe").first.is_visible()
            page.get_by_text("Group by package").click()

            # 2. Add New URL dialog: Google Drive direct download resolver
            page.goto(f"{BASE_URL}/#/active", wait_until="networkidle")
            page.get_by_role("button", name="New URL").click()
            dlg = page.get_by_role("dialog")
            dlg.wait_for(timeout=5000)
            url_field = dlg.locator("input").first
            url_field.fill("https://drive.google.com/file/d/1AbCdEfGhIjKlMnOp/view?usp=sharing")
            page.wait_for_timeout(400)
            resolved_val = url_field.input_value()
            assert "drive.usercontent.google.com/download?id=1AbCdEfGhIjKlMnOp" in resolved_val, (
                f"Expected resolved Google Drive URL, got: {resolved_val}"
            )
            page.screenshot(path=str(ARTIFACTS_DIR / "11-add-url-gdrive-resolved.png"))

            browser.close()
        print("PLAYWRIGHT_SOURCES_AND_PACKAGES_OK")
        return 0
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except Exception:
            server.kill()


if __name__ == "__main__":
    sys.exit(main())
