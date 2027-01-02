# Browser Store Submission Checklist — DropDock Extension

Publishing to Chrome Web Store, Microsoft Edge Add-ons, and Mozilla Firefox Add-ons requires the maintainer's own developer accounts, identity verification, and one-time registration fee (Chrome Web Store: USD $5; Edge Add-ons & Firefox AMO: free). This checklist documents the exact ready-to-upload packages and permission justifications derived directly from `extension/manifests/chromium.json` and `extension/manifests/firefox.json`.

## Ready-to-Upload Packages (`source/extension/dist/`)

Build fresh archives at any time with:

```powershell
Set-Location source
pnpm build:extension
```

| Store | Artifact | Notes |
| :--- | :--- | :--- |
| **Chrome Web Store** | `extension/dist/dropdock-chrome-store.zip` | Stripped `key` field for CWS publishing |
| **Microsoft Edge Add-ons** | `extension/dist/dropdock-chrome-store.zip` | Same MV3 package accepted by Partner Center |
| **Mozilla Firefox Add-ons (AMO)** | `extension/dist/firefox/dropdock@dropdock.app.xpi` | Signed through AMO; uses Gecko ID `dropdock@dropdock.app`, `strict_min_version: 112.0` |

## Single-Purpose Statement

> Hands off browser downloads, link selections, media streams, cookies, and context menu actions directly to the user's locally installed DropDock Desktop Download Manager over Native Messaging.

## Permission Justifications (Copy-Ready)

| Permission | Justification |
| :--- | :--- |
| `downloads` | Intercepts browser downloads above the user's configured minimum size threshold so DropDock can accelerate them via multi-segment transfer, with instant fallback to the browser when declined or unreachable. |
| `nativeMessaging` | Communicates strictly with the local DropDock desktop native messaging host (`com.dropdock.host`) over stdio JSON. No external server or telemetry endpoint is contacted. |
| `contextMenus` | Adds "Download with DropDock" entries for links, images, audio, video, and pages. |
| `cookies` | Reads session cookies only for the exact URL being handed off to DropDock so authenticated or gated downloads work seamlessly on the user's local machine. Cookies are never transmitted to any third party. |
| `storage` | Stores local extension preferences such as capture state, excluded domains, and bypass settings. |
| `alarms` | Periodically checks native host connectivity and refreshes extension status badge safely inside MV3 service worker lifecycles. |
| `activeTab` | Reads the current tab URL when the user clicks the extension popup or invokes a download action. |
| `tabs` | Determines the source tab and referrer URL for accurate download handoff and cookie matching. |
| `host_permissions` (`http://*/*`, `https://*/*`) | Required so the content script and cookie lookup work on any website the user downloads from, without maintaining a hardcoded domain whitelist. |

## Privacy Policy Disclosure Summary

- **Data collected:** None sent to DropDock servers. Zero analytics, zero ads, zero telemetry.
- **Data handled locally:** Download URLs, filenames, MIME hints, referrer URLs, User-Agent, and scoped cookies are passed exclusively to the local DropDock desktop process on the user's device via Native Messaging (`com.dropdock.host`).
- **After publishing:** Record the assigned Chrome Web Store ID, Edge Add-ons Store ID, and AMO listing URL in `src-tauri/src/native_messaging.rs` and `README.md` / `README.id.md`.
