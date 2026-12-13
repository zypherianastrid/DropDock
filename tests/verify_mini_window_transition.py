import shutil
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
            (shutil.which("pnpm") or "pnpm.cmd"),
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
                viewport={"width": 448, "height": 264},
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

            page.get_by_test_id("mini-completed-body").wait_for()
            completed_metrics = page.get_by_test_id("mini-completed-body").evaluate(
                """(body) => {
                  const shell = document.querySelector('[data-testid="mini-window-shell"]');
                  const footer = body.querySelector("footer");
                  const sr = shell.getBoundingClientRect();
                  const fr = footer.getBoundingClientRect();
                  return {
                    shellH: Math.round(sr.height),
                    bottomPaddingPx: Math.round(sr.bottom - fr.bottom),
                    bodyOverflowY: getComputedStyle(body).overflowY,
                    bodyScrollHeight: body.scrollHeight,
                    bodyClientHeight: body.clientHeight,
                  };
                }"""
            )
            print("MINI_COMPLETED_METRICS:", completed_metrics)
            assert completed_metrics["shellH"] == 264, completed_metrics
            assert completed_metrics["bodyOverflowY"] == "hidden", completed_metrics
            assert (
                completed_metrics["bodyScrollHeight"]
                <= completed_metrics["bodyClientHeight"]
            ), completed_metrics
            assert 12 <= completed_metrics["bottomPaddingPx"] <= 20, completed_metrics

            # Minimize on Completed view does not dismiss the dialog
            page.get_by_role("button", name="Minimize window").click()
            page.wait_for_timeout(120)
            page.get_by_test_id("mini-completed-body").wait_for()

            page.screenshot(path=str(SHOT_DIR / "mini-completed-open.png"))
            page.get_by_test_id("mini-enter-main-btn").wait_for()
            footer_heights = page.evaluate(
                """() => Array.from(document.querySelectorAll("footer button")).map((b) => Math.round(b.getBoundingClientRect().height))"""
            )
            assert footer_heights == [32, 32, 32, 32], f"Expected uniform 32px footer buttons, got {footer_heights}"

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

            # 5) Verify MiniProgressView (468x564, 32 active segments) has NO outer scrollbar,
            #    Save To / Browse / Category bar below Speed Monitor, Enter button left of Pause,
            #    explicit inner pb-2 breathing room, pointer-events: none header brand drag target,
            #    and >= 24px bottom padding
            page.emulate_media(reduced_motion="no-preference")
            page.set_viewport_size({"width": 468, "height": 564})
            page.evaluate(
                """() => {
                  const key = "dropdock-preview-engine-v1";
                  const cur = JSON.parse(localStorage.getItem(key) || "{}");
                  const now = Date.now();
                  const segs = Array.from({ length: 32 }, (_, i) => ({
                    id: i,
                    downloadId: "dl-mini-progress-32",
                    segmentIndex: i,
                    startByte: i * 16000000,
                    endByte: (i + 1) * 16000000 - 1,
                    downloadedBytes: 600000,
                    status: "active",
                    speedBytesPerSec: 128000,
                    errorMessage: null,
                  }));
                  const item = {
                    id: "dl-mini-progress-32",
                    libraryId: "default",
                    url: "https://dl.example.com/Forza.rar",
                    finalUrl: null,
                    filename: "Forza_Horizon_4_--_fitgirl-repacks.site_--_.rar",
                    savePath: "C:\\\\Users\\\\DropDock\\\\Downloads\\\\Compressed\\\\Forza.rar",
                    tempPath: null,
                    category: "compressed",
                    status: "downloading",
                    totalBytes: 524288000,
                    downloadedBytes: 19200000,
                    speedBytesPerSec: 3670016,
                    resumable: true,
                    etag: null,
                    lastModified: null,
                    mimeType: "application/x-rar-compressed",
                    referrer: null,
                    userAgent: null,
                    headersJson: "{}",
                    expectedSha256: null,
                    verifiedHash: null,
                    integrityStatus: "none",
                    errorMessage: null,
                    priority: 0,
                    maxConnections: 32,
                    scheduledFor: null,
                    completedAt: null,
                    createdAt: now - 5000,
                    updatedAt: now,
                    sourceKind: "http",
                    torrentInfoHash: null,
                    torrentFilesJson: null,
                  };
                  cur.downloads = [...(cur.downloads || []), item];
                  cur.segments = { ...(cur.segments || {}), "dl-mini-progress-32": segs };
                  cur.miniState = {
                    mode: "progress",
                    detected: null,
                    downloadId: "dl-mini-progress-32",
                    download: item,
                    segments: segs,
                  };
                  cur.settings = { ...(cur.settings || {}), theme: "dark" };
                  localStorage.setItem(key, JSON.stringify(cur));
                }"""
            )
            page.goto(
                f"{BASE_URL}/?mode=progress&downloadId=dl-mini-progress-32#/mini",
                wait_until="domcontentloaded",
            )
            progress_body = page.get_by_test_id("mini-progress-body")
            progress_body.wait_for()
            page.get_by_test_id("mini-segments-scroll").wait_for()
            page.wait_for_timeout(260)
            layout_metrics = progress_body.evaluate(
                """(body) => {
                  const footer = body.querySelector("footer");
                  const sec = body.querySelector("section");
                  const segScroll = body.querySelector('[data-testid="mini-segments-scroll"]');
                  const brand = document.querySelector('[data-testid="mini-header-brand"]');
                  const speedMonitor = body.querySelector('[data-testid="mini-speed-monitor"]');
                  const destBar = body.querySelector('[data-testid="mini-destination-bar"]');
                  const saveBtn = body.querySelector('[data-testid="mini-save-to-btn"]');
                  const browseBtn = body.querySelector('[data-testid="mini-browse-btn"]');
                  const enterBtn = body.querySelector('[data-testid="mini-enter-main-btn"]');
                  const speedRect = speedMonitor ? speedMonitor.getBoundingClientRect() : null;
                  const destRect = destBar ? destBar.getBoundingClientRect() : null;
                  const saveRect = saveBtn ? saveBtn.getBoundingClientRect() : null;
                  const browseRect = browseBtn ? browseBtn.getBoundingClientRect() : null;
                  const enterRect = enterBtn ? enterBtn.getBoundingClientRect() : null;
                  const bodyRect = body.getBoundingClientRect();
                  const footerRect = footer ? footer.getBoundingClientRect() : null;
                  const secRect = sec ? sec.getBoundingClientRect() : null;
                  const scrollRect = segScroll ? segScroll.getBoundingClientRect() : null;
                  return {
                    bodyOverflowY: getComputedStyle(body).overflowY,
                    bodyScrollHeight: body.scrollHeight,
                    bodyClientHeight: body.clientHeight,
                    bottomPaddingPx: footerRect ? Math.round(bodyRect.bottom - footerRect.bottom) : 0,
                    innerGapPx: secRect && scrollRect ? Math.round(secRect.bottom - scrollRect.bottom) : 0,
                    footerGapPx: footerRect && secRect ? Math.round(footerRect.top - secRect.bottom) : 0,
                    idealWindowHeight: footerRect ? Math.ceil(footerRect.bottom + 24) : 0,
                    segHasScroll: segScroll ? segScroll.scrollHeight > segScroll.clientHeight : null,
                    brandPointerEvents: brand ? getComputedStyle(brand).pointerEvents : null,
                    destBelowSpeed: Boolean(speedRect && destRect && destRect.top >= speedRect.bottom),
                    browseRightOfSave: Boolean(saveRect && browseRect && browseRect.left >= saveRect.right),
                    hasEnterBtn: Boolean(enterRect && enterRect.width >= 24 && enterRect.height >= 24),
                  };
                }"""
            )
            print("MINI_PROGRESS_METRICS:", layout_metrics)
            assert layout_metrics["bodyOverflowY"] == "hidden", layout_metrics
            assert layout_metrics["bodyScrollHeight"] <= layout_metrics["bodyClientHeight"], layout_metrics
            assert 6 <= layout_metrics["innerGapPx"] <= 12, layout_metrics
            assert layout_metrics["footerGapPx"] <= 20, layout_metrics
            assert layout_metrics["bottomPaddingPx"] >= 24, layout_metrics
            assert layout_metrics["segHasScroll"] is True, layout_metrics
            assert layout_metrics["brandPointerEvents"] == "none", layout_metrics
            assert layout_metrics["destBelowSpeed"] is True, layout_metrics
            assert layout_metrics["browseRightOfSave"] is True, layout_metrics
            assert layout_metrics["hasEnterBtn"] is True, layout_metrics
            page.screenshot(path=str(SHOT_DIR / "mini-progress-clean.png"))

            # 6) Verify Detected view has reduced bottom padding (~12 px) and no
            #    clipped content below the footer (the previous 424 px height left
            #    ~59 px of blank area below the buttons).
            page.set_viewport_size({"width": 468, "height": 384})
            page.evaluate(
                """() => {
                  const key = "dropdock-preview-engine-v1";
                  const cur = JSON.parse(localStorage.getItem(key) || "{}");
                  const now = Date.now();
                  cur.pendingDetected = {
                    url: "https://cdn.example.org/download/asset.rar",
                    filename: "asset.rar",
                    totalBytes: 1_048_576,
                    resumable: true,
                    contentType: "application/x-rar-compressed",
                    etag: null,
                    headerSha256: null,
                    category: "compressed",
                    saveDir: "D:\\\\DropDock\\\\Downloads\\\\Compressed",
                    matchedRuleId: null,
                    matchedRuleName: null,
                    probing: false,
                    source: "browserExtension",
                    detectedAt: now,
                  };
                  cur.miniState = null;
                  cur.settings = { ...(cur.settings || {}), theme: "dark" };
                  localStorage.setItem(key, JSON.stringify(cur));
                }"""
            )
            page.goto(f"{BASE_URL}/?det={int(time.time()*1000)}#/mini", wait_until="domcontentloaded")
            page.get_by_test_id("mini-detected-body").wait_for(timeout=10000)
            page.get_by_text("asset.rar").wait_for(timeout=10000)
            page.wait_for_timeout(300)
            detected_metrics = page.evaluate(
                """() => {
                  const shell = document.querySelector('[data-testid="mini-window-shell"]');
                  const detectedBody = document.querySelector('[data-testid="mini-detected-body"]');
                  const footer = detectedBody ? detectedBody.querySelector("footer") : shell.querySelector("footer");
                  const sr = shell.getBoundingClientRect();
                  const fr = footer.getBoundingClientRect();
                  const computed = detectedBody ? getComputedStyle(detectedBody) : null;
                  return {
                    shellH: Math.round(sr.height),
                    detectedBodyPresent: Boolean(detectedBody),
                    footerBottomRelShell: Math.round(fr.bottom - sr.top),
                    bottomPaddingPx: Math.round(sr.bottom - fr.bottom),
                    bodyOverflowY: computed ? computed.overflowY : "hidden",
                    bodyScrollHeight: detectedBody ? detectedBody.scrollHeight : 0,
                    bodyClientHeight: detectedBody ? detectedBody.clientHeight : 0,
                    hasScheduleBtn: Boolean(document.querySelector('[data-testid="mini-schedule-btn"]')),
                    hasStartBtn: Boolean(
                      Array.from(document.querySelectorAll("button")).some(
                        (b) => /Start Download/i.test(b.textContent ?? ""),
                      )
                    ),
                  };
                }"""
            )
            print("MINI_DETECTED_METRICS:", detected_metrics)
            assert detected_metrics["shellH"] == 384, detected_metrics
            assert detected_metrics["bodyOverflowY"] == "hidden", detected_metrics
            assert (
                detected_metrics["bodyScrollHeight"]
                <= detected_metrics["bodyClientHeight"]
            ), detected_metrics
            assert 12 <= detected_metrics["bottomPaddingPx"] <= 20, detected_metrics
            assert detected_metrics["hasScheduleBtn"] is True, detected_metrics
            assert detected_metrics["hasStartBtn"] is True, detected_metrics
            page.screenshot(path=str(SHOT_DIR / "mini-detected-clean.png"))

            # Verify Minimize button on Detected view does not dismiss the dialog
            page.get_by_role("button", name="Minimize window").click()
            page.wait_for_timeout(120)
            page.get_by_test_id("mini-detected-body").wait_for()
            assert (
                page.get_by_test_id("mini-window-shell").get_attribute("data-mini-phase")
                == "open"
            )

            # 7) Verify Settings tab displays updated v1.3.0 in Updates & About cards
            page.set_viewport_size({"width": 1200, "height": 820})
            page.evaluate(
                """() => {
                  const key = "dropdock-preview-engine-v1";
                  const cur = JSON.parse(localStorage.getItem(key) || "{}");
                  cur.settings = { ...(cur.settings || {}), theme: "light" };
                  localStorage.setItem(key, JSON.stringify(cur));
                }"""
            )
            page.goto(f"{BASE_URL}/?s={int(time.time()*1000)}#/settings", wait_until="domcontentloaded")
            page.get_by_role("heading", name="Settings").wait_for()
            page.get_by_text("v1.3.0").first.wait_for()
            page.get_by_text("About Application").scroll_into_view_if_needed()
            page.wait_for_timeout(150)
            page.screenshot(path=str(SHOT_DIR / "settings-about-clean.png"))

            # 8) Verify Link Grabber workflow (/grabber via sidebar navigation)
            page.get_by_role("button", name="Link Grabber").first.click()
            page.get_by_role("heading", name="Link Grabber").wait_for()
            page.wait_for_timeout(250)
            url_box = page.get_by_label("Webpage URL")
            url_box.fill("https://releases.example.org/v1/")
            assert url_box.input_value() == "https://releases.example.org/v1/"
            page.get_by_role("button", name="Scan Links").click()
            page.get_by_text("release-assets-bundle.zip", exact=True).wait_for()
            page.get_by_text("dropdock-installer-win64.exe", exact=True).wait_for()
            page.screenshot(path=str(SHOT_DIR / "grabber-page-clean.png"))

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
