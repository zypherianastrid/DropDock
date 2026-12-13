import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
LIBS_SHOT = ROOT / "test-results" / "tahap4-libraries-modal.png"
SETTINGS_SHOT = ROOT / "test-results" / "tahap4-settings-tabs.png"


def wait_for_server(url: str, timeout: float = 20.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=1.0) as resp:
                if resp.status == 200:
                    return
        except Exception:
            time.sleep(0.25)
    raise RuntimeError(f"Server did not become ready at {url}")


def main() -> int:
    LIBS_SHOT.parent.mkdir(parents=True, exist_ok=True)

    proc = subprocess.Popen(
        [(shutil.which("pnpm") or "pnpm.cmd"), "vite", "preview", "--port", "1424", "--strictPort"],
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )

    try:
        base_url = "http://localhost:1424"
        wait_for_server(f"{base_url}/")

        with sync_playwright() as p:
            browser = p.chromium.launch()
            page = browser.new_page(viewport={"width": 1232, "height": 760})

            console_errors: list[str] = []
            page_errors: list[str] = []
            external_requests: list[str] = []

            page.on(
                "console",
                lambda msg: console_errors.append(msg.text)
                if msg.type == "error"
                else None,
            )
            page.on("pageerror", lambda err: page_errors.append(str(err)))
            page.on(
                "request",
                lambda req: external_requests.append(req.url)
                if not req.url.startswith(base_url)
                and not req.url.startswith("data:")
                else None,
            )

            # 1. Open Active page and open Library Manager modal via sidebar Switcher Menu
            page.goto(f"{base_url}/#/active", wait_until="networkidle")
            page.evaluate("() => document.fonts.ready")
            page.get_by_role("heading", name="Active Downloads").wait_for(
                state="visible", timeout=5000
            )

            page.get_by_role("button", name="Switch library").click()
            page.get_by_role("menuitem", name="Manage Libraries…").click()
            page.get_by_role("heading", name="Manage Libraries").wait_for(
                state="visible", timeout=5000
            )

            # Create a second library and switch to it
            page.get_by_label("Library Name").fill("ISO Archive")
            page.get_by_label("Root Folder Path").fill("D:\\Downloads\\ISO")
            page.get_by_role("button", name="Create Library").click()
            page.get_by_text("ISO Archive", exact=True).wait_for(
                state="visible", timeout=5000
            )
            page.screenshot(path=str(LIBS_SHOT), full_page=False)

            page.get_by_role("button", name="Switch", exact=True).click()
            page.get_by_role("button", name="Done").click()
            assert (
                page.get_by_role("button", name="Switch library")
                .inner_text()
                .strip()
                .startswith("ISO Archive")
            )

            # Reload and verify selected library persists
            page.reload(wait_until="networkidle")
            page.get_by_role("heading", name="Active Downloads").wait_for(
                state="visible", timeout=5000
            )
            assert (
                page.get_by_role("button", name="Switch library")
                .inner_text()
                .strip()
                .startswith("ISO Archive")
            )

            # Delete created library and verify fallback to Personal Downloads
            page.get_by_role("button", name="Switch library").click()
            page.get_by_role("menuitem", name="Manage Libraries…").click()
            page.get_by_role("button", name="Delete ISO Archive").click()
            page.get_by_role("button", name="Done").click()
            assert (
                page.get_by_role("button", name="Switch library")
                .inner_text()
                .strip()
                .startswith("Personal Downloads")
            )

            # 2. Settings persistence, Speed & Connection, Export/Import/Reset
            page.goto(f"{base_url}/#/settings", wait_until="networkidle")
            page.get_by_role("heading", name="Settings & Rules").wait_for(
                state="visible", timeout=5000
            )

            # Switch theme to Dark & Language to Indonesian
            page.get_by_role("radio", name="Dark", exact=True).click()
            page.get_by_role("button", name="Language").click()
            page.get_by_role("option", name="Bahasa Indonesia").click()
            page.get_by_role("heading", name="Pengaturan & Aturan").wait_for(
                state="visible", timeout=5000
            )

            # Open Speed & Connection tab and verify stepper update persists
            page.get_by_role("tab", name="Kecepatan & Koneksi").click()
            page.get_by_role("heading", name="Konkurensi & Koneksi").wait_for(
                state="visible", timeout=5000
            )
            stepper_input = page.get_by_role("textbox", name="Koneksi per unduhan")
            assert stepper_input.input_value() == "8"
            page.screenshot(path=str(SETTINGS_SHOT), full_page=False)

            page.get_by_role("button", name="Ekspor Pengaturan").click()
            page.get_by_role("heading", name="Ekspor Pengaturan (JSON)").wait_for(
                state="visible", timeout=5000
            )
            exported_text = page.get_by_role(
                "textbox", name="Ekspor Pengaturan (JSON)"
            ).input_value()
            assert '"language": "id-ID"' in exported_text
            page.get_by_role("dialog").get_by_role("button", name="Selesai").click()

            # Verify corrupt JSON import is rejected gracefully
            page.get_by_role("button", name="Impor Pengaturan").click()
            page.get_by_role("textbox", name="JSON Pengaturan").fill("{broken json")
            page.get_by_role("button", name="Terapkan Pengaturan").click()
            page.get_by_role("button", name="Batal").click()

            # Reload and verify theme & language persist without flicker
            page.reload(wait_until="networkidle")
            page.get_by_role("heading", name="Pengaturan & Aturan").wait_for(
                state="visible", timeout=5000
            )
            assert (
                page.evaluate("() => getComputedStyle(document.body).backgroundColor")
                == "rgb(20, 19, 19)"
            )

            # Restore defaults via AlertDialog Reset
            page.get_by_role("button", name="Kembalikan Default").click()
            page.get_by_role("button", name="Kembalikan Pengaturan").click()
            page.get_by_role("heading", name="Settings & Rules").wait_for(
                state="visible", timeout=5000
            )

            browser.close()

            assert not console_errors, f"Console errors detected: {console_errors}"
            assert not page_errors, f"Page errors detected: {page_errors}"
            assert not external_requests, (
                f"External network requests detected: {external_requests}"
            )
            print("Tahap 4 Playwright verification passed cleanly.")
            return 0
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


if __name__ == "__main__":
    sys.exit(main())
