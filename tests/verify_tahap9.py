import shutil
from pathlib import Path
import re
import subprocess
import sys
import time
import urllib.request
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1427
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

            # 1) Open Settings -> General tab & verify all controls + corrupt import rejection
            page.goto(f"{BASE_URL}/#/settings", wait_until="domcontentloaded")
            page.get_by_role("heading", name="Settings & Rules").wait_for()
            page.get_by_role("switch", name="Start at login").wait_for()
            page.get_by_role("switch", name="Show live speed in tray tooltip").wait_for()

            toggle_switch(page, "Start at login")
            page.wait_for_timeout(150)
            page.screenshot(path=str(SHOT_DIR / "tahap9-general.png"))

            # Test corrupt Settings JSON import rejection
            page.get_by_role("button", name="Import Settings").click()
            page.get_by_label("Settings JSON").fill("{corrupt-json")
            page.get_by_role("button", name="Apply Imported Settings").click()
            page.get_by_text("Invalid", exact=False).or_(
                page.get_by_text("Expected", exact=False)
            ).or_(page.get_by_text("JSON", exact=False)).first.wait_for()
            page.get_by_role("button", name="Cancel").click()

            # 2) Speed & Connection tab
            page.get_by_role("tab", name="Speed & Connection").click()
            page.get_by_text("Bandwidth & Proxy").wait_for()
            page.get_by_role("radio", name="Custom").click()

            speed_input = page.get_by_label("Speed Limit (KB/s)")
            speed_input.fill("0")
            page.get_by_role("button", name="Apply").first.click()
            page.get_by_text("Speed limit must be greater than 0 KB/s").wait_for()

            speed_input.fill("2048")
            page.get_by_role("button", name="Apply").first.click()
            page.get_by_text("≈ 2.0 MB/s").wait_for()

            toggle_switch(page, "Adaptive voice throttling")
            page.get_by_text("Throttle speed cap").wait_for()
            page.wait_for_timeout(200)
            page.screenshot(path=str(SHOT_DIR / "tahap9-speed.png"))

            # Reload and verify persistence
            page.reload(wait_until="domcontentloaded")
            page.get_by_role("tab", name="Speed & Connection").click()
            assert page.get_by_label("Speed Limit (KB/s)").input_value() == "2048"

            # 3) File Routing & Rules tab (Built-in rules + CRUD + reorder + persistence)
            page.get_by_role("tab", name="File Routing & Rules").click()
            page.get_by_text("Disk Images & ISOs", exact=True).wait_for()
            initial_rule_count = page.locator("ol li").count()
            assert initial_rule_count >= 14, f"Expected >= 14 built-in rules, got {initial_rule_count}"

            page.get_by_role("button", name="Add Rule").first.click()
            page.get_by_label("Rule Name").fill("ISO Disk Images")
            page.get_by_label("Pattern").fill(".iso")
            page.get_by_role("button", name="Save Rule").click()
            page.get_by_text("ISO Disk Images", exact=True).wait_for()

            page.get_by_role("button", name="Add Rule").click()
            page.get_by_label("Rule Name").fill("GitHub Assets")
            page.get_by_label("Pattern").fill("github.com")
            page.get_by_role("button", name="Save Rule").click()
            page.get_by_text("GitHub Assets", exact=True).wait_for()

            page.get_by_role("button", name="Move up: GitHub Assets").click()
            page.wait_for_timeout(200)
            rule_texts = page.locator("ol li").all_inner_texts()
            gh_idx = next(i for i, txt in enumerate(rule_texts) if "GitHub Assets" in txt)
            iso_idx = next(i for i, txt in enumerate(rule_texts) if "ISO Disk Images" in txt)
            assert gh_idx < iso_idx, f"Expected GitHub Assets above ISO Disk Images, got {gh_idx} vs {iso_idx}"
            page.reload(wait_until="domcontentloaded")
            page.get_by_role("tab", name="File Routing & Rules").click()
            page.get_by_text("GitHub Assets", exact=True).wait_for()
            page.screenshot(path=str(SHOT_DIR / "tahap9-routing.png"))

            # 4) Schedule tab
            page.get_by_role("tab", name="Schedule").click()
            page.get_by_text("Queue Time Windows").wait_for()
            page.get_by_text("Window start time").wait_for()
            page.get_by_role("button", name="Sun").click()
            page.wait_for_timeout(150)
            page.screenshot(path=str(SHOT_DIR / "tahap9-schedule.png"))

            # 5) Advanced tab
            page.get_by_role("tab", name="Advanced").click()
            page.get_by_text("Temporary Cache & Storage").wait_for()
            clear_btn = page.get_by_role("button", name=re.compile(r"^Clear Cache \("))
            clear_btn.wait_for()
            btn_text = clear_btn.inner_text()
            assert btn_text != "Clear Cache (0 B)", f"Expected non-zero initial cache size, got: {btn_text}"
            page.wait_for_timeout(150)
            page.screenshot(path=str(SHOT_DIR / "tahap9-advanced.png"))

            clear_btn.click()
            page.get_by_role("button", name="Clear Cache (0 B)").wait_for()

            # 6) Extensions tab (right of Advanced)
            page.get_by_role("tab", name="Extensions").click()
            page.get_by_text("Browser Extension Installer").wait_for()
            page.get_by_text("Google Chrome").first.wait_for()
            page.get_by_text("Mozilla Firefox").first.wait_for()
            page.get_by_role("button", name="Open Browser & Copy Path", exact=True).click()
            page.get_by_text("Native host registered for Google Chrome", exact=False).wait_for()
            page.get_by_text("Complete setup in Google Chrome (Load unpacked)").wait_for()
            page.screenshot(path=str(SHOT_DIR / "tahap9-extensions.png"))

            assert not console_errors, f"Console errors detected: {console_errors}"
            assert not page_errors, f"Uncaught page errors detected: {page_errors}"
            print("Tahap 9 Playwright E2E + visual verification PASSED!")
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
