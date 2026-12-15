import json
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
SHOT_DIR = Path(
    r"C:\Users\Administrator\.gemini\antigravity\brain\c8f0d99a-f1ea-4ed5-aa8d-2826e7ff8ed1\screenshots"
)
SHOT_DIR.mkdir(parents=True, exist_ok=True)


def wait_for_server(url: str, timeout: float = 20.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=1) as r:
                if r.status == 200:
                    return
        except Exception:
            time.sleep(0.25)
    raise RuntimeError(f"Preview server did not start at {url}")


def main() -> int:
    proc = subprocess.Popen(
        ["cmd", "/c", "pnpm", "vite", "preview", "--port", "4179", "--host", "127.0.0.1", "--strictPort"],
        cwd=str(ROOT),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        base_url = "http://127.0.0.1:4179"
        wait_for_server(base_url)

        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            context = browser.new_context(viewport={"width": 468, "height": 420}, device_scale_factor=1)
            page = context.new_page()

            # Seed preview state for Progress (8 segments)
            now = int(time.time() * 1000)
            segs = [
                {
                    "id": i + 1,
                    "downloadId": "yt-8seg",
                    "segmentIndex": i,
                    "startByte": i * 7_287_500,
                    "endByte": (i + 1) * 7_287_500 - 1,
                    "downloadedBytes": 1_700_000,
                    "status": "active",
                    "speedBytesPerSec": 450_000,
                    "errorMessage": None,
                }
                for i in range(8)
            ]
            dl_item = {
                "id": "yt-8seg",
                "libraryId": "default",
                "url": "https://www.youtube.com/watch?v=jNQXAC9IVRw",
                "finalUrl": None,
                "filename": "Is rust actually faster (I tested).mp4",
                "savePath": "C:\\Downloads\\Video\\Is rust actually faster (I tested).mp4",
                "tempPath": None,
                "category": "video",
                "status": "downloading",
                "totalBytes": 58_300_000,
                "downloadedBytes": 13_600_000,
                "speedBytesPerSec": 3_700_000,
                "resumable": True,
                "etag": None,
                "lastModified": None,
                "mimeType": "video/mp4",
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
                "createdAt": now - 4000,
                "updatedAt": now,
                "sourceKind": "http",
                "torrentInfoHash": None,
                "torrentFilesJson": None,
                "mirrorUrls": [],
                "proxyOverride": None,
                "browserMode": True,
            }
            preview_state = {
                "downloads": [dl_item],
                "segments": {"yt-8seg": segs},
                "pendingDetected": None,
                "miniState": {
                    "mode": "progress",
                    "detected": None,
                    "downloadId": "yt-8seg",
                    "download": dl_item,
                    "segments": segs,
                },
            }

            page.add_init_script(
                f"if (!localStorage.getItem('dropdock-preview-engine-v1')) {{ localStorage.setItem('dropdock-preview-engine-v1', {json.dumps(json.dumps(preview_state))}); }}"
            )
            page.goto(f"{base_url}/#/mini?mode=progress&downloadId=yt-8seg", wait_until="networkidle")
            page.locator("[data-testid='mini-progress-body']").wait_for(state="visible", timeout=5000)
            page.wait_for_timeout(300)

            measured_h = page.evaluate("""() => {
                const hdr = document.querySelector('header');
                const stg = document.querySelector('.dd-mini-stage');
                return Math.ceil(hdr.getBoundingClientRect().height + stg.getBoundingClientRect().height) + 2;
            }""")
            assert measured_h > 500, f"Expected unshrunk 8-segment height > 500, got {measured_h}"
            page.set_viewport_size({"width": 468, "height": measured_h})
            page.wait_for_timeout(150)

            metrics = page.evaluate("""() => {
                const footer = document.querySelector("[data-testid='mini-progress-body'] footer");
                const rect = footer.getBoundingClientRect();
                return { bottom: rect.bottom, innerH: window.innerHeight };
            }""")
            pad_bottom = metrics["innerH"] - metrics["bottom"]
            assert 12 <= pad_bottom <= 28, f"Unexpected bottom padding in Progress: {pad_bottom}px ({metrics})"
            shot1 = SHOT_DIR / "mini-progress-8seg-fixed.png"
            page.screenshot(path=str(shot1))
            print(f"PROGRESS_8SEG_OK height={measured_h} pad_bottom={pad_bottom:.1f}px -> {shot1}")

            # Scenario 2: Detected (video page with Quality & Format selector)
            detected_payload = {
                "url": "https://www.youtube.com/watch?v=jNQXAC9IVRw",
                "filename": "Is rust actually faster (I tested).mp4",
                "totalBytes": 58_300_000,
                "resumable": True,
                "contentType": "video/mp4",
                "etag": None,
                "headerSha256": None,
                "category": "video",
                "saveDir": "C:\\Downloads\\Video",
                "matchedRuleId": None,
                "matchedRuleName": None,
                "probing": False,
                "source": "floating-video-button",
                "detectedAt": now,
                "isVideoPage": True,
            }
            preview_state["pendingDetected"] = detected_payload
            preview_state["miniState"] = {
                "mode": "detected",
                "detected": detected_payload,
                "downloadId": None,
                "download": None,
                "segments": [],
            }
            page.set_viewport_size({"width": 468, "height": 384})
            page.evaluate(
                "(data) => localStorage.setItem('dropdock-preview-engine-v1', JSON.stringify(data))",
                preview_state,
            )
            page.goto(f"{base_url}/#/mini?mode=detected", wait_until="networkidle")
            page.reload(wait_until="networkidle")
            page.locator("[data-testid='mini-detected-body']").wait_for(state="visible", timeout=5000)
            page.wait_for_timeout(300)

            det_h = page.evaluate("""() => {
                const hdr = document.querySelector('header');
                const stg = document.querySelector('.dd-mini-stage');
                return Math.ceil(hdr.getBoundingClientRect().height + stg.getBoundingClientRect().height) + 2;
            }""")
            page.set_viewport_size({"width": 468, "height": det_h})
            page.wait_for_timeout(150)
            det_metrics = page.evaluate("""() => {
                const footer = document.querySelector("[data-testid='mini-detected-body'] footer");
                const rect = footer.getBoundingClientRect();
                return { bottom: rect.bottom, innerH: window.innerHeight };
            }""")
            det_pad = det_metrics["innerH"] - det_metrics["bottom"]
            assert 10 <= det_pad <= 26, f"Unexpected bottom padding in Detected: {det_pad}px ({det_metrics})"
            shot2 = SHOT_DIR / "mini-detected-video-quality.png"
            page.screenshot(path=str(shot2))
            print(f"DETECTED_VIDEO_OK height={det_h} pad_bottom={det_pad:.1f}px -> {shot2}")

            browser.close()
        return 0
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except Exception:
            proc.kill()


if __name__ == "__main__":
    sys.exit(main())
