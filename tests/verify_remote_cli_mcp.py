import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
ARTIFACTS_DIR = Path(
    r"C:\Users\Administrator\.gemini\antigravity\brain\c8f0d99a-f1ea-4ed5-aa8d-2826e7ff8ed1\screenshots"
)
ARTIFACTS_DIR.mkdir(parents=True, exist_ok=True)
PORT = 4177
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
            page = browser.new_page(viewport={"width": 1440, "height": 900})

            page.goto(f"{BASE_URL}/#/settings", wait_until="networkidle")
            page.get_by_role("tab", name="Extensions").click()

            page.get_by_text("Automation API, CLI, MCP & Multi-Device").wait_for(timeout=5000)
            page.get_by_role("button", name="Start Server").click()
            page.get_by_text("Remote Active").wait_for(timeout=5000)
            assert page.get_by_text("Phone-to-PC: http://127.0.0.1:6800/remote").is_visible()
            assert page.get_by_text("JSON-RPC (aria2): http://127.0.0.1:6800/jsonrpc").is_visible()

            page.get_by_role("button", name="Generate Pairing Code").click()
            page.get_by_text("482910").wait_for(timeout=5000)

            page.get_by_role("button", name="Discover LAN").click()
            page.get_by_text("LAN: Workstation-LAN (192.168.1.24:6800)").wait_for(timeout=5000)

            page.locator("text=Automation API, CLI, MCP & Multi-Device").scroll_into_view_if_needed()
            page.screenshot(path=str(ARTIFACTS_DIR / "12-settings-remote-mcp-devices.png"))

            browser.close()
        print("PLAYWRIGHT_REMOTE_CLI_MCP_OK")
        return 0
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except Exception:
            server.kill()


if __name__ == "__main__":
    sys.exit(main())
