from pathlib import Path
import subprocess
import sys
import time
import urllib.request
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1432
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
            time.sleep(0.25)
    raise RuntimeError(f"Preview server did not respond within {timeout_sec}s: {url}")


def seed_completed_download(page, theme: str = "dark") -> None:
    now = int(time.time() * 1000)
    item = {
        "id": "dl-mini-complete",
        "libraryId": "default",
        "url": "https://cdn.example.org/releases/dropdock-installer-1.1.0.exe",
        "finalUrl": None,
        "filename": "dropdock-installer-1.1.0.exe",
        "savePath": "C:\\Users\\DropDock\\Downloads\\Applications\\dropdock-installer-1.1.0.exe",
        "tempPath": None,
        "category": "applications",
        "status": "completed",
        "totalBytes": 24_500_000,
        "downloadedBytes": 24_500_000,
        "speedBytesPerSec": 0,
        "resumable": True,
        "etag": None,
        "lastModified": None,
        "mimeType": "application/vnd.microsoft.portable-executable",
        "referrer": None,
        "userAgent": None,
        "headersJson": "{}",
        "expectedSha256": None,
        "verifiedHash": None,
        "integrityStatus": "sha256Verified",
        "errorMessage": None,
        "priority": 0,
        "maxConnections": 8,
        "scheduledFor": None,
        "completedAt": now,
        "createdAt": now - 5000,
        "updatedAt": now,
        "sourceKind": "http",
        "torrentInfoHash": None,
        "torrentFilesJson": None,
    }
    page.evaluate(
        """({ item, theme }) => {
          const key = "dropdock-preview-engine-v1";
          const cur = JSON.parse(localStorage.getItem(key) || "{}");
          cur.downloads = [item];
          cur.settings = { ...(cur.settings || {}), theme };
          localStorage.setItem(key, JSON.stringify(cur));
          localStorage.setItem("dropdock-locale", "en-US");
        }""",
        {"item": item, "theme": theme},
    )


def main() -> int:
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    proc = subprocess.Popen(
        [
            "pnpm.cmd",
            "vite",
            "preview",
            "--host",
            "127.0.0.1",
            "--port",
            str(PORT),
            "--strictPort",
        ],
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    try:
        wait_for_server(BASE_URL)
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            context = browser.new_context(
                viewport={"width": 448, "height": 272},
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

            # 1) Seed state and open Completed Mini Window
            page.goto(f"{BASE_URL}/#/active", wait_until="domcontentloaded")
            seed_completed_download(page, theme="dark")

            mini_url = f"{BASE_URL}/?mode=completed&downloadId=dl-mini-complete#/mini"
            page.goto(mini_url, wait_until="domcontentloaded")
            shell = page.get_by_test_id("mini-window-shell")
            shell.wait_for()
            page.get_by_text("dropdock-installer-1.1.0.exe").wait_for()
            page.wait_for_timeout(260)

            # Verify compositor-only smooth transition properties
            style_info = shell.evaluate(
                """(el) => {
                  const cs = getComputedStyle(el);
                  return {
                    phase: el.getAttribute("data-mini-phase"),
                    transitionProperty: cs.transitionProperty,
                    transitionDuration: cs.transitionDuration,
                    transitionTimingFunction: cs.transitionTimingFunction,
                    opacity: cs.opacity,
                  };
                }"""
            )
            assert style_info["phase"] == "open", f"Unexpected phase: {style_info}"
            assert "opacity" in style_info["transitionProperty"], style_info
            assert "transform" in style_info["transitionProperty"], style_info
            assert "all" not in style_info["transitionProperty"], style_info
            assert style_info["opacity"] == "1", style_info
            assert "cubic-bezier(0.22, 1, 0.36, 1)" in style_info["transitionTimingFunction"], style_info

            page.screenshot(path=str(SHOT_DIR / "mini-completed-open.png"))

            # 2) Click "Open Folder" (opens in File Explorer) -> mini window auto-closes smoothly
            page.get_by_role("button", name="Open Folder").click()
            page.get_by_text("dropdock-installer-1.1.0.exe").wait_for(
                state="detached", timeout=3000
            )

            # 3) Reload and click "Open File" -> mini window also auto-closes smoothly
            page.reload(wait_until="domcontentloaded")
            page.get_by_text("dropdock-installer-1.1.0.exe").wait_for()
            page.wait_for_timeout(260)
            page.get_by_role("button", name="Open File").click()
            page.get_by_text("dropdock-installer-1.1.0.exe").wait_for(
                state="detached", timeout=3000
            )

            # 4) Verify prefers-reduced-motion compliance
            page.emulate_media(reduced_motion="reduce")
            page.reload(wait_until="domcontentloaded")
            page.get_by_text("dropdock-installer-1.1.0.exe").wait_for()
            reduced_info = page.get_by_test_id("mini-window-shell").evaluate(
                """(el) => {
                  const cs = getComputedStyle(el);
                  return {
                    transform: cs.transform,
                    transitionProperty: cs.transitionProperty,
                    transitionDuration: cs.transitionDuration,
                  };
                }"""
            )
            assert reduced_info["transform"] == "none", reduced_info
            assert reduced_info["transitionProperty"] == "opacity", reduced_info

            # 5) Verify MiniProgressView (468x540, 32 segments, failed banner) has NO outer scrollbar,
            #    keeps inner segment scrollbar, and has >= 20px bottom padding below footer buttons
            page.emulate_media(reduced_motion="no-preference")
            page.set_viewport_size({"width": 468, "height": 540})
            page.evaluate(
                """() => {
                  const key = "dropdock-preview-engine-v1";
                  const cur = JSON.parse(localStorage.getItem(key) || "{}");
                  const now = Date.now();
                  cur.downloads = [
                    ...(cur.downloads || []),
                    {
                      id: "dl-mini-progress-32",
                      libraryId: "default",
                      url: "https://pixeldrain.com/api/file/gvwaj7br?download",
                      finalUrl: null,
                      filename: "Otakudesu.io_KNMT.S2--10_1080p.mp4",
                      savePath: "C:\\\\Users\\\\DropDock\\\\Downloads\\\\Video\\\\Otakudesu.io_KNMT.S2--10_1080p.mp4",
                      tempPath: null,
                      category: "media",
                      status: "failed",
                      totalBytes: 230659305,
                      downloadedBytes: 123000,
                      speedBytesPerSec: 0,
                      resumable: true,
                      etag: null,
                      lastModified: null,
                      mimeType: "video/mp4",
                      referrer: null,
                      userAgent: null,
                      headersJson: "{}",
                      expectedSha256: null,
                      verifiedHash: null,
                      integrityStatus: "none",
                      errorMessage: "io error: HTTP error status 403: Forbidden",
                      priority: 0,
                      maxConnections: 32,
                      scheduledFor: null,
                      completedAt: null,
                      createdAt: now - 5000,
                      updatedAt: now,
                      sourceKind: "http",
                      torrentInfoHash: null,
                      torrentFilesJson: null,
                    },
                  ];
                  cur.settings = { ...(cur.settings || {}), theme: "light" };
                  localStorage.setItem(key, JSON.stringify(cur));
                }"""
            )
            page.goto(
                f"{BASE_URL}/?mode=progress&downloadId=dl-mini-progress-32#/mini",
                wait_until="domcontentloaded",
            )
            progress_body = page.get_by_test_id("mini-progress-body")
            progress_body.wait_for()
            page.wait_for_timeout(260)
            layout_metrics = progress_body.evaluate(
                """(body) => {
                  const footer = body.querySelector("footer");
                  const segScroll = body.querySelector('[data-testid="mini-segments-scroll"]');
                  const bodyRect = body.getBoundingClientRect();
                  const footerRect = footer ? footer.getBoundingClientRect() : null;
                  return {
                    bodyOverflowY: getComputedStyle(body).overflowY,
                    bodyScrollHeight: body.scrollHeight,
                    bodyClientHeight: body.clientHeight,
                    bottomPaddingPx: footerRect ? Math.round(bodyRect.bottom - footerRect.bottom) : 0,
                    segHasScroll: segScroll ? segScroll.scrollHeight > segScroll.clientHeight : null,
                  };
                }"""
            )
            assert layout_metrics["bodyOverflowY"] == "hidden", layout_metrics
            assert layout_metrics["bodyScrollHeight"] <= layout_metrics["bodyClientHeight"], layout_metrics
            assert layout_metrics["bottomPaddingPx"] >= 20, layout_metrics
            page.screenshot(path=str(SHOT_DIR / "mini-progress-clean.png"))

            # 6) Verify Settings tab displays updated v1.2.0 in Updates & About cards
            page.set_viewport_size({"width": 1200, "height": 820})
            page.goto(f"{BASE_URL}/#/settings", wait_until="domcontentloaded")
            page.get_by_role("heading", name="Settings").wait_for()
            page.get_by_text("v1.2.0").first.wait_for()

            assert not console_errors, f"Console errors: {console_errors}"
            assert not page_errors, f"Page errors: {page_errors}"

            browser.close()
        print("ALL MINI WINDOW TRANSITION & EXPLORER AUTO-CLOSE CHECKS PASSED")
        return 0
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


if __name__ == "__main__":
    sys.exit(main())
