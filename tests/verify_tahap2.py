import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
LIGHT_SHOT = ROOT / "test-results" / "tahap2-gallery-light.png"
DARK_SHOT = ROOT / "test-results" / "tahap2-gallery-dark.png"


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


def verify_gallery_tree_shaken_from_prod() -> None:
    assets_dir = ROOT / "dist" / "assets"
    js_files = list(assets_dir.glob("*.js"))
    assert js_files, "Expected built JS assets in dist/assets"
    for js_file in js_files:
        text = js_file.read_text(encoding="utf-8", errors="ignore")
        assert "Component Gallery" not in text, (
            f"Dev-only Gallery leaked into production bundle: {js_file.name}"
        )


def main() -> int:
    LIGHT_SHOT.parent.mkdir(parents=True, exist_ok=True)
    verify_gallery_tree_shaken_from_prod()

    proc = subprocess.Popen(
        [(shutil.which("pnpm") or "pnpm.cmd"), "vite", "--port", "1422", "--strictPort"],
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )

    try:
        url = "http://localhost:1422/#/gallery"
        wait_for_server("http://localhost:1422/")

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
                if not req.url.startswith("http://localhost:1422")
                and not req.url.startswith("ws://localhost:1422")
                and not req.url.startswith("data:")
                else None,
            )

            page.goto(url, wait_until="networkidle")
            page.evaluate("() => document.fonts.ready")

            page.get_by_role("heading", name="Component Gallery").wait_for(
                state="visible", timeout=5000
            )

            # Theme switching: Light -> Dark -> Light
            page.get_by_role("radio", name="Light", exact=True).click()
            page.wait_for_timeout(160)
            light_bg = page.evaluate(
                "() => getComputedStyle(document.body).backgroundColor"
            )
            assert light_bg == "rgb(255, 255, 255)", f"Expected light surface, got {light_bg}"
            start_btn_color = page.get_by_role("button", name="Start Download").evaluate(
                "el => getComputedStyle(el).color"
            )
            assert start_btn_color == "rgb(255, 255, 255)", (
                f"Expected primary button white text in Light mode, got {start_btn_color}"
            )
            page.screenshot(path=str(LIGHT_SHOT), full_page=False)

            page.get_by_role("radio", name="Dark", exact=True).click()
            page.wait_for_timeout(160)
            dark_bg = page.evaluate(
                "() => getComputedStyle(document.body).backgroundColor"
            )
            assert dark_bg == "rgb(20, 19, 19)", f"Expected dark surface #141313, got {dark_bg}"
            page.screenshot(path=str(DARK_SHOT), full_page=False)

            page.get_by_role("radio", name="Light", exact=True).click()
            page.wait_for_timeout(160)

            # NumberStepper keyboard & button test
            inc_btn = page.get_by_role("button", name="Increase value Connections per download")
            inc_btn.click()
            conn_input = page.get_by_role("textbox", name="Connections per download")
            assert conn_input.input_value() == "9"
            conn_input.focus()
            page.keyboard.press("ArrowDown")
            assert conn_input.input_value() == "8"

            # Switch keyboard toggle
            route_switch = page.get_by_role("switch", name="Apply automated routing rule")
            assert route_switch.is_checked()
            route_switch.focus()
            page.keyboard.press("Space")
            assert not route_switch.is_checked()

            # Tabs keyboard navigation
            first_tab = page.get_by_role("tab", name="Card Variants")
            first_tab.focus()
            page.keyboard.press("ArrowRight")
            page.wait_for_timeout(150)
            assert page.get_by_text("No queued items").is_visible()

            # Modal open & Escape close
            page.get_by_role("button", name="Open Modal").click()
            dialog = page.get_by_role("dialog", name="Sample Modal Dialog")
            assert dialog.is_visible()
            page.keyboard.press("Escape")
            page.wait_for_timeout(200)
            assert not dialog.is_visible()

            # Toast notification
            page.get_by_role("button", name="Success Toast").click()
            page.get_by_text("Download complete").wait_for(state="visible", timeout=3000)

            # Virtualized 5,000-row table mounts only visible window
            virt_grid = page.get_by_role("grid", name="Virtualized 5000 rows table")
            virt_grid.wait_for(state="visible", timeout=3000)
            row_count = virt_grid.locator("[role='row']").count()
            assert 2 <= row_count < 80, (
                f"Expected virtualized DOM row count between 2 and 80, got {row_count}"
            )

            assert not external_requests, (
                f"External requests detected: {external_requests}"
            )
            assert not console_errors, f"Console errors: {console_errors}"
            assert not page_errors, f"Page errors: {page_errors}"

            browser.close()

        print("PASS: Tahap 2 Playwright Gallery & production bundle verification succeeded.")
        return 0
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


if __name__ == "__main__":
    sys.exit(main())
