import shutil
from pathlib import Path
import json
import subprocess
import sys
import time
import urllib.request
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1426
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

            # 1) Open Active Downloads and click + New URL -> Add New Download modal
            page.goto(f"{BASE_URL}/#/active", wait_until="domcontentloaded")
            page.get_by_role("button", name="New URL").click()
            page.get_by_role("heading", name="Add New Download").wait_for()

            url_input = page.get_by_label("Download URL")
            url_input.fill("https://releases.ubuntu.com/24.04/ubuntu-24.04.1-desktop-arm64.iso")
            page.get_by_text("ubuntu-24.04.1-desktop-arm64.iso", exact=True).wait_for()
            page.wait_for_timeout(250)
            page.screenshot(path=str(SHOT_DIR / "tahap8-add-url.png"))

            # Start Download and verify it shows up in Active Downloads
            page.get_by_role("button", name="Start Download").click()
            page.get_by_role("grid", name="Downloads queue").get_by_text(
                "ubuntu-24.04.1-desktop-arm64.iso", exact=True
            ).wait_for()
            page.get_by_role("dialog").wait_for(state="hidden")
            assert page.get_by_text("1 active", exact=True).is_visible()

            # 2) Open Batch mode and queue 3 URLs
            page.get_by_role("button", name="New URL").click()
            page.get_by_role("radio", name="Batch URLs").click()
            batch_box = page.get_by_label("URLs (one per line)")
            batch_box.fill(
                "https://example.org/spec.pdf\n"
                "https://example.org/trailer.mp4\n"
                "https://example.org/source.tar.gz"
            )
            page.get_by_text("3 valid download URLs detected").wait_for()
            page.get_by_role("button", name="Add 3 Downloads").click()
            page.get_by_text("4 active", exact=True).wait_for()

            # 3) Test Mini Window UI at compact 520x500 size
            mini_page = context.new_page()
            mini_page.set_viewport_size({"width": 520, "height": 500})
            mini_page.on(
                "console",
                lambda msg: console_errors.append(msg.text)
                if msg.type == "error"
                else None,
            )
            mini_page.on("pageerror", lambda err: page_errors.append(str(err)))

            mini_page.goto(
                f"{BASE_URL}/?url=https://desktop.figma.com/win/x64/figma-desktop-win-x64-124.5.2.exe#/mini",
                wait_until="domcontentloaded",
            )
            mini_page.get_by_text("figma-desktop-win-x64-124.5.2.exe", exact=True).wait_for()
            mini_page.wait_for_timeout(250)
            mini_page.screenshot(path=str(SHOT_DIR / "tahap8-mini-window.png"))

            # Toggle Remember path for .exe files and click Download Later
            mini_page.locator("label").filter(
                has=mini_page.get_by_role("switch", name="Remember path for .exe files")
            ).click()
            mini_page.get_by_role("button", name="Download Later").click()
            mini_page.get_by_text("Ready to inspect detected downloads.").wait_for()

            # Verify Scheduled download and extension rule saved cleanly in localStorage
            state_raw = mini_page.evaluate(
                "() => localStorage.getItem('dropdock-preview-engine-v1')"
            )
            state = json.loads(state_raw)
            assert any(
                d["filename"] == "figma-desktop-win-x64-124.5.2.exe" and d["status"] == "scheduled"
                for d in state["downloads"]
            ), "Expected scheduled transfer from Download Later"
            assert any(
                r["pattern"] == ".exe" and r["targetCategory"] == "applications"
                for r in state["rules"]
            ), "Expected Remember .exe routing rule in store"

            # Verify zero console/page errors
            assert not console_errors, f"Console errors: {console_errors}"
            assert not page_errors, f"Page errors: {page_errors}"

            browser.close()
        print("Playwright Tahap 8 verification passed cleanly!", flush=True)
        return 0
    finally:
        subprocess.run(
            ["taskkill", "/F", "/T", "/PID", str(proc.pid)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        )


if __name__ == "__main__":
    sys.exit(main())
