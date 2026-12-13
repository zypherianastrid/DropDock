import shutil
from pathlib import Path
import json
import subprocess
import sys
import time
import urllib.request
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1425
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


def build_seed_payload(bulk_count: int = 0) -> dict:
    now = int(time.time() * 1000)
    downloads = [
        {
            "id": "dl-ubuntu",
            "libraryId": "default",
            "url": "https://releases.ubuntu.com/24.04/ubuntu-24.04.1-desktop-amd64.iso",
            "finalUrl": "https://mirror.init7.net/ubuntu-releases/24.04/ubuntu-24.04.1-desktop-amd64.iso",
            "filename": "ubuntu-24.04.1-desktop-amd64.iso",
            "savePath": "C:\\Users\\DropDock\\Downloads\\Applications\\ubuntu-24.04.1-desktop-amd64.iso",
            "tempPath": "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\cache\\dl-ubuntu.part",
            "category": "applications",
            "status": "downloading",
            "totalBytes": 5800 * 1024 * 1024,
            "downloadedBytes": 2950 * 1024 * 1024,
            "speedBytesPerSec": 48 * 1024 * 1024,
            "resumable": True,
            "etag": '"ubuntu-24041"',
            "lastModified": None,
            "mimeType": "application/x-iso9660-image",
            "referrer": "https://ubuntu.com/download/desktop",
            "userAgent": None,
            "headersJson": "{}",
            "expectedSha256": None,
            "verifiedHash": None,
            "integrityStatus": "none",
            "errorMessage": None,
            "priority": 10,
            "maxConnections": 8,
            "scheduledFor": None,
            "completedAt": None,
            "createdAt": now - 60000,
            "updatedAt": now,
        },
        {
            "id": "dl-ffmpeg",
            "libraryId": "default",
            "url": "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
            "finalUrl": None,
            "filename": "ffmpeg-master-latest-win64-gpl.zip",
            "savePath": "C:\\Users\\DropDock\\Downloads\\Compressed\\ffmpeg-master-latest-win64-gpl.zip",
            "tempPath": None,
            "category": "compressed",
            "status": "completed",
            "totalBytes": 142 * 1024 * 1024,
            "downloadedBytes": 142 * 1024 * 1024,
            "speedBytesPerSec": 0,
            "resumable": True,
            "etag": '"ffmpeg-latest"',
            "lastModified": None,
            "mimeType": "application/zip",
            "referrer": None,
            "userAgent": None,
            "headersJson": "{}",
            "expectedSha256": "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2",
            "verifiedHash": "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2",
            "integrityStatus": "sha256Verified",
            "errorMessage": None,
            "priority": 0,
            "maxConnections": 8,
            "scheduledFor": None,
            "completedAt": now - 120000,
            "createdAt": now - 240000,
            "updatedAt": now - 120000,
        },
        {
            "id": "dl-paused",
            "libraryId": "default",
            "url": "https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-6.12.tar.xz",
            "finalUrl": None,
            "filename": "linux-6.12.tar.xz",
            "savePath": "C:\\Users\\DropDock\\Downloads\\Compressed\\linux-6.12.tar.xz",
            "tempPath": None,
            "category": "compressed",
            "status": "paused",
            "totalBytes": 148 * 1024 * 1024,
            "downloadedBytes": 64 * 1024 * 1024,
            "speedBytesPerSec": 0,
            "resumable": True,
            "etag": None,
            "lastModified": None,
            "mimeType": "application/x-xz",
            "referrer": None,
            "userAgent": None,
            "headersJson": "{}",
            "expectedSha256": None,
            "verifiedHash": None,
            "integrityStatus": "none",
            "errorMessage": None,
            "priority": 0,
            "maxConnections": 8,
            "scheduledFor": None,
            "completedAt": None,
            "createdAt": now - 300000,
            "updatedAt": now - 50000,
        },
        {
            "id": "dl-failed",
            "libraryId": "default",
            "url": "https://assets.example.org/broken-installer.msi",
            "finalUrl": None,
            "filename": "broken-installer.msi",
            "savePath": "C:\\Users\\DropDock\\Downloads\\Applications\\broken-installer.msi",
            "tempPath": None,
            "category": "applications",
            "status": "failed",
            "totalBytes": 210 * 1024 * 1024,
            "downloadedBytes": 18 * 1024 * 1024,
            "speedBytesPerSec": 0,
            "resumable": True,
            "etag": None,
            "lastModified": None,
            "mimeType": "application/x-msi",
            "referrer": None,
            "userAgent": None,
            "headersJson": "{}",
            "expectedSha256": None,
            "verifiedHash": None,
            "integrityStatus": "none",
            "errorMessage": "Connection reset by peer",
            "priority": 0,
            "maxConnections": 4,
            "scheduledFor": None,
            "completedAt": None,
            "createdAt": now - 90000,
            "updatedAt": now - 30000,
        },
        {
            "id": "dl-scheduled",
            "libraryId": "default",
            "url": "https://dumps.wikimedia.org/enwiki/latest/enwiki-latest.xml.bz2",
            "finalUrl": None,
            "filename": "enwiki-latest.xml.bz2",
            "savePath": "C:\\Users\\DropDock\\Downloads\\Documents\\enwiki-latest.xml.bz2",
            "tempPath": None,
            "category": "documents",
            "status": "scheduled",
            "totalBytes": 22000 * 1024 * 1024,
            "downloadedBytes": 0,
            "speedBytesPerSec": 0,
            "resumable": True,
            "etag": None,
            "lastModified": None,
            "mimeType": "application/x-bzip2",
            "referrer": None,
            "userAgent": None,
            "headersJson": "{}",
            "expectedSha256": None,
            "verifiedHash": None,
            "integrityStatus": "none",
            "errorMessage": None,
            "priority": 5,
            "maxConnections": 8,
            "scheduledFor": now + 3600000,
            "completedAt": None,
            "createdAt": now - 10000,
            "updatedAt": now - 10000,
        },
    ]

    for idx in range(bulk_count):
        downloads.append(
            {
                "id": f"bulk-{idx}",
                "libraryId": "default",
                "url": f"https://cdn.example.org/datasets/shard-{idx:04d}.parquet",
                "finalUrl": None,
                "filename": f"shard-{idx:04d}.parquet",
                "savePath": f"C:\\Users\\DropDock\\Downloads\\Others\\shard-{idx:04d}.parquet",
                "tempPath": None,
                "category": "others",
                "status": "paused",
                "totalBytes": 50 * 1024 * 1024,
                "downloadedBytes": 10 * 1024 * 1024,
                "speedBytesPerSec": 0,
                "resumable": True,
                "etag": None,
                "lastModified": None,
                "mimeType": "application/octet-stream",
                "referrer": None,
                "userAgent": None,
                "headersJson": "{}",
                "expectedSha256": None,
                "verifiedHash": None,
                "integrityStatus": "none",
                "errorMessage": None,
                "priority": 0,
                "maxConnections": 4,
                "scheduledFor": None,
                "completedAt": None,
                "createdAt": now - 1000 - idx,
                "updatedAt": now - 1000 - idx,
            }
        )

    segments = {
        "dl-ubuntu": [
            {
                "id": 1,
                "downloadId": "dl-ubuntu",
                "segmentIndex": 0,
                "startByte": 0,
                "endByte": 725 * 1024 * 1024 - 1,
                "downloadedBytes": 725 * 1024 * 1024,
                "status": "completed",
                "speedBytesPerSec": 0,
                "errorMessage": None,
            },
            {
                "id": 2,
                "downloadId": "dl-ubuntu",
                "segmentIndex": 1,
                "startByte": 725 * 1024 * 1024,
                "endByte": 1450 * 1024 * 1024 - 1,
                "downloadedBytes": 610 * 1024 * 1024,
                "status": "active",
                "speedBytesPerSec": 16 * 1024 * 1024,
                "errorMessage": None,
            },
            {
                "id": 3,
                "downloadId": "dl-ubuntu",
                "segmentIndex": 2,
                "startByte": 1450 * 1024 * 1024,
                "endByte": 2175 * 1024 * 1024 - 1,
                "downloadedBytes": 520 * 1024 * 1024,
                "status": "active",
                "speedBytesPerSec": 16 * 1024 * 1024,
                "errorMessage": None,
            },
            {
                "id": 4,
                "downloadId": "dl-ubuntu",
                "segmentIndex": 3,
                "startByte": 2175 * 1024 * 1024,
                "endByte": 2900 * 1024 * 1024 - 1,
                "downloadedBytes": 495 * 1024 * 1024,
                "status": "active",
                "speedBytesPerSec": 16 * 1024 * 1024,
                "errorMessage": None,
            },
        ]
    }

    return {
        "libraries": [
            {
                "id": "default",
                "name": "Personal Downloads",
                "rootDir": "C:\\Users\\DropDock\\Downloads",
                "isDefault": True,
                "createdAt": now - 500000,
                "updatedAt": now - 500000,
            }
        ],
        "settings": {
            "activeLibraryId": "default",
            "startAtLogin": False,
            "runInBackground": True,
            "automaticUpdates": True,
            "clipboardMonitoring": True,
            "defaultDownloadBehavior": "startImmediately",
            "askWhereToSave": False,
            "desktopNotifications": True,
            "playSoundOnComplete": True,
            "theme": "light",
            "language": "en-US",
            "showSpeedInTray": True,
            "speedLimitKbps": None,
            "adaptiveThrottling": False,
            "adaptiveThrottlePercent": 25,
            "connectionsPerDownload": 8,
            "simultaneousDownloads": 3,
            "totalConnections": 24,
            "autoRetryFailedSegments": True,
            "proxyMode": "system",
            "proxyHost": "",
            "proxyPort": 8080,
            "proxyUsername": None,
            "proxyPassword": None,
            "scheduleWindowEnabled": True,
            "scheduleStartTime": "00:00",
            "scheduleStopTime": "06:00",
            "scheduleActiveDays": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"],
            "onQueueCompletion": "doNothing",
            "pauseOnBatteryPower": False,
            "interceptBrowserDownloads": True,
            "minimumInterceptSizeKb": 1024,
            "autoVerifySha256": True,
            "tempCachePath": "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\cache",
        },
        "downloads": downloads,
        "segments": segments,
        "rules": [],
        "history": [],
    }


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
            context = browser.new_context(viewport={"width": 1440, "height": 900})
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

            # 1) Seed multi-state preview dataset and load Active Downloads
            seed = build_seed_payload(bulk_count=0)
            page.goto(f"{BASE_URL}/#/active", wait_until="networkidle")
            page.evaluate(
                "(payload) => localStorage.setItem('dropdock-preview-engine-v1', JSON.stringify(payload))",
                seed,
            )
            page.reload(wait_until="networkidle")

            page.get_by_text("ubuntu-24.04.1-desktop-amd64.iso", exact=True).wait_for()
            assert page.get_by_text("1 active", exact=True).is_visible()
            assert page.get_by_text("broken-installer.msi", exact=True).is_visible()
            assert page.get_by_text("Connection reset by peer").is_visible()
            page.wait_for_timeout(250)
            page.screenshot(path=str(SHOT_DIR / "tahap7-active.png"))

            # 2) Test right-click context menu & navigate to Detail view
            row = page.get_by_role("row").filter(has_text="ubuntu-24.04.1-desktop-amd64.iso").first
            row.click(button="right")
            page.get_by_role("menuitem", name="Properties").wait_for()
            page.get_by_role("menuitem", name="Properties").click()
            page.get_by_role("heading", name="ubuntu-24.04.1-desktop-amd64.iso").wait_for()
            page.get_by_text("Segment Connections").wait_for()
            page.get_by_text("#01").wait_for()
            page.get_by_text("#04").wait_for()
            page.wait_for_timeout(250)
            page.screenshot(path=str(SHOT_DIR / "tahap7-detail.png"))

            # 3) Navigate to Completed and test Verify Checksum modal
            page.get_by_role("button", name="Completed").click()
            page.get_by_text("ffmpeg-master-latest-win64-gpl.zip", exact=True).wait_for()
            assert page.get_by_text("SHA-256 Verified").is_visible()
            page.get_by_role("button", name="Verify Checksum ffmpeg-master-latest-win64-gpl.zip").click()
            page.get_by_role("heading", name="Verify File Checksum").wait_for()
            page.get_by_role("button", name="Verify Hash").click()
            page.get_by_text("Computed Hash").wait_for()
            page.get_by_role("button", name="Cancel").click()

            # 4) Check Paused & Scheduled pages
            page.get_by_role("button", name="Paused").click()
            page.get_by_text("linux-6.12.tar.xz", exact=True).wait_for()
            page.get_by_role("button", name="Scheduled").click()
            page.get_by_text("Off-Peak Nightly Window").wait_for()
            page.get_by_text("enwiki-latest.xml.bz2", exact=True).wait_for()

            # 5) Navigate to Documents category & verify filtering + Fuse search
            page.get_by_role("button", name="Documents").click()
            page.get_by_text("enwiki-latest.xml.bz2", exact=True).wait_for()

            search = page.get_by_role("searchbox")
            search.fill("enwiki")
            assert page.get_by_text("enwiki-latest.xml.bz2", exact=True).is_visible()
            search.fill("")

            # 6) Seed 5,000 rows in All Downloads and verify virtualizer + multi-select + smooth scroll
            print("[step 6] seeding 5,005 rows...", flush=True)
            bulk_seed = build_seed_payload(bulk_count=5000)
            page.evaluate(
                "(payload) => localStorage.setItem('dropdock-preview-engine-v1', JSON.stringify(payload))",
                bulk_seed,
            )
            page.goto(f"{BASE_URL}/#/all", wait_until="domcontentloaded")
            page.reload(wait_until="domcontentloaded")
            page.get_by_text("5,005 items", exact=True).wait_for(timeout=15000)
            print("[step 6] 5,005 items loaded", flush=True)

            mounted_before = page.locator('[role="row"]').count()
            assert 5 < mounted_before < 120, f"Expected virtualized rows, saw {mounted_before}"
            print(f"[step 6] virtualized rows mounted: {mounted_before}", flush=True)

            scroller = page.locator(".dropdock-scroll").last
            scroller.evaluate("(el) => { el.scrollTop = 18000; }")
            page.wait_for_timeout(300)
            page.screenshot(path=str(SHOT_DIR / "tahap7-5000rows.png"))
            print("[step 6] scrolled virtualized list", flush=True)

            # Multi-select visible virtualized rows with Shift+Click and confirm Bulk Selection bar appears
            page.get_by_text("shard-0301.parquet", exact=True).click(timeout=5000)
            page.get_by_text("shard-0303.parquet", exact=True).click(modifiers=["Shift"], timeout=5000)
            page.get_by_text("3 selected").wait_for(timeout=5000)
            page.get_by_role("button", name="Clear").click(timeout=5000)
            print("[step 6] bulk selection verified", flush=True)

            # Verify no horizontal overflow & zero console/page errors
            overflow = page.evaluate(
                "() => document.documentElement.scrollWidth > window.innerWidth"
            )
            assert not overflow, "Unexpected horizontal overflow detected"
            assert not console_errors, f"Console errors: {console_errors}"
            assert not page_errors, f"Page errors: {page_errors}"

            browser.close()
        print("Playwright Tahap 7 verification passed cleanly!", flush=True)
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
