import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
SCREENSHOT_PATH = ROOT / "test-results" / "tahap1-shell.png"


def wait_for_server(url: str, timeout: float = 15.0) -> None:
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
    SCREENSHOT_PATH.parent.mkdir(parents=True, exist_ok=True)

    proc = subprocess.Popen(
        [(shutil.which("pnpm") or "pnpm.cmd"), "vite", "preview", "--port", "1421", "--strictPort"],
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )

    try:
        url = "http://localhost:1421"
        wait_for_server(url)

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
                if not req.url.startswith("http://localhost:1421")
                and not req.url.startswith("data:")
                else None,
            )

            page.goto(url, wait_until="networkidle")
            page.evaluate("() => document.fonts.ready")

            # Verify title bar geometry & branding
            header = page.locator("header").first
            header_box = header.bounding_box()
            assert header_box is not None and abs(header_box["height"] - 48) <= 1, (
                f"Expected header height 48px, got {header_box}"
            )
            assert page.get_by_text("DropDock", exact=True).is_visible()

            # Verify sidebar width (w-56 = 224px)
            aside = page.locator("aside").first
            aside_box = aside.bounding_box()
            assert aside_box is not None and abs(aside_box["width"] - 224) <= 1, (
                f"Expected sidebar width 224px, got {aside_box}"
            )

            # Verify Windows caption buttons
            for label in ("Minimize window", "Maximize window", "Close window"):
                btn = page.get_by_role("button", name=label)
                assert btn.is_visible(), f"Missing caption button: {label}"
                box = btn.bounding_box()
                assert box is not None and abs(box["width"] - 44) <= 1, (
                    f"Caption button {label} width expected 44px, got {box}"
                )

            # Verify design-matched typography & sections
            h1 = page.get_by_role("heading", name="Active Downloads")
            assert h1.is_visible()
            h1_style = h1.evaluate(
                "el => ({ fontSize: getComputedStyle(el).fontSize, fontFamily: getComputedStyle(el).fontFamily })"
            )
            assert h1_style["fontSize"] == "22px", f"Unexpected H1 font-size: {h1_style}"
            assert "Instrument Sans" in h1_style["fontFamily"], (
                f"Unexpected H1 font-family: {h1_style}"
            )

            # Verify sidebar nav items & interactive state change
            paused_btn = page.get_by_role("button", name="Paused")
            paused_btn.click()
            assert paused_btn.get_attribute("aria-current") == "page"
            active_btn = page.get_by_role("button", name="Active 0")
            active_btn.click()
            assert active_btn.get_attribute("aria-current") == "page"

            # Verify Ctrl+K focuses search field
            page.keyboard.press("Control+k")
            focused_placeholder = page.evaluate(
                "() => document.activeElement?.getAttribute('placeholder')"
            )
            assert focused_placeholder == "Search downloads... (Ctrl+K)", (
                f"Ctrl+K did not focus search input: {focused_placeholder}"
            )

            # Verify offline-only (zero external CDN requests)
            assert not external_requests, (
                f"External requests detected: {external_requests}"
            )
            assert not console_errors, f"Console errors: {console_errors}"
            assert not page_errors, f"Page errors: {page_errors}"

            page.screenshot(path=str(SCREENSHOT_PATH), full_page=False)
            browser.close()

        print("PASS: Tahap 1 Playwright verification succeeded.")
        return 0
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


if __name__ == "__main__":
    sys.exit(main())
