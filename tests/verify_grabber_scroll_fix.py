import json
import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
PORT = 1445
BASE_URL = f"http://127.0.0.1:{PORT}"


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
    pnpm = shutil.which("pnpm") or "pnpm.cmd"
    proc = subprocess.Popen(
        [pnpm, "vite", "preview", "--host", "127.0.0.1", "--port", str(PORT), "--strictPort"],
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        wait_for_server(BASE_URL)
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1280, "height": 800})
            errors: list[str] = []
            page.on("pageerror", lambda err: errors.append(f"PAGEERROR: {err}"))
            page.on(
                "console",
                lambda msg: errors.append(f"CONSOLE {msg.type}: {msg.text}")
                if msg.type == "error"
                else None,
            )

            links = [
                {
                    "url": f"https://fitgirl-repacks.site/link-{i}/",
                    "filename": "download.bin",
                    "extension": "bin",
                    "category": "others",
                    "sourceKind": "link",
                    "label": f"Game Repack {i}",
                    "pageUrl": "https://fitgirl-repacks.site/page/2/",
                    "isDirectFile": False,
                }
                for i in range(753)
            ]
            init_script = f"""
            window.__TAURI_INTERNALS__ = {{
                metadata: {{
                    currentWindow: {{ label: 'main' }},
                    currentWebview: {{ label: 'main' }},
                }},
                invoke: async (cmd, args) => {{
                    if (cmd === 'grab_page_links') {{
                        return {{
                            rootUrl: args.url,
                            pageTitle: 'FitGirl Repacks',
                            pagesScanned: 1,
                            links: {json.dumps(links)},
                            warnings: []
                        }};
                    }}
                    if (cmd === 'get_app_metadata') return {{ name: 'DropDock', version: '1.3.0' }};
                    if (cmd === 'list_downloads' || cmd === 'list_routing_rules' || cmd === 'consume_pending_cli_urls') return [];
                    if (cmd === 'list_libraries') return [{{ id: 'default', name: 'Personal Downloads', rootDir: 'C:\\\\Users\\\\DropDock\\\\Downloads', isDefault: true }}];
                    if (cmd === 'get_settings') return {{ theme: 'light', language: 'en-US', speedLimitKbps: null }};
                    if (cmd === 'get_storage_info') return {{ availableBytes: 100000000000, totalBytes: 500000000000 }};
                    if (cmd.startsWith('plugin:event|')) return 0;
                    return null;
                }},
                transformCallback: () => 0,
            }};
            """
            page.add_init_script(init_script)
            page.goto(f"{BASE_URL}/#/grabber", wait_until="networkidle")

            page.get_by_label("Webpage URL").fill("https://fitgirl-repacks.site/page/2/")
            page.get_by_role("button", name="Scan Links").click()
            page.wait_for_selector("text=753 links", timeout=5000)

            # Uncheck all
            page.locator("label:has(input[aria-label='Select all'])").click()
            page.wait_for_selector("text=0 of 753 selected", timeout=5000)

            # Scroll to item 20 and select 1 link
            labels = page.locator("ul li label")
            labels.nth(20).scroll_into_view_if_needed()
            labels.nth(20).click()
            page.wait_for_selector("text=1 of 753 selected", timeout=5000)

            # Scroll to item 750 and select another link
            labels.nth(750).scroll_into_view_if_needed()
            labels.nth(750).click()
            page.wait_for_selector("text=2 of 753 selected", timeout=5000)

            metrics = page.evaluate("""() => {
                const shell = document.querySelector('.h-screen.w-screen');
                const header = document.querySelector('header');
                return {
                    docScrollTop: document.documentElement.scrollTop,
                    bodyScrollTop: document.body.scrollTop,
                    shellScrollTop: shell ? shell.scrollTop : -1,
                    shellOverflow: shell ? getComputedStyle(shell).overflow : null,
                    headerTop: header ? header.getBoundingClientRect().top : -1,
                };
            }""")
            print("Metrics:", metrics)

            assert metrics["docScrollTop"] == 0, f"Unexpected docScrollTop: {metrics}"
            assert metrics["bodyScrollTop"] == 0, f"Unexpected bodyScrollTop: {metrics}"
            assert metrics["shellScrollTop"] == 0, f"Unexpected shellScrollTop: {metrics}"
            assert metrics["headerTop"] == 0, f"Header scrolled off-screen: {metrics}"
            assert not errors, f"Console/page errors: {errors}"

            browser.close()
            print("PASS: Link Grabber 753-link selection does not cause white screen.")
            return 0
    finally:
        proc.terminate()
        proc.wait(timeout=5)


if __name__ == "__main__":
    sys.exit(main())
