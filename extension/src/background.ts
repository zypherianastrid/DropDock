import {
  DEFAULT_EXTENSION_STATE,
  type ExtensionState,
  isDomainExcluded,
  isHttpDownloadUrl,
  NATIVE_HOST_NAME,
  type NativeEnqueueRequest,
  type NativeEnqueueResponse,
  type NativePingResponse,
  type NativeRequest,
  type NativeResponse,
  normalizeDomain,
  type PopupMessage,
  STORAGE_KEY_STATE,
  shouldFailOpenBySize,
} from "./types.js";

const STORAGE_KEY_RECENT = "dropdock_recent_download_ids_v1";
const RECENT_DEDUPE_TTL_MS = 30_000;
const STORAGE_KEY_ALT_BYPASS = "dropdock_alt_bypass_urls_v1";
const ALT_BYPASS_TTL_MS = 15_000;
const COOKIE_LOOKUP_TIMEOUT_MS = 1_000;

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
  incognito?: boolean;
}

interface ChromeSuggestArg {
  filename?: string;
  conflictAction?: string;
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
          sender: unknown,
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
      storeId?: string;
    }) => Promise<Array<{ name: string; value: string }>>;
    getAllCookieStores?: () => Promise<Array<{ id: string; tabIds: number[] }>>;
  };
  contextMenus: {
    removeAll: (cb?: () => void) => Promise<void> | void;
    create: (
      props: { id: string; title: string; contexts: string[] },
      cb?: () => void,
    ) => void;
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

interface NativeCallResult {
  response: NativeResponse | null;
  error: string | null;
}

async function sendNativeMessageOnce(
  request: NativeRequest,
): Promise<NativeCallResult> {
  const api = getApi();
  return new Promise<NativeCallResult>((resolve) => {
    let settled = false;
    const finish = (value: NativeCallResult) => {
      if (settled) return;
      settled = true;
      resolve(value);
    };
    try {
      const maybePromise = api.runtime.sendNativeMessage(
        NATIVE_HOST_NAME,
        request,
        (response) => {
          const lastErrMsg = api.runtime.lastError?.message ?? null;
          if (lastErrMsg) {
            finish({ response: null, error: lastErrMsg });
            return;
          }
          finish({
            response: response ?? null,
            error: response ? null : "Empty response from DropDock native host",
          });
        },
      );
      if (
        maybePromise &&
        typeof (maybePromise as Promise<NativeResponse>).then === "function"
      ) {
        (maybePromise as Promise<NativeResponse>)
          .then((res) =>
            finish({
              response: res ?? null,
              error: res ? null : "Empty response from DropDock native host",
            }),
          )
          .catch((err: unknown) =>
            finish({
              response: null,
              error: err instanceof Error ? err.message : String(err),
            }),
          );
      }
    } catch (err) {
      finish({
        response: null,
        error: err instanceof Error ? err.message : String(err),
      });
    }
  });
}

async function sendNativeMessageDetailed(
  request: NativeRequest,
): Promise<NativeCallResult> {
  const first = await sendNativeMessageOnce(request);
  if (first.response !== null) {
    const r = first.response as NativeEnqueueResponse;
    if (
      r.action !== "enqueue" ||
      (r.reason !== "pipe_write_failed" && r.reason !== "pipe_read_failed")
    ) {
      return first;
    }
  }
  await new Promise((r) => setTimeout(r, 200));
  return sendNativeMessageOnce(request);
}

async function sendNativeMessage(
  request: NativeRequest,
): Promise<NativeResponse | null> {
  const result = await sendNativeMessageDetailed(request);
  return result.response;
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

const MULTI_TENANT_PUBLIC_SUFFIXES = [
  "github.io",
  "githubusercontent.com",
  "gitlab.io",
  "bitbucket.io",
  "amazonaws.com",
  "cloudfront.net",
  "azurewebsites.net",
  "windows.net",
  "vercel.app",
  "netlify.app",
  "pages.dev",
  "workers.dev",
  "r2.dev",
  "b-cdn.net",
  "blogspot.com",
  "herokuapp.com",
  "firebaseapp.com",
  "appspot.com",
  "glitch.me",
  "replit.app",
  "onrender.com",
  "fly.dev",
  "ngrok-free.app",
  "trycloudflare.com",
];

const TWO_PART_PUBLIC_SUFFIXES = new Set([
  "co.uk", "org.uk", "ac.uk", "gov.uk", "net.uk",
  "co.id", "or.id", "web.id", "ac.id", "go.id", "sch.id", "net.id", "my.id",
  "com.au", "net.au", "org.au", "edu.au", "gov.au",
  "co.jp", "ne.jp", "or.jp", "ac.jp", "go.jp",
  "com.br", "net.br", "org.br",
  "com.mx", "co.nz", "co.za", "co.in", "net.in", "org.in",
  "com.sg", "com.hk", "com.tw", "com.my", "com.ph", "com.vn", "co.kr", "com.tr", "com.ar",
]);

function isIpOrLocalhost(host: string): boolean {
  if (host === "localhost" || host.startsWith("[")) return true;
  return /^\d{1,3}(\.\d{1,3}){3}$/.test(host);
}

function getRegistrableDomain(host: string): string | null {
  const clean = host.replace(/\.$/, "").toLowerCase();
  if (!clean || isIpOrLocalhost(clean)) return null;
  if (
    MULTI_TENANT_PUBLIC_SUFFIXES.some(
      (suf) => clean === suf || clean.endsWith(`.${suf}`),
    )
  ) {
    return null;
  }
  const labels = clean.split(".");
  if (labels.length < 2 || labels.some((l) => l.length === 0)) return null;
  const lastTwo = `${labels[labels.length - 2]}.${labels[labels.length - 1]}`;
  if (TWO_PART_PUBLIC_SUFFIXES.has(lastTwo)) {
    if (labels.length < 3) return null;
    return `${labels[labels.length - 3]}.${lastTwo}`;
  }
  return lastTwo;
}

function isSameHostOrSubdomain(a: string, b: string): boolean {
  try {
    const ha = new URL(a).hostname.replace(/\.$/, "").toLowerCase();
    const hb = new URL(b).hostname.replace(/\.$/, "").toLowerCase();
    if (!ha || !hb) return false;
    if (ha === hb || ha.endsWith(`.${hb}`) || hb.endsWith(`.${ha}`)) {
      return true;
    }
    const da = getRegistrableDomain(ha);
    const db = getRegistrableDomain(hb);
    return da !== null && da === db;
  } catch {
    return false;
  }
}

async function resolveCookieStoreId(incognito?: boolean): Promise<string | undefined> {
  if (!incognito) return undefined;
  const api = getApi();
  if (!api.cookies?.getAllCookieStores) return undefined;
  try {
    const stores = await api.cookies.getAllCookieStores();
    const incog = stores.find((s) => s.id === "1" || s.id.toLowerCase().includes("private"));
    return incog?.id;
  } catch {
    return undefined;
  }
}

async function getCookieHeader(
  url: string,
  extra?: {
    originalUrl?: string | null;
    referer?: string | null;
    incognito?: boolean;
  },
): Promise<string | null> {
  const api = getApi();
  if (!api.cookies) return null;
  const storeId = await resolveCookieStoreId(extra?.incognito);
  const candidates: string[] = [url];
  if (
    extra?.originalUrl &&
    isHttpDownloadUrl(extra.originalUrl) &&
    extra.originalUrl !== url &&
    isSameHostOrSubdomain(url, extra.originalUrl)
  ) {
    candidates.push(extra.originalUrl);
  }
  if (
    extra?.referer &&
    isHttpDownloadUrl(extra.referer) &&
    isSameHostOrSubdomain(url, extra.referer) &&
    !candidates.includes(extra.referer)
  ) {
    candidates.push(extra.referer);
  }
  const merged = new Map<string, string>();
  for (const candidate of candidates) {
    try {
      const details = storeId ? { url: candidate, storeId } : { url: candidate };
      const list = await Promise.race([
        api.cookies.getAll(details),
        new Promise<null>((resolve) =>
          setTimeout(() => resolve(null), COOKIE_LOOKUP_TIMEOUT_MS),
        ),
      ]);
      if (!list) continue;
      for (const c of list) {
        const name = c.name.trim();
        if (name.length > 0 && !merged.has(name)) {
          merged.set(name, c.value);
        }
      }
    } catch {
      // Best-effort cookie collection per candidate URL
    }
  }
  if (merged.size === 0) return null;
  return Array.from(merged.entries())
    .map(([name, value]) => `${name}=${value}`)
    .join("; ");
}

async function markDownloadHandled(
  downloadId: number,
  url: string,
): Promise<boolean> {
  const api = getApi();
  const stored = await api.storage.local.get(STORAGE_KEY_RECENT);
  const raw = stored[STORAGE_KEY_RECENT];
  const now = Date.now();
  const map: Record<string, number> = {};
  // Ignore legacy array-only ID lists so reused Chrome download IDs never silently bypass DropDock.
  if (raw && typeof raw === "object" && !Array.isArray(raw)) {
    for (const [key, ts] of Object.entries(raw as Record<string, unknown>)) {
      if (typeof ts === "number" && now - ts <= RECENT_DEDUPE_TTL_MS) {
        map[key] = ts;
      }
    }
  }
  const entryKey = `${downloadId}:${url}`;
  if (typeof map[entryKey] === "number") {
    return false;
  }
  map[entryKey] = now;
  await api.storage.local.set({ [STORAGE_KEY_RECENT]: map });
  return true;
}

async function clearDownloadHandled(
  downloadId: number,
  url: string,
): Promise<void> {
  const api = getApi();
  const stored = await api.storage.local.get(STORAGE_KEY_RECENT);
  const raw = stored[STORAGE_KEY_RECENT];
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return;
  const map = { ...(raw as Record<string, number>) };
  const entryKey = `${downloadId}:${url}`;
  if (entryKey in map) {
    delete map[entryKey];
    await api.storage.local.set({ [STORAGE_KEY_RECENT]: map });
  }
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

async function forwardBrowserDownloadDetailed(
  item: {
    id?: number;
    url: string;
    originalUrl?: string | null;
    filename?: string | null;
    referer?: string | null;
    mimeType?: string | null;
    fileSize?: number | null;
    incognito?: boolean;
  },
  force: boolean,
  source: string,
): Promise<{ ok: boolean; error?: string }> {
  if (!isHttpDownloadUrl(item.url)) {
    return { ok: false, error: "Invalid HTTP/HTTPS download URL" };
  }
  let state = DEFAULT_EXTENSION_STATE;
  try {
    state = await readState();
  } catch {
    state = { ...DEFAULT_EXTENSION_STATE };
  }
  if (!force) {
    if (!state.enabled || !state.interceptBrowserDownloads) {
      return { ok: false, error: "Browser interception is disabled" };
    }
    if (
      isDomainExcluded(item.url, item.referer ?? null, state.excludedDomains)
    ) {
      return { ok: false, error: "Domain is excluded" };
    }
    if (await consumeAltBypassUrl(item.url)) {
      return { ok: false, error: "Bypassed via Alt+Click" };
    }
  }
  if (
    shouldFailOpenBySize(item.fileSize, state.minimumInterceptSizeKb, force)
  ) {
    return { ok: false, error: "File is smaller than minimum intercept size" };
  }

  let cookies: string | null = null;
  try {
    cookies = await getCookieHeader(item.url, {
      originalUrl: item.originalUrl ?? null,
      referer: item.referer ?? null,
      incognito: item.incognito,
    });
  } catch {
    cookies = null;
  }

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

  const nativeResult = await sendNativeMessageDetailed(payload);
  const rawResp = nativeResult.response;
  if (rawResp?.action !== "enqueue") {
    const errMsg =
      nativeResult.error ||
      "DropDock desktop app is offline or native host did not respond";
    console.warn("[DropDock] Native enqueue failed:", errMsg);
    try {
      await writeState({ hostConnected: false, lastCheckedAt: Date.now() });
      if (force) {
        await flashBadge("!", "#DC2626");
      }
    } catch {
      // Ignore secondary badge/storage errors
    }
    return { ok: false, error: errMsg };
  }

  const resp = rawResp as NativeEnqueueResponse;
  if (!resp.ok || !resp.accepted) {
    const errMsg =
      resp.error ||
      (resp.reason ? `DropDock rejected (${resp.reason})` : "DropDock rejected the download");
    console.warn("[DropDock] Native enqueue rejected:", errMsg);
    if (force) {
      try {
        await flashBadge("!", "#DC2626");
      } catch {
        // Ignore secondary badge errors
      }
    }
    return { ok: false, error: errMsg };
  }

  try {
    await writeState({
      hostConnected: true,
      interceptedCount: state.interceptedCount + 1,
      lastCheckedAt: Date.now(),
    });
    await flashBadge("+1", "#0D9488");
  } catch {
    // DropDock already accepted the download; never fail the caller on badge/storage error.
  }
  return { ok: true };
}

async function forwardBrowserDownload(
  item: {
    id?: number;
    url: string;
    originalUrl?: string | null;
    filename?: string | null;
    referer?: string | null;
    mimeType?: string | null;
    fileSize?: number | null;
    incognito?: boolean;
  },
  force: boolean,
  source: string,
): Promise<boolean> {
  const result = await forwardBrowserDownloadDetailed(item, force, source);
  return result.ok;
}

let contextMenuSetupInFlight: Promise<void> | null = null;

function removeAllContextMenus(): Promise<void> {
  const api = getApi();
  return new Promise<void>((resolve) => {
    let settled = false;
    const done = () => {
      if (settled) return;
      settled = true;
      void api.runtime.lastError;
      resolve();
    };
    try {
      const maybePromise = api.contextMenus.removeAll(done);
      if (
        maybePromise &&
        typeof (maybePromise as Promise<void>).then === "function"
      ) {
        (maybePromise as Promise<void>).then(done).catch(done);
      }
    } catch {
      done();
    }
  });
}

function setupContextMenusAndAlarms(): Promise<void> {
  if (contextMenuSetupInFlight) {
    return contextMenuSetupInFlight;
  }
  const run = (async () => {
    const api = getApi();
    await removeAllContextMenus();
    try {
      api.contextMenus.create(
        {
          id: CONTEXT_MENU_ID,
          title: "Download with DropDock",
          contexts: ["link", "selection"],
        },
        () => {
          void api.runtime.lastError;
        },
      );
    } catch {
      // Ignore duplicate/transient menu creation errors
    }
    api.alarms.create(ALARM_HEALTH_PING, { periodInMinutes: 1 });
  })();
  contextMenuSetupInFlight = run.finally(() => {
    contextMenuSetupInFlight = null;
  });
  return contextMenuSetupInFlight;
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
      const targetUrl = isHttpDownloadUrl(item.finalUrl)
        ? item.finalUrl
        : item.url;
      if (!isHttpDownloadUrl(targetUrl)) {
        suggest();
        return false;
      }
      void (async () => {
        let accepted = false;
        let marked = false;
        try {
          const fresh =
            item.id !== undefined
              ? await markDownloadHandled(item.id, targetUrl)
              : true;
          if (!fresh) {
            suggest();
            return;
          }
          marked = item.id !== undefined;
          const sizeBytes =
            typeof item.totalBytes === "number" && item.totalBytes > 0
              ? item.totalBytes
              : item.fileSize;
          accepted = await forwardBrowserDownload(
            {
              id: item.id,
              url: targetUrl,
              originalUrl: item.url ?? null,
              filename: item.filename ?? null,
              referer: item.referrer ?? null,
              mimeType: item.mime ?? null,
              fileSize: sizeBytes ?? null,
              incognito: item.incognito,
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
          if (!accepted && marked && item.id !== undefined) {
            await clearDownloadHandled(item.id, targetUrl);
          }
        } catch {
          if (marked && item.id !== undefined) {
            await clearDownloadHandled(item.id, targetUrl).catch(() => {});
          }
        }
        suggest();
      })();
      return true;
    });
  } else {
    api.downloads.onCreated.addListener((item) => {
      const targetUrl = isHttpDownloadUrl(item.finalUrl)
        ? item.finalUrl
        : item.url;
      if (!isHttpDownloadUrl(targetUrl)) return;
      void (async () => {
        let marked = false;
        try {
          const fresh =
            item.id !== undefined
              ? await markDownloadHandled(item.id, targetUrl)
              : true;
          if (!fresh) return;
          marked = item.id !== undefined;
          const sizeBytes =
            typeof item.totalBytes === "number" && item.totalBytes > 0
              ? item.totalBytes
              : item.fileSize;
          const accepted = await forwardBrowserDownload(
            {
              id: item.id,
              url: targetUrl,
              originalUrl: item.url ?? null,
              filename: item.filename ?? null,
              referer: item.referrer ?? null,
              mimeType: item.mime ?? null,
              fileSize: sizeBytes ?? null,
              incognito: item.incognito,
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
          } else if (!accepted && marked && item.id !== undefined) {
            await clearDownloadHandled(item.id, targetUrl);
          }
        } catch {
          if (marked && item.id !== undefined) {
            await clearDownloadHandled(item.id, targetUrl).catch(() => {});
          }
        }
      })();
    });
  }

  api.runtime.onMessage.addListener((message, _sender, sendResponse) => {
    void (async () => {
      try {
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
        if (message.type === "enqueue_video_url") {
          if (!isHttpDownloadUrl(message.url)) {
            sendResponse({ ok: false, error: "Invalid video URL" });
            return;
          }
          const senderInfo = _sender as {
            url?: string;
            tab?: { url?: string; incognito?: boolean };
          } | null;
          const refererCandidate =
            senderInfo?.url || senderInfo?.tab?.url || message.url;
          const referer = isHttpDownloadUrl(refererCandidate)
            ? refererCandidate
            : message.url;
          const result = await forwardBrowserDownloadDetailed(
            {
              url: message.url,
              filename: message.title ?? null,
              referer,
              mimeType: "video/mp4",
              fileSize: null,
              incognito: senderInfo?.tab?.incognito,
            },
            true,
            "floating-video-button",
          );
          sendResponse(
            result.ok
              ? { ok: true }
              : {
                  ok: false,
                  error:
                    result.error ||
                    "DropDock desktop app is offline or rejected the video",
                },
          );
          return;
        }
        sendResponse(await readState());
      } catch (err) {
        sendResponse({
          ok: false,
          error: err instanceof Error ? err.message : String(err),
        });
      }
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
