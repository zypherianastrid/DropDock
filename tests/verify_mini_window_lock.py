import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 4181
BASE_URL = f"http://127.0.0.1:{PORT}"


def wait_for_server(url: str, timeout: float = 20.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=1.0) as resp:
                if resp.status == 200:
                    return
        except Exception:
            time.sleep(0.25)
    raise RuntimeError(f"Preview server did not start at {url}")


def main() -> int:
    server = subprocess.Popen(
        ["pnpm", "exec", "vite", "preview", "--port", str(PORT), "--strictPort", "--host", "127.0.0.1"],
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        shell=True,
    )
    try:
        wait_for_server(BASE_URL)
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 440, "height": 240})
            page.add_init_script(
                "window.__TAURI_INTERNALS__ = { metadata: { currentWindow: { label: 'mini' }, currentWebview: { label: 'mini' } }, invoke: async () => null };"
            )
            page.goto(f"{BASE_URL}/#/active", wait_until="networkidle")
            # Even when hash is #/active, mini window label must NEVER render ShellLayout sidebar
            assert page.get_by_text("All Downloads").count() == 0, (
                "Mini window must never render full ShellLayout UI"
            )
            browser.close()
        print("PLAYWRIGHT_MINI_WINDOW_LOCK_OK")
        return 0
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except Exception:
            server.kill()


if __name__ == "__main__":
    sys.exit(main())
