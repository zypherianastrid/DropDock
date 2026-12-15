import sys
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
CONTENT_JS = ROOT / "extension" / "dist" / "chromium" / "content.js"


def main() -> int:
    assert CONTENT_JS.is_file(), f"Missing built extension content script: {CONTENT_JS}"
    script_src = CONTENT_JS.read_text(encoding="utf-8")

    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        page = browser.new_page(viewport={"width": 1280, "height": 800})
        page.set_content("""
            <html>
              <head><title>Awesome Rust Tutorial - YouTube</title></head>
              <body style="margin:0;padding:40px;height:2400px;">
                <video id="ytplayer" width="640" height="360" style="width:640px;height:360px;background:#000;"></video>
              </body>
            </html>
        """)
        page.evaluate("""() => {
            window.__sentMessages = [];
            window.chrome = {
                runtime: {
                    sendMessage: (msg, cb) => {
                        window.__sentMessages.push(msg);
                        if (cb) cb({ ok: true });
                    }
                }
            };
        }""")
        page.evaluate(script_src)

        video = page.locator("#ytplayer")
        video.hover()
        host = page.locator("#dropdock-floating-video-host")
        host.wait_for(state="visible", timeout=3000)

        btn = host.locator("button")
        assert btn.inner_text().strip() == "Download", f"Expected 'Download', got {btn.inner_text()!r}"
        v_box = video.bounding_box()
        b_box = btn.bounding_box()
        assert v_box and b_box
        # Anchored near top-right corner of the video
        assert abs((v_box["x"] + v_box["width"]) - (b_box["x"] + b_box["width"]) - 12) <= 4
        assert abs(b_box["y"] - (v_box["y"] + 12)) <= 4

        # Scroll down past the video -> button must NOT stick to viewport
        page.evaluate("window.scrollTo(0, 1200)")
        page.wait_for_timeout(100)
        assert not host.is_visible(), "Floating button must not stay sticky when video scrolls offscreen"

        page.evaluate("window.scrollTo(0, 0)")
        video.hover()
        host.wait_for(state="visible", timeout=3000)
        btn.click()
        sent = page.evaluate("() => window.__sentMessages")
        assert len(sent) == 1, f"Expected 1 message, got {sent}"
        assert sent[0]["type"] == "enqueue_video_url"
        assert sent[0]["title"] == "Awesome Rust Tutorial", f"Unexpected title: {sent[0]}"

        browser.close()
    print("PLAYWRIGHT_FLOATING_VIDEO_BUTTON_OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
