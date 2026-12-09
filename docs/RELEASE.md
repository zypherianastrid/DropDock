# DropDock Release & Browser Extension Publication Guide

This guide documents manual publication steps for DropDock desktop builds and companion browser extensions.

## 1. Browser Extension Identifiers

- **Native Messaging Host Name**: `com.dropdock.host`
- **Chromium / Edge Deterministic Extension ID** (via static `key` in `extension/manifests/chromium.json`):
  `ffdpjpdblnadfdbgdmmmlhkkjmoldegn`
- **Firefox Gecko ID** (in `extension/manifests/firefox.json`):
  `dropdock@dropdock.app`

When DropDock launches on Windows, it automatically writes the native host manifests to `%LOCALAPPDATA%\DropDock\NativeMessaging\` and registers them under `HKCU\Software\{Google\Chrome,Microsoft\Edge,Mozilla}\NativeMessagingHosts\com.dropdock.host` without requiring administrator rights. Uninstalling via the NSIS installer removes these registry keys and manifests cleanly (`src-tauri/windows/hooks.nsh`).

## 2. Building the Browser Extension Bundles

```bat
pnpm build:extension
```

Outputs:
- `extension/dist/chromium/` — Manifest V3 package for Google Chrome & Microsoft Edge
- `extension/dist/firefox/` — Manifest V3 package for Mozilla Firefox

## 3. Manual Store Publication Steps

1. **Chrome Web Store**:
   - Zip the contents inside `extension/dist/chromium/` (`manifest.json`, `background.js`, `types.js`, `popup.html`, `popup.css`, `popup.js`, `icons/`).
   - Note: Strip or confirm store-assigned ID handling if switching from self-hosted/unpacked testing, then update `CHROMIUM_EXTENSION_ID` in `src-tauri/src/native_messaging.rs` and `chromium.json` if the Chrome Web Store assigns a new production key/ID.
   - Upload to the Chrome Web Store Developer Dashboard and provide host-permission justifications (`downloads`, `nativeMessaging`, `cookies`, `contextMenus` for authenticated multi-segment download handoff).
2. **Microsoft Edge Add-ons**:
   - Zip the same `extension/dist/chromium/` folder and upload via Partner Center (Edge Add-ons).
3. **Mozilla Add-ons (AMO)**:
   - Zip the contents inside `extension/dist/firefox/` and submit via Add-on Developer Hub (`dropdock@dropdock.app`).

## 4. Local Unpacked Testing (Windows)

1. Run DropDock once so `HKCU` native messaging entries exist.
2. Open `edge://extensions` or `chrome://extensions`, enable **Developer mode**, click **Load unpacked**, and select `extension\dist\chromium\`.
3. For Firefox, open `about:debugging#/runtime/this-firefox`, click **Load Temporary Add-on…**, and pick `extension\dist\firefox\manifest.json`.

## 5. Auto-Updater Signing Keys & `latest.json` (GitHub Releases)

DropDock uses `tauri-plugin-updater` with Ed25519 minisign signatures configured in `src-tauri/tauri.conf.json` (`plugins.updater`). Before publishing your first signed release:

1. Generate your production signing keypair (keep the `.key` file secret outside git):
   ```bat
   pnpm tauri signer generate -w C:\secure\dropdock-updater.key
   ```
2. Replace `plugins.updater.pubkey` in `src-tauri/tauri.conf.json` with the contents of `dropdock-updater.key.pub`.
3. Set `TAURI_SIGNING_PRIVATE_KEY` (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if encrypted) in CI or your release shell before running `scripts\build-final.bat` with updater artifact creation enabled.
4. Upload the signed NSIS installer and upload `latest.json` to GitHub Releases matching:
   ```json
   {
     "version": "1.0.1",
     "notes": "Release notes summary",
     "pub_date": "2026-12-09T10:00:00Z",
     "platforms": {
       "windows-x86_64": {
         "signature": "<contents of .nsis.zip.sig>",
         "url": "https://github.com/dropdock/dropdock/releases/download/v1.0.1/DropDock_1.0.1_x64-setup.nsis.zip"
       }
     }
   }
   ```

## 6. Code Signing & Windows SmartScreen Notice

- Installers built without a valid Authenticode code-signing certificate trigger a **Microsoft Defender SmartScreen ("Windows protected your PC")** prompt when run on external machines.
- Sign both `dropdock.exe` and `DropDock_*_x64-setup.exe` with `signtool.exe` before public release. Updater integrity remains independently protected by `tauri-plugin-updater` Ed25519 signature verification.
- **Uninstaller Cleanup**: `src-tauri/windows/hooks.nsh` removes per-user `HKCU` Native Messaging registry entries and `%LOCALAPPDATA%\DropDock\NativeMessaging\` cleanly without elevation.
