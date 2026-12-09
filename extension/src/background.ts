import {
  DEFAULT_EXTENSION_STATE,
  type DetectedMediaItem,
  detectMediaStreamFromUrl,
  detectVideoFormatFromUrl,
  type ExtensionState,
  isDomainExcluded,
  isHttpDownloadUrl,
  mergeMediaCandidates,
  NATIVE_HOST_NAME,
  type NativeEnqueueRequest,
  type NativeEnqueueResponse,
  type NativePingResponse,
  type NativeRequest,
  type NativeResponse,
  normalizeDomain,
  normalizeMediaBridgeUrl,
  type PopupMessage,
  STORAGE_KEY_STATE,
  shouldFailOpenBySize,
} from "./types.js";

const STORAGE_KEY_RECENT = "dropdock_recent_download_ids_v1";
const STORAGE_KEY_ALT_BYPASS = "dropdock_alt_bypass_urls_v1";
const ALT_BYPASS_TTL_MS = 15_000;

const CONTEXT_MENU_ID = "download-with-dropdock";
const ALARM_HEALTH_PING = "dropdock-health-ping";
const ALARM_CLEAR_FLASH = "dropdock-clear-flash";

interface ChromeDownloadDeltaItem {
  id: number;
  url?: string;
  finalUrl?: string;
  referrer?: string;
  filename?: string;
  mime?: string;
  fileSize?: number;
  totalBytes?: number;
}

interface ChromeSuggestArg {
  filename?: string;
  conflictAction?: string;
}

interface WebRequestHeadersDetails {
  tabId: number;
  url: string;
  statusCode?: number;
  responseHeaders?: Array<{ name?: string; value?: string }>;
}

interface MessageSenderLike {
  tab?: { id?: number; url?: string; title?: string };
}

interface MinimalBrowserApi {
  runtime: {
    lastError?: { message?: string };
    sendNativeMessage: (
      application: string,
      message: NativeRequest,
      callback?: (response: NativeResponse) => void,
    ) => Promise<NativeResponse> | undefined;
    onInstalled: { addListener: (cb: () => void) => void };
    onStartup: { addListener: (cb: () => void) => void };
    getManifest?: () => { version?: string };
    getBrowserInfo?: () => Promise<{ name?: string; version?: string }>;
    onMessage: {
      addListener: (
        cb: (
          message: PopupMessage,
          sender: MessageSenderLike,
          sendResponse: (resp: unknown) => void,
        ) => boolean | undefined,
      ) => void;
    };
  };
  storage: {
    local: {
      get: (keys: string | string[]) => Promise<Record<string, unknown>>;
      set: (items: Record<string, unknown>) => Promise<void>;
    };
  };
  downloads: {
    onCreated: {
      addListener: (cb: (item: ChromeDownloadDeltaItem) => void) => void;
    };
    onDeterminingFilename?: {
      addListener: (
        cb: (
          item: ChromeDownloadDeltaItem,
          suggest: (arg?: ChromeSuggestArg) => void,
        ) => boolean | undefined,
      ) => void;
    };
    cancel: (id: number) => Promise<void>;
    erase: (query: { id: number }) => Promise<number[]>;
  };
  cookies?: {
    getAll: (details: {
      url: string;
    }) => Promise<Array<{ name: string; value: string }>>;
  };
  contextMenus: {
    removeAll: (cb?: () => void) => Promise<void> | void;
    create: (props: { id: string; title: string; contexts: string[] }) => void;
    onClicked: {
      addListener: (
        cb: (info: {
          menuItemId: string | number;
          linkUrl?: string;
          selectionText?: string;
          pageUrl?: string;
        }) => void,
      ) => void;
    };
  };
  action: {
    setBadgeText: (details: { text: string; tabId?: number }) => Promise<void>;
    setBadgeBackgroundColor: (details: {
      color: string;
      tabId?: number;
    }) => Promise<void>;
  };
  alarms: {
    create: (
      name: string,
      info: { periodInMinutes?: number; delayInMinutes?: number },
    ) => void;
    onAlarm: { addListener: (cb: (alarm: { name: string }) => void) => void };
  };
  webRequest?: {
    onHeadersReceived?: {
      addListener: (
        cb: (details: WebRequestHeadersDetails) => void,
        filter: { urls: string[]; types?: string[] },
        extraInfoSpec?: string[],
      ) => void;
    };
    onCompleted?: {
      addListener: (
        cb: (details: WebRequestHeadersDetails) => void,
        filter: { urls: string[]; types?: string[] },
        extraInfoSpec?: string[],
      ) => void;
    };
  };
  tabs?: {
    onRemoved?: { addListener: (cb: (tabId: number) => void) => void };
    onUpdated?: {
      addListener: (
        cb: (
          tabId: number,
          changeInfo: { url?: string; title?: string },
          tab?: { id?: number; url?: string; title?: string },
        ) => void,
      ) => void;
    };
    get?: (
      tabId: number,
      cb?: (tab: { id?: number; url?: string; title?: string }) => void,
    ) => Promise<{ id?: number; url?: string; title?: string }> | undefined;
    sendMessage?: (
      tabId: number,
      message: unknown,
      cb?: (resp?: unknown) => void,
    ) => Promise<unknown> | undefined;
  };
}

interface TabMediaBucket {
  pageUrl?: string;
  pageTitle?: string;
  items: DetectedMediaItem[];
}

const tabMediaMap = new Map<number, TabMediaBucket>();

function normalizeNavigationKey(rawUrl: string | undefined): string | null {
  if (!rawUrl) return null;
  try {
    const parsed = new URL(rawUrl);
    if (
      parsed.hostname.includes("youtube.com") &&
      parsed.pathname === "/watch"
    ) {
      return `yt-watch:${parsed.searchParams.get("v") ?? ""}`;
    }
    return `${parsed.origin}${parsed.pathname}`;
  } catch {
    return rawUrl;
  }
}

function readHeaderValue(
  headers: Array<{ name?: string; value?: string }> | undefined,
  targetName: string,
): string | undefined {
  if (!headers) return undefined;
  const lower = targetName.toLowerCase();
  for (const h of headers) {
    if (h.name?.toLowerCase() === lower && h.value) {
      return h.value;
    }
  }
  return undefined;
}

export function getCapturedMediaForTab(tabId: number): TabMediaBucket {
  return (
    tabMediaMap.get(tabId) ?? {
      items: [],
    }
  );
}

export function clearCapturedMediaForTab(tabId: number): void {
  tabMediaMap.delete(tabId);
}

export function recordCapturedMediaForTab(
  tabId: number,
  details: {
    url: string;
    pageTitle?: string | null;
    pageUrl?: string | null;
    responseHeaders?: Array<{ name?: string; value?: string }>;
  },
): DetectedMediaItem[] {
  if (tabId < 0) return [];
  const prevBucket = tabMediaMap.get(tabId) ?? { items: [] };
  const pageTitle = details.pageTitle ?? prevBucket.pageTitle;
  const pageUrl = details.pageUrl ?? prevBucket.pageUrl;

  const headerMimeType = readHeaderValue(
    details.responseHeaders,
    "content-type",
  );
  const contentLengthStr = readHeaderValue(
    details.responseHeaders,
    "content-length",
  );
  const headerContentLength = contentLengthStr
    ? Number(contentLengthStr)
    : undefined;

  const detected = detectMediaStreamFromUrl(details.url, {
    pageTitle,
    headerContentLength,
    headerMimeType,
  });
  if (!detected) return prevBucket.items;

  const merged = mergeMediaCandidates(prevBucket.items, [detected], 16);
  tabMediaMap.set(tabId, {
    pageUrl,
    pageTitle,
    items: merged,
  });
  return merged;
}

function notifyTabMediaUpdated(
  api: MinimalBrowserApi,
  tabId: number,
  items: DetectedMediaItem[],
): void {
  if (!api.tabs?.sendMessage) return;
  try {
    const maybe = api.tabs.sendMessage(
      tabId,
      {
        type: "dropdock_media_updated",
        items,
      },
      () => {
        void api.runtime?.lastError;
      },
    );
    if (maybe && typeof (maybe as Promise<unknown>).catch === "function") {
      void (maybe as Promise<unknown>).catch(() => {});
    }
  } catch {
    // Tab might not have content script ready yet
  }
}

function getApi(): MinimalBrowserApi {
  const g = globalThis as unknown as {
    browser?: MinimalBrowserApi;
    chrome?: MinimalBrowserApi;
  };
  const api = g.chrome ?? g.browser;
  if (!api) {
    throw new Error("Extension runtime API unavailable");
  }
  return api;
}

async function readState(): Promise<ExtensionState> {
  const api = getApi();
  const data = await api.storage.local.get(STORAGE_KEY_STATE);
  const raw = data[STORAGE_KEY_STATE];
  if (raw && typeof raw === "object") {
    return { ...DEFAULT_EXTENSION_STATE, ...(raw as Partial<ExtensionState>) };
  }
  return { ...DEFAULT_EXTENSION_STATE };
}

async function writeState(
  patch: Partial<ExtensionState>,
): Promise<ExtensionState> {
  const api = getApi();
  const current = await readState();
  const next: ExtensionState = { ...current, ...patch };
  await api.storage.local.set({ [STORAGE_KEY_STATE]: next });
  await updateIdleBadge(next);
  return next;
}

async function updateIdleBadge(state: ExtensionState): Promise<void> {
  const api = getApi();
  if (!state.enabled) {
    await api.action.setBadgeBackgroundColor({ color: "#68707A" });
    await api.action.setBadgeText({ text: "OFF" });
    return;
  }
  if (!state.hostConnected && state.lastCheckedAt > 0) {
    await api.action.setBadgeBackgroundColor({ color: "#D97706" });
    await api.action.setBadgeText({ text: "!" });
    return;
  }
  await api.action.setBadgeText({ text: "" });
}

async function flashBadge(text: string, color: string): Promise<void> {
  const api = getApi();
  await api.action.setBadgeBackgroundColor({ color });
  await api.action.setBadgeText({ text });
  api.alarms.create(ALARM_CLEAR_FLASH, { delayInMinutes: 0.05 });
}

async function sendNativeMessage(
  request: NativeRequest,
): Promise<NativeResponse | null> {
  const api = getApi();
  return new Promise<NativeResponse | null>((resolve) => {
    try {
      const maybePromise = api.runtime.sendNativeMessage(
        NATIVE_HOST_NAME,
        request,
        (response) => {
          if (api.runtime.lastError) {
            resolve(null);
            return;
          }
          resolve(response ?? null);
        },
      );
      if (
        maybePromise &&
        typeof (maybePromise as Promise<NativeResponse>).then === "function"
      ) {
        (maybePromise as Promise<NativeResponse>)
          .then((res) => resolve(res ?? null))
          .catch(() => resolve(null));
      }
    } catch {
      resolve(null);
    }
  });
}

async function detectBrowserIdentity(): Promise<{
  browser: string | null;
  extensionVersion: string | null;
}> {
  const api = getApi();
  let browser: string | null = null;
  let extensionVersion: string | null = null;

  try {
    extensionVersion = api.runtime.getManifest?.().version ?? null;
  } catch {
    extensionVersion = null;
  }

  try {
    if (typeof api.runtime.getBrowserInfo === "function") {
      const info = await api.runtime.getBrowserInfo();
      if (info?.name) {
        browser = info.name;
      }
    }
  } catch {
    // Ignore on Chromium builds
  }

  if (!browser && typeof navigator !== "undefined") {
    const nav = navigator as Navigator & {
      userAgentData?: { brands?: Array<{ brand: string }> };
    };
    const brands = nav.userAgentData?.brands?.map((b) => b.brand) ?? [];
    const pick = (needle: string) =>
      brands.find((b) => b.toLowerCase().includes(needle.toLowerCase()));

    if (pick("Brave")) {
      browser = "Brave Browser";
    } else if (pick("Microsoft Edge")) {
      browser = "Microsoft Edge";
    } else if (pick("Opera")) {
      browser = "Opera";
    } else if (pick("Vivaldi")) {
      browser = "Vivaldi";
    } else if (pick("Google Chrome")) {
      browser = "Google Chrome";
    } else if (pick("Chromium")) {
      browser = "Chromium";
    } else if (nav.userAgent) {
      const ua = nav.userAgent;
      if (ua.includes("Firefox/")) browser = "Mozilla Firefox";
      else if (ua.includes("Edg/")) browser = "Microsoft Edge";
      else if (ua.includes("OPR/") || ua.includes("Opera")) browser = "Opera";
      else if (ua.includes("Vivaldi/")) browser = "Vivaldi";
      else if (ua.includes("Chrome/")) browser = "Google Chrome";
    }
  }

  return { browser, extensionVersion };
}

export async function pingDropDockHost(): Promise<ExtensionState> {
  const identity = await detectBrowserIdentity();
  const resp = await sendNativeMessage({
    type: "ping",
    browser: identity.browser,
    extensionVersion: identity.extensionVersion,
  });
  const now = Date.now();
  if (resp?.ok && resp.action === "pong") {
    const pong = resp as NativePingResponse;
    return writeState({
      hostConnected: true,
      hostVersion: pong.version,
      interceptBrowserDownloads: pong.interceptBrowserDownloads,
      minimumInterceptSizeKb: pong.minimumInterceptSizeKb,
      lastCheckedAt: now,
    });
  }
  return writeState({
    hostConnected: false,
    lastCheckedAt: now,
  });
}

async function getCookieHeader(url: string): Promise<string | null> {
  // Signed googlevideo.com tokens carry self-contained signature auth; attaching browser cookies
  // from web sessions can conflict with ANDROID/IOS InnerTube streams and trigger 403 Forbidden.
  try {
    const host = new URL(url).hostname.toLowerCase();
    if (host.endsWith("googlevideo.com")) {
      return null;
    }
  } catch {
    return null;
  }
  const api = getApi();
  if (!api.cookies) return null;
  try {
    const list = await api.cookies.getAll({ url });
    if (!list || list.length === 0) return null;
    const joined = list
      .filter((c) => c.name.trim().length > 0)
      .map((c) => `${c.name}=${c.value}`)
      .join("; ");
    return joined.length > 0 ? joined : null;
  } catch {
    return null;
  }
}

async function markDownloadHandled(downloadId: number): Promise<boolean> {
  const api = getApi();
  const stored = await api.storage.local.get(STORAGE_KEY_RECENT);
  const recent = Array.isArray(stored[STORAGE_KEY_RECENT])
    ? (stored[STORAGE_KEY_RECENT] as number[])
    : [];
  if (recent.includes(downloadId)) {
    return false;
  }
  const next = [...recent.slice(-49), downloadId];
  await api.storage.local.set({ [STORAGE_KEY_RECENT]: next });
  return true;
}

async function markAltBypassUrl(url: string): Promise<void> {
  if (!isHttpDownloadUrl(url)) return;
  const api = getApi();
  const stored = await api.storage.local.get(STORAGE_KEY_ALT_BYPASS);
  const current =
    stored[STORAGE_KEY_ALT_BYPASS] &&
    typeof stored[STORAGE_KEY_ALT_BYPASS] === "object"
      ? ({
          ...(stored[STORAGE_KEY_ALT_BYPASS] as Record<string, number>),
        } as Record<string, number>)
      : {};
  const now = Date.now();
  for (const [k, ts] of Object.entries(current)) {
    if (now - ts > ALT_BYPASS_TTL_MS) {
      delete current[k];
    }
  }
  current[url] = now;
  await api.storage.local.set({ [STORAGE_KEY_ALT_BYPASS]: current });
}

async function consumeAltBypassUrl(url: string): Promise<boolean> {
  const api = getApi();
  const stored = await api.storage.local.get(STORAGE_KEY_ALT_BYPASS);
  const raw = stored[STORAGE_KEY_ALT_BYPASS];
  if (!raw || typeof raw !== "object") return false;
  const map = { ...(raw as Record<string, number>) };
  const ts = map[url];
  if (typeof ts !== "number") return false;
  delete map[url];
  await api.storage.local.set({ [STORAGE_KEY_ALT_BYPASS]: map });
  return Date.now() - ts <= ALT_BYPASS_TTL_MS;
}

async function forwardBrowserDownload(
  item: {
    id?: number;
    url: string;
    filename?: string | null;
    referer?: string | null;
    mimeType?: string | null;
    fileSize?: number | null;
  },
  force: boolean,
  source: string,
): Promise<boolean> {
  if (!isHttpDownloadUrl(item.url)) {
    return false;
  }
  const state = await readState();
  if (!force) {
    if (!state.enabled || !state.interceptBrowserDownloads) {
      return false;
    }
    if (
      isDomainExcluded(item.url, item.referer ?? null, state.excludedDomains)
    ) {
      return false;
    }
    if (await consumeAltBypassUrl(item.url)) {
      return false;
    }
  }
  if (
    shouldFailOpenBySize(item.fileSize, state.minimumInterceptSizeKb, force)
  ) {
    return false;
  }

  const cookies = await getCookieHeader(item.url);
  const payload: NativeEnqueueRequest = {
    type: "enqueue_browser_download",
    url: item.url,
    filename: item.filename ?? null,
    referer: item.referer ?? null,
    cookies,
    userAgent: typeof navigator !== "undefined" ? navigator.userAgent : null,
    mimeType: item.mimeType ?? null,
    fileSize:
      typeof item.fileSize === "number" && item.fileSize > 0
        ? item.fileSize
        : null,
    force,
    source,
  };

  const rawResp = await sendNativeMessage(payload);
  if (rawResp?.action !== "enqueue") {
    await writeState({ hostConnected: false, lastCheckedAt: Date.now() });
    if (force) {
      await flashBadge("!", "#DC2626");
    }
    return false;
  }

  const resp = rawResp as NativeEnqueueResponse;
  if (!resp.ok || !resp.accepted) {
    if (force) {
      await flashBadge("!", "#DC2626");
    }
    return false;
  }

  await writeState({
    hostConnected: true,
    interceptedCount: state.interceptedCount + 1,
    lastCheckedAt: Date.now(),
  });
  await flashBadge("+1", "#0D9488");
  return true;
}

async function setupContextMenusAndAlarms(): Promise<void> {
  const api = getApi();
  try {
    await api.contextMenus.removeAll();
  } catch {
    // Ignore cleanup errors on startup
  }
  api.contextMenus.create({
    id: CONTEXT_MENU_ID,
    title: "Download with DropDock",
    contexts: ["link", "selection"],
  });
  api.alarms.create(ALARM_HEALTH_PING, { periodInMinutes: 1 });
}

export function registerExtensionListeners(): void {
  const api = getApi();

  api.runtime.onInstalled.addListener(() => {
    void setupContextMenusAndAlarms();
    void pingDropDockHost();
  });

  api.runtime.onStartup.addListener(() => {
    void setupContextMenusAndAlarms();
    void pingDropDockHost();
  });

  api.alarms.onAlarm.addListener((alarm) => {
    if (alarm.name === ALARM_HEALTH_PING) {
      void pingDropDockHost();
    } else if (alarm.name === ALARM_CLEAR_FLASH) {
      void readState().then(updateIdleBadge);
    }
  });

  api.contextMenus.onClicked.addListener((info) => {
    if (info.menuItemId !== CONTEXT_MENU_ID) return;
    const rawCandidate = info.linkUrl ?? info.selectionText?.trim();
    if (!isHttpDownloadUrl(rawCandidate)) return;
    void forwardBrowserDownload(
      {
        url: rawCandidate,
        referer: info.pageUrl ?? null,
      },
      true,
      "browser-context-menu",
    );
  });

  if (api.downloads.onDeterminingFilename) {
    api.downloads.onDeterminingFilename.addListener((item, suggest) => {
      const targetUrl = item.finalUrl || item.url;
      if (!isHttpDownloadUrl(targetUrl)) {
        suggest();
        return false;
      }
      void (async () => {
        const fresh =
          item.id !== undefined ? await markDownloadHandled(item.id) : true;
        if (!fresh) {
          suggest();
          return;
        }
        const sizeBytes =
          typeof item.totalBytes === "number" && item.totalBytes > 0
            ? item.totalBytes
            : item.fileSize;
        const accepted = await forwardBrowserDownload(
          {
            id: item.id,
            url: targetUrl,
            filename: item.filename ?? null,
            referer: item.referrer ?? null,
            mimeType: item.mime ?? null,
            fileSize: sizeBytes ?? null,
          },
          false,
          "browser-intercept",
        );
        if (accepted && item.id !== undefined) {
          try {
            await api.downloads.cancel(item.id);
            await api.downloads.erase({ id: item.id });
          } catch {
            // Best-effort browser download cancellation
          }
          return;
        }
        suggest();
      })();
      return true;
    });
  } else {
    api.downloads.onCreated.addListener((item) => {
      const targetUrl = item.finalUrl || item.url;
      if (!isHttpDownloadUrl(targetUrl)) return;
      void (async () => {
        const fresh =
          item.id !== undefined ? await markDownloadHandled(item.id) : true;
        if (!fresh) return;
        const sizeBytes =
          typeof item.totalBytes === "number" && item.totalBytes > 0
            ? item.totalBytes
            : item.fileSize;
        const accepted = await forwardBrowserDownload(
          {
            id: item.id,
            url: targetUrl,
            filename: item.filename ?? null,
            referer: item.referrer ?? null,
            mimeType: item.mime ?? null,
            fileSize: sizeBytes ?? null,
          },
          false,
          "browser-intercept-firefox",
        );
        if (accepted && item.id !== undefined) {
          try {
            await api.downloads.cancel(item.id);
            await api.downloads.erase({ id: item.id });
          } catch {
            // Fail-open cleanly
          }
        }
      })();
    });
  }

  if (api.tabs?.onRemoved) {
    api.tabs.onRemoved.addListener((tabId) => {
      clearCapturedMediaForTab(tabId);
    });
  }

  if (api.tabs?.onUpdated) {
    api.tabs.onUpdated.addListener((tabId, changeInfo, tab) => {
      const prev = tabMediaMap.get(tabId);
      if (changeInfo.url) {
        const prevKey = normalizeNavigationKey(prev?.pageUrl);
        const nextKey = normalizeNavigationKey(changeInfo.url);
        if (prevKey && nextKey && prevKey !== nextKey) {
          tabMediaMap.set(tabId, {
            pageUrl: changeInfo.url,
            pageTitle: changeInfo.title ?? tab?.title,
            items: [],
          });
          notifyTabMediaUpdated(api, tabId, []);
          return;
        }
      }
      if (prev) {
        const candidateTitle =
          changeInfo.title && !/^youtube$/i.test(changeInfo.title.trim())
            ? changeInfo.title
            : tab?.title && !/^youtube$/i.test(tab.title.trim())
              ? tab.title
              : undefined;
        tabMediaMap.set(tabId, {
          ...prev,
          pageUrl: changeInfo.url ?? tab?.url ?? prev.pageUrl,
          pageTitle: candidateTitle ?? prev.pageTitle,
        });
      }
    });
  }

  if (api.webRequest?.onHeadersReceived) {
    try {
      api.webRequest.onHeadersReceived.addListener(
        (details) => {
          if (typeof details.tabId !== "number" || details.tabId < 0) return;
          const updated = recordCapturedMediaForTab(details.tabId, {
            url: details.url,
            responseHeaders: details.responseHeaders,
          });
          if (updated.length > 0) {
            notifyTabMediaUpdated(api, details.tabId, updated);
          }
        },
        {
          urls: ["http://*/*", "https://*/*"],
          types: ["xmlhttprequest", "media", "other"],
        },
        ["responseHeaders"],
      );
    } catch {
      // Never block service worker listener registration if webRequest restricts filter
    }
  }

  // Exact Media Bridge pattern: intercept completed manifest & media requests and relay to tab frames
  if (api.webRequest?.onCompleted) {
    try {
      api.webRequest.onCompleted.addListener(
        (details) => {
          if (typeof details.tabId !== "number" || details.tabId <= 0) return;
          const fmt = detectVideoFormatFromUrl(details.url);
          if (fmt === "unknown") return;
          if (api.tabs?.sendMessage) {
            try {
              const maybe = api.tabs.sendMessage(
                details.tabId,
                {
                  type: "NETWORK_URL_DETECTED",
                  payload: { url: details.url },
                },
                () => {
                  void api.runtime?.lastError;
                },
              );
              if (
                maybe &&
                typeof (maybe as Promise<unknown>).catch === "function"
              ) {
                void (maybe as Promise<unknown>).catch(() => {});
              }
            } catch {
              // Tab may not have content script ready
            }
          }
        },
        {
          urls: [
            "http://*/*.m3u8",
            "https://*/*.m3u8",
            "http://*/*.m3u8?*",
            "https://*/*.m3u8?*",
            "http://*/*.mpd",
            "https://*/*.mpd",
            "http://*/*.mpd?*",
            "https://*/*.mpd?*",
            "http://*/*.mp4*",
            "https://*/*.mp4*",
            "http://*/*.webm*",
            "https://*/*.webm*",
            "http://*/*.mkv*",
            "https://*/*.mkv*",
          ],
          types: ["xmlhttprequest", "media", "other"],
        },
        ["responseHeaders"],
      );
    } catch {
      // Never block listener registration
    }
  }

  api.runtime.onMessage.addListener((message, sender, sendResponse) => {
    void (async () => {
      if (message.type === "FETCH_RESOURCE") {
        try {
          const targetUrl = message.payload?.input;
          if (!isHttpDownloadUrl(targetUrl)) {
            sendResponse({ ok: false, status: 0, error: "Invalid URL" });
            return;
          }
          const resp = await fetch(targetUrl, {
            method: message.payload?.init?.method || "GET",
            headers: message.payload?.init?.headers,
          });
          const text = resp.ok ? await resp.text() : "";
          sendResponse({
            ok: resp.ok,
            status: resp.status,
            statusText: resp.statusText,
            contentType: resp.headers.get("content-type") ?? "",
            text,
          });
        } catch (err) {
          sendResponse({
            ok: false,
            status: 0,
            error: err instanceof Error ? err.message : String(err),
          });
        }
        return;
      }
      if (message.type === "VIDEO_DETECTED") {
        const resolvedTabId = sender?.tab?.id;
        if (
          typeof resolvedTabId === "number" &&
          resolvedTabId >= 0 &&
          message.payload
        ) {
          const prev = tabMediaMap.get(resolvedTabId) ?? { items: [] };
          const merged = mergeMediaCandidates(
            prev.items,
            [message.payload],
            16,
          );
          tabMediaMap.set(resolvedTabId, {
            ...prev,
            pageUrl: sender?.tab?.url ?? prev.pageUrl,
            pageTitle: sender?.tab?.title ?? prev.pageTitle,
            items: merged,
          });
          try {
            await api.action.setBadgeBackgroundColor({
              color: "#2563EB",
              tabId: resolvedTabId,
            });
            await api.action.setBadgeText({
              text: String(merged.length),
              tabId: resolvedTabId,
            });
          } catch {
            // Ignore badge failures
          }
        }
        sendResponse({ ok: true });
        return;
      }
      if (message.type === "VIDEO_REMOVED") {
        const resolvedTabId = sender?.tab?.id;
        const removedUrl = message.payload?.url
          ? normalizeMediaBridgeUrl(message.payload.url)
          : "";
        if (
          typeof resolvedTabId === "number" &&
          resolvedTabId >= 0 &&
          removedUrl
        ) {
          const prev = tabMediaMap.get(resolvedTabId);
          if (prev) {
            const nextItems = prev.items.filter(
              (item) => normalizeMediaBridgeUrl(item.url) !== removedUrl,
            );
            tabMediaMap.set(resolvedTabId, { ...prev, items: nextItems });
          }
        }
        sendResponse({ ok: true });
        return;
      }
      if (message.type === "SET_ICON_BLUE") {
        const resolvedTabId = sender?.tab?.id;
        if (typeof resolvedTabId === "number" && resolvedTabId >= 0) {
          const count = tabMediaMap.get(resolvedTabId)?.items.length ?? 0;
          try {
            await api.action.setBadgeBackgroundColor({
              color: "#2563EB",
              tabId: resolvedTabId,
            });
            await api.action.setBadgeText({
              text: count > 0 ? String(count) : "•",
              tabId: resolvedTabId,
            });
          } catch {
            // Ignore badge failures
          }
        }
        sendResponse({ ok: true });
        return;
      }
      if (message.type === "SET_ICON_GRAY") {
        const resolvedTabId = sender?.tab?.id;
        if (typeof resolvedTabId === "number" && resolvedTabId >= 0) {
          try {
            await api.action.setBadgeText({ text: "", tabId: resolvedTabId });
          } catch {
            // Ignore badge failures
          }
        }
        sendResponse({ ok: true });
        return;
      }
      if (message.type === "ping_host") {
        sendResponse(await pingDropDockHost());
        return;
      }
      if (message.type === "set_enabled") {
        sendResponse(await writeState({ enabled: message.enabled }));
        return;
      }
      if (message.type === "toggle_exclude_domain") {
        const domain = normalizeDomain(message.domain);
        const current = await readState();
        if (!domain) {
          sendResponse(current);
          return;
        }
        const exists = current.excludedDomains.includes(domain);
        const nextDomains = exists
          ? current.excludedDomains.filter((d) => d !== domain)
          : [...current.excludedDomains, domain];
        sendResponse(await writeState({ excludedDomains: nextDomains }));
        return;
      }
      if (message.type === "mark_alt_bypass") {
        await markAltBypassUrl(message.url);
        sendResponse(await readState());
        return;
      }
      if (message.type === "get_tab_media") {
        const resolvedTabId = message.tabId ?? sender?.tab?.id;
        if (typeof resolvedTabId !== "number" || resolvedTabId < 0) {
          sendResponse({ items: [] });
          return;
        }
        const bucket = tabMediaMap.get(resolvedTabId);
        if (bucket && (sender?.tab?.title || sender?.tab?.url)) {
          const validTitle =
            sender.tab.title && !/^youtube$/i.test(sender.tab.title.trim())
              ? sender.tab.title
              : undefined;
          tabMediaMap.set(resolvedTabId, {
            ...bucket,
            pageTitle: validTitle ?? bucket.pageTitle,
            pageUrl: sender.tab.url ?? bucket.pageUrl,
          });
        }
        sendResponse(getCapturedMediaForTab(resolvedTabId));
        return;
      }
      if (message.type === "cache_tab_media") {
        const resolvedTabId = message.tabId ?? sender?.tab?.id;
        if (typeof resolvedTabId === "number" && resolvedTabId >= 0) {
          const merged = mergeMediaCandidates([], message.items ?? [], 16);
          tabMediaMap.set(resolvedTabId, {
            pageUrl: message.pageUrl ?? sender?.tab?.url ?? undefined,
            pageTitle: message.pageTitle ?? sender?.tab?.title ?? undefined,
            items: merged,
          });
        }
        sendResponse({ ok: true });
        return;
      }
      if (message.type === "enqueue_url") {
        await forwardBrowserDownload(
          {
            url: message.url,
            filename: message.filename ?? null,
            referer: message.referer ?? null,
            mimeType: message.mimeType ?? null,
            fileSize: message.fileSize ?? null,
          },
          true,
          "browser-popup-grabber",
        );
        sendResponse(await readState());
        return;
      }
      sendResponse(await readState());
    })();
    return true;
  });
}

const runtimeGlobals = globalThis as Record<string, unknown>;
if (
  typeof runtimeGlobals.chrome !== "undefined" ||
  typeof runtimeGlobals.browser !== "undefined"
) {
  registerExtensionListeners();
}
