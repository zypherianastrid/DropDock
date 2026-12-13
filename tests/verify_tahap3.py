import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
LIGHT_SHOT = ROOT / "test-results" / "tahap3-active-en-light.png"
DARK_SHOT = ROOT / "test-results" / "tahap3-settings-id-dark.png"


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
    LIGHT_SHOT.parent.mkdir(parents=True, exist_ok=True)

    # Verify production preview bundle (not dev server)
    proc = subprocess.Popen(
        [(shutil.which("pnpm") or "pnpm.cmd"), "vite", "preview", "--port", "1423", "--strictPort"],
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )

    try:
        base_url = "http://localhost:1423"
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

            # 1. Verify initial /active route in production build (English + Light)
            page.goto(f"{base_url}/#/active", wait_until="networkidle")
            page.evaluate("() => document.fonts.ready")
            page.get_by_role("heading", name="Active Downloads").wait_for(
                state="visible", timeout=5000
            )
            assert (
                page.evaluate("() => getComputedStyle(document.body).backgroundColor")
                == "rgb(255, 255, 255)"
            )
            assert page.evaluate("() => document.documentElement.lang") == "en-US"
            page.screenshot(path=str(LIGHT_SHOT), full_page=False)

            # 2. Verify every route in the application renders without errors
            route_checks = [
                ("/all", "heading", "All Downloads"),
                ("/paused", "heading", "Paused Downloads"),
                ("/completed", "heading", "Completed Downloads"),
                ("/scheduled", "heading", "Scheduled Downloads"),
                ("/categories/documents", "heading", "Documents"),
                ("/categories/media", "heading", "Video"),
                ("/categories/applications", "heading", "Applications"),
                ("/categories/compressed", "heading", "Compressed"),
                ("/categories/others", "heading", "Others"),
                ("/downloads/sample-1", "text", "ID: sample-1"),
                ("/settings", "heading", "Settings & Rules"),
                ("/gallery", "text", "Page not found"),
            ]
            for route_path, locator_kind, label in route_checks:
                page.goto(f"{base_url}/#{route_path}", wait_until="networkidle")
                if locator_kind == "heading":
                    page.get_by_role("heading", name=label).wait_for(
                        state="visible", timeout=5000
                    )
                else:
                    page.get_by_text(label, exact=True).wait_for(
                        state="visible", timeout=5000
                    )

            # Verify standalone mini-window scaffold has no main sidebar
            page.goto(f"{base_url}/#/mini", wait_until="networkidle")
            page.get_by_text("Ready to inspect detected downloads.", exact=True).wait_for(
                state="visible", timeout=5000
            )
            assert page.get_by_role("button", name="All Downloads").count() == 0, (
                "Mini window must not render main sidebar"
            )

            # 3. Verify global keyboard shortcuts
            page.goto(f"{base_url}/#/active", wait_until="networkidle")
            page.get_by_role("heading", name="Active Downloads").wait_for(
                state="visible", timeout=5000
            )
            page.keyboard.press("Control+k")
            assert (
                page.evaluate("() => document.activeElement?.getAttribute('type')")
                == "search"
            ), "Ctrl+K must focus search field"
            page.keyboard.press("Escape")
            page.evaluate("() => document.activeElement?.blur()")

            page.keyboard.press("/")
            assert (
                page.evaluate("() => document.activeElement?.getAttribute('type')")
                == "search"
            ), "'/' must focus search field"
            page.evaluate("() => document.activeElement?.blur()")

            page.keyboard.press("Alt+3")
            page.get_by_role("heading", name="Paused Downloads").wait_for(
                state="visible", timeout=5000
            )

            page.keyboard.press("Control+,")
            page.get_by_role("heading", name="Settings & Rules").wait_for(
                state="visible", timeout=5000
            )

            # 4. Switch Language (en-US -> id-ID) and Theme (Light -> Dark)
            page.get_by_role("button", name="Language").click()
            page.get_by_role("option", name="Bahasa Indonesia").click()
            page.get_by_role("heading", name="Pengaturan & Aturan").wait_for(
                state="visible", timeout=5000
            )
            assert page.evaluate("() => document.documentElement.lang") == "id-ID"

            page.get_by_role("radio", name="Gelap", exact=True).click()
            page.wait_for_timeout(180)
            dark_bg = page.evaluate(
                "() => getComputedStyle(document.body).backgroundColor"
            )
            assert dark_bg == "rgb(20, 19, 19)", f"Expected dark surface, got {dark_bg}"
            page.screenshot(path=str(DARK_SHOT), full_page=False)

            # 5. Reload and confirm dark mode & id-ID locale persist without flash
            page.reload(wait_until="networkidle")
            page.get_by_role("heading", name="Pengaturan & Aturan").wait_for(
                state="visible", timeout=5000
            )
            assert page.evaluate(
                "() => document.documentElement.classList.contains('dark')"
            )
            assert page.evaluate("() => document.documentElement.lang") == "id-ID"
            assert (
                page.evaluate("() => getComputedStyle(document.body).backgroundColor")
                == "rgb(20, 19, 19)"
            )

            # Restore defaults to verify round-trip back to en-US & Light
            page.get_by_role("radio", name="Terang", exact=True).click()
            page.get_by_role("button", name="Bahasa").click()
            page.get_by_role("option", name="English (US)").click()
            page.get_by_role("heading", name="Settings & Rules").wait_for(
                state="visible", timeout=5000
            )

            browser.close()

            assert not console_errors, f"Console errors detected: {console_errors}"
            assert not page_errors, f"Page errors detected: {page_errors}"
            assert not external_requests, (
                f"External network requests detected: {external_requests}"
            )
            print("Tahap 3 Playwright verification passed cleanly.")
            return 0
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


if __name__ == "__main__":
    sys.exit(main())
