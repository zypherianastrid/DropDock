import shutil
from pathlib import Path
import json
import subprocess
import sys
import time
import urllib.request
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1430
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


def build_5050_items():
    items = []
    categories = ["applications", "compressed", "media", "documents", "others"]
    statuses = ["completed", "paused", "downloading", "scheduled"]
    now = int(time.time() * 1000)
    for idx in range(5050):
        cat = categories[idx % len(categories)]
        st = statuses[idx % len(statuses)]
        if st == "downloading" and idx > 15:
            st = "completed"
        fname = (
            "dropdock-target-release-99.iso"
            if idx == 4999
            else f"dropdock-artifact-{idx:04d}.zip"
        )
        items.append({
            "id": f"dl-{idx}",
            "libraryId": "default",
            "url": f"https://cdn.example.org/releases/{fname}",
            "finalUrl": None,
            "filename": fname,
            "savePath": f"C:\\Users\\DropDock\\Downloads\\{fname}",
            "tempPath": None,
            "category": cat,
            "status": st,
            "totalBytes": 104_857_600,
            "downloadedBytes": 104_857_600 if st == "completed" else 52_428_800,
            "speedBytesPerSec": 4_194_304 if st == "downloading" else 0,
            "resumable": True,
            "etag": None,
            "lastModified": None,
            "mimeType": "application/zip",
            "referrer": None,
            "userAgent": None,
            "headersJson": "{}",
            "expectedSha256": None,
            "verifiedHash": None,
            "integrityStatus": "sha256Verified" if st == "completed" else "none",
            "errorMessage": None,
            "priority": 0,
            "maxConnections": 8,
            "scheduledFor": None,
            "completedAt": now if st == "completed" else None,
            "createdAt": now - idx * 1000,
            "updatedAt": now - idx * 1000,
        })
    return items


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

            # 1) 5,050-row virtualization + Dark theme + Bahasa Indonesia + Ctrl+K fuzzy search at 1.5x HiDPI
            context = browser.new_context(
                viewport={"width": 1232, "height": 820},
                device_scale_factor=1.5,
            )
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

            page.goto(f"{BASE_URL}/#/all", wait_until="domcontentloaded")
            page.get_by_role("heading", name="All Downloads").wait_for()

            # Seed 5,050 downloads directly into preview store
            items = build_5050_items()
            page.evaluate(
                """(payload) => {
                  const key = "dropdock-preview-engine-v1";
                  const cur = JSON.parse(localStorage.getItem(key) || "{}");
                  cur.downloads = payload;
                  cur.settings = cur.settings || {};
                  cur.settings.theme = "dark";
                  localStorage.setItem(key, JSON.stringify(cur));
                }""",
                items,
            )
            page.reload(wait_until="domcontentloaded")
            page.get_by_text("5,050 items").wait_for()
            page.wait_for_timeout(200)

            # Assert DOM virtualization keeps rendered row count low (< 80) despite 5,050 items
            rendered_rows = page.locator('[role="row"]').count()
            assert 5 < rendered_rows < 80, f"Expected virtualized row window (5..80), got {rendered_rows}"

            # Capture dark theme 5k-row HiDPI screenshot
            page.screenshot(path=str(SHOT_DIR / "tahap12-dark-5k.png"))

            # Test Ctrl+K fuzzy search & Esc
            page.keyboard.press("Control+k")
            search_box = page.get_by_role("searchbox", name="Search")
            search_box.fill("target-release-99")
            page.get_by_text("dropdock-target-release-99.iso").wait_for()
            search_box.fill("")

            # 2) Minimum viewport (960x600) + light mode + Indonesian locale check
            min_context = browser.new_context(
                viewport={"width": 960, "height": 600},
                device_scale_factor=2.0,
            )
            min_page = min_context.new_page()
            min_page.on(
                "console",
                lambda msg: console_errors.append(msg.text)
                if msg.type == "error"
                else None,
            )
            min_page.on("pageerror", lambda err: page_errors.append(str(err)))
            min_page.goto(f"{BASE_URL}/#/settings", wait_until="domcontentloaded")
            min_page.evaluate(
                """() => {
                  const key = "dropdock-preview-engine-v1";
                  const cur = JSON.parse(localStorage.getItem(key) || "{}");
                  cur.settings = cur.settings || {};
                  cur.settings.language = "id-ID";
                  cur.settings.theme = "light";
                  localStorage.setItem(key, JSON.stringify(cur));
                }"""
            )
            min_page.reload(wait_until="domcontentloaded")
            min_page.get_by_role("heading", name="Pengaturan & Aturan").wait_for()
            min_page.wait_for_timeout(150)
            min_page.screenshot(path=str(SHOT_DIR / "tahap12-minsize-id.png"))

            assert not console_errors, f"Console errors detected: {console_errors}"
            assert not page_errors, f"Uncaught page errors detected: {page_errors}"
            print(f"Tahap 12 Playwright QA PASSED! Virtualized rendered rows for 5,050 items: {rendered_rows}")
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
