import {
  DEFAULT_EXTENSION_STATE,
  type DetectedMediaItem,
  type ExtensionState,
  isHttpDownloadUrl,
  mergeMediaCandidates,
  normalizeDomain,
  type PopupMessage,
} from "./types.js";

interface PopupBrowserRuntime {
  runtime?: {
    lastError?: { message?: string };
    sendMessage?: (
      msg: PopupMessage,
      cb?: (res: ExtensionState) => void,
    ) => Promise<ExtensionState> | undefined;
    onMessage?: {
      addListener: (
        cb: (msg: {
          type?: string;
          payload?: DetectedMediaItem | { url?: string };
        }) => void,
      ) => void;
    };
  };
  tabs?: {
    query?: (
      info: { active: boolean; currentWindow: boolean },
      cb?: (tabs: Array<{ id?: number; url?: string }>) => void,
    ) => Promise<Array<{ id?: number; url?: string }>> | undefined;
    reload?: (
      tabId: number,
      props: { bypassCache?: boolean },
      cb?: () => void,
    ) => Promise<void> | undefined;
    sendMessage?: (
      tabId: number,
      msg: { type: string },
      optionsOrCb?:
        | { frameId?: number }
        | ((res: {
            items?: DetectedMediaItem[];
            videos?: DetectedMediaItem[];
            pageUrl?: string;
          }) => void),
      cb?: (res: {
        items?: DetectedMediaItem[];
        videos?: DetectedMediaItem[];
        pageUrl?: string;
      }) => void,
    ) =>
      | Promise<{
          items?: DetectedMediaItem[];
          videos?: DetectedMediaItem[];
          pageUrl?: string;
        }>
      | undefined;
  };
  webNavigation?: {
    getAllFrames?: (
      details: { tabId: number },
      cb?: (frames: Array<{ frameId: number }>) => void,
    ) => Promise<Array<{ frameId: number }>> | undefined;
  };
}

function getPopupApi(): PopupBrowserRuntime {
  const g = globalThis as unknown as {
    chrome?: PopupBrowserRuntime;
    browser?: PopupBrowserRuntime;
  };
  return g.chrome ?? g.browser ?? {};
}

function consumePopupLastError(): string | null {
  try {
    return getPopupApi().runtime?.lastError?.message ?? null;
  } catch {
    return null;
  }
}

export function sendPopupMessage(
  message: PopupMessage,
  retries = 1,
): Promise<ExtensionState> {
  const runtime = getPopupApi().runtime;
  if (!runtime?.sendMessage) {
    return Promise.resolve({ ...DEFAULT_EXTENSION_STATE });
  }
  return new Promise<ExtensionState>((resolve) => {
    let settled = false;
    const finish = (value: ExtensionState) => {
      if (!settled) {
        settled = true;
        resolve(value);
      }
    };
    const handleFailure = () => {
      if (retries > 0) {
        setTimeout(() => {
          void sendPopupMessage(message, retries - 1).then(finish);
        }, 70);
        return;
      }
      finish({ ...DEFAULT_EXTENSION_STATE });
    };

    try {
      const maybePromise = runtime.sendMessage?.(
        message,
        (resp: ExtensionState) => {
          const err = consumePopupLastError();
          if (err) {
            handleFailure();
            return;
          }
          finish(resp ?? { ...DEFAULT_EXTENSION_STATE });
        },
      );
      if (maybePromise && typeof maybePromise.then === "function") {
        maybePromise
          .then((resp) => finish(resp ?? { ...DEFAULT_EXTENSION_STATE }))
          .catch(() => handleFailure());
      }
    } catch {
      handleFailure();
    }
    setTimeout(() => finish({ ...DEFAULT_EXTENSION_STATE }), 2000);
  });
}

async function queryActiveTab(): Promise<{ id?: number; url?: string } | null> {
  const tabsApi = getPopupApi().tabs;
  if (!tabsApi?.query) return null;
  return new Promise((resolve) => {
    let settled = false;
    const finish = (tab: { id?: number; url?: string } | null) => {
      if (!settled) {
        settled = true;
        resolve(tab);
      }
    };
    try {
      const maybePromise = tabsApi.query?.(
        { active: true, currentWindow: true },
        (tabs) => {
          if (consumePopupLastError()) {
            finish(null);
            return;
          }
          finish(tabs?.[0] ?? null);
        },
      );
      if (maybePromise && typeof maybePromise.then === "function") {
        maybePromise
          .then((tabs) => finish(tabs?.[0] ?? null))
          .catch(() => finish(null));
      }
    } catch {
      finish(null);
    }
    setTimeout(() => finish(null), 1000);
  });
}

async function getAllTabFrames(
  tabId: number,
): Promise<Array<{ frameId: number }>> {
  const getAllFramesFn = getPopupApi().webNavigation?.getAllFrames;
  if (!getAllFramesFn) return [{ frameId: 0 }];
  return new Promise((resolve) => {
    let settled = false;
    const finish = (frames: Array<{ frameId: number }>) => {
      if (!settled) {
        settled = true;
        resolve(frames.length > 0 ? frames : [{ frameId: 0 }]);
      }
    };
    try {
      const maybe = getAllFramesFn({ tabId }, (frames) => {
        if (consumePopupLastError() || !Array.isArray(frames)) {
          finish([{ frameId: 0 }]);
          return;
        }
        finish(frames);
      });
      if (maybe && typeof maybe.then === "function") {
        maybe
          .then((frames) =>
            finish(Array.isArray(frames) ? frames : [{ frameId: 0 }]),
          )
          .catch(() => finish([{ frameId: 0 }]));
      }
    } catch {
      finish([{ frameId: 0 }]);
    }
    setTimeout(() => finish([{ frameId: 0 }]), 800);
  });
}

export async function collectActiveTabMedia(
  tabId: number | undefined,
  tabUrl?: string | null,
): Promise<{ items: DetectedMediaItem[]; pageUrl?: string }> {
  const tabsApi = getPopupApi().tabs;
  if (
    !tabsApi?.sendMessage ||
    typeof tabId !== "number" ||
    tabId < 0 ||
    (tabUrl !== undefined && !isHttpDownloadUrl(tabUrl))
  ) {
    return { items: [] };
  }

  const frames = await getAllTabFrames(tabId);
  const perFrame = await Promise.all(
    frames.map(
      (frame) =>
        new Promise<{ items: DetectedMediaItem[]; pageUrl?: string }>(
          (resolve) => {
            let settled = false;
            const finish = (v: {
              items: DetectedMediaItem[];
              pageUrl?: string;
            }) => {
              if (!settled) {
                settled = true;
                resolve(v);
              }
            };
            const handleResp = (resp?: {
              items?: DetectedMediaItem[];
              videos?: DetectedMediaItem[];
              pageUrl?: string;
            }) => {
              const list = resp?.videos ?? resp?.items ?? [];
              finish({ items: list, pageUrl: resp?.pageUrl });
            };
            try {
              const sendFn = tabsApi.sendMessage;
              const maybePromise =
                frames.length > 1 || frame.frameId !== 0
                  ? sendFn?.(
                      tabId,
                      { type: "GET_DETECTED_VIDEOS" },
                      { frameId: frame.frameId },
                      (resp) => {
                        if (consumePopupLastError()) {
                          finish({ items: [] });
                          return;
                        }
                        handleResp(resp);
                      },
                    )
                  : sendFn?.(tabId, { type: "collect_media" }, (resp) => {
                      if (consumePopupLastError()) {
                        finish({ items: [] });
                        return;
                      }
                      handleResp(resp);
                    });

              if (maybePromise && typeof maybePromise.then === "function") {
                maybePromise
                  .then((resp) => handleResp(resp))
                  .catch(() => finish({ items: [] }));
              }
            } catch {
              finish({ items: [] });
            }
            setTimeout(() => finish({ items: [] }), 1000);
          },
        ),
    ),
  );

  let merged: DetectedMediaItem[] = [];
  let pageUrl: string | undefined;
  for (const res of perFrame) {
    if (res.pageUrl && !pageUrl) pageUrl = res.pageUrl;
    merged = mergeMediaCandidates(merged, res.items, 16);
  }
  return { items: merged, pageUrl };
}

export async function fetchBackgroundTabMedia(
  tabId: number | undefined,
): Promise<DetectedMediaItem[]> {
  const rt = getPopupApi().runtime;
  const sendMsg = rt?.sendMessage;
  if (!sendMsg || typeof tabId !== "number" || tabId < 0) {
    return [];
  }
  return new Promise((resolve) => {
    let settled = false;
    const finish = (items: DetectedMediaItem[]) => {
      if (!settled) {
        settled = true;
        resolve(items);
      }
    };
    try {
      const maybe = sendMsg({ type: "get_tab_media", tabId }, (resp) => {
        if (consumePopupLastError()) {
          finish([]);
          return;
        }
        const parsed = resp as unknown as { items?: DetectedMediaItem[] };
        finish(Array.isArray(parsed?.items) ? parsed.items : []);
      });
      if (maybe && typeof maybe.then === "function") {
        maybe
          .then((resp) => {
            const parsed = resp as unknown as { items?: DetectedMediaItem[] };
            finish(Array.isArray(parsed?.items) ? parsed.items : []);
          })
          .catch(() => finish([]));
      }
    } catch {
      finish([]);
    }
    setTimeout(() => finish([]), 1200);
  });
}

let activeDomain: string | null = null;
let activePageUrl: string | null = null;
let currentItems: DetectedMediaItem[] = [];

function formatDuration(secs?: number): string | null {
  if (!secs || !Number.isFinite(secs) || secs <= 0) return null;
  const s = Math.floor(secs);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
  }
  return `${m}:${String(rem).padStart(2, "0")}`;
}

function renderPopup(state: ExtensionState): void {
  const badge = document.getElementById("host-badge");
  const statusText = document.getElementById("host-status-text");
  const toggle = document.getElementById(
    "toggle-enabled",
  ) as HTMLInputElement | null;
  const minSizeEl = document.getElementById("min-size-value");
  const countEl = document.getElementById("intercepted-count");
  const versionEl = document.getElementById("host-version");
  const siteRow = document.getElementById("site-row");
  const domainEl = document.getElementById("current-domain");
  const excludeBtn = document.getElementById("btn-toggle-exclude");
  const excludedWrap = document.getElementById("excluded-list-wrap");
  const excludedChips = document.getElementById("excluded-chips");

  if (badge) {
    badge.setAttribute("data-online", state.hostConnected ? "true" : "false");
  }
  if (statusText) {
    statusText.textContent = state.hostConnected
      ? "Connected"
      : "Desktop Offline";
  }
  if (toggle) {
    toggle.checked = state.enabled;
  }
  if (minSizeEl) {
    minSizeEl.textContent = `${state.minimumInterceptSizeKb.toLocaleString()} KB`;
  }
  if (countEl) {
    countEl.textContent = String(state.interceptedCount);
  }
  if (versionEl) {
    versionEl.textContent = state.hostConnected
      ? `Host v${state.hostVersion ?? "1.1"}`
      : "Fail-open safe";
  }

  if (siteRow && domainEl && excludeBtn) {
    if (!activeDomain) {
      siteRow.hidden = true;
    } else {
      siteRow.hidden = false;
      domainEl.textContent = activeDomain;
      const isExcluded = state.excludedDomains.includes(activeDomain);
      excludeBtn.setAttribute("data-excluded", isExcluded ? "true" : "false");
      excludeBtn.textContent = isExcluded ? "Include Site" : "Exclude Site";
    }
  }

  if (excludedWrap && excludedChips) {
    excludedChips.replaceChildren();
    if (state.excludedDomains.length === 0) {
      excludedWrap.hidden = true;
    } else {
      excludedWrap.hidden = false;
      for (const dom of state.excludedDomains) {
        const chip = document.createElement("button");
        chip.type = "button";
        chip.className = "chip-btn";
        chip.textContent = `${dom} ×`;
        chip.title = `Remove ${dom} from excluded sites`;
        chip.addEventListener("click", () => {
          void sendPopupMessage({
            type: "toggle_exclude_domain",
            domain: dom,
          }).then(renderPopup);
        });
        excludedChips.appendChild(chip);
      }
    }
  }
}

function renderMediaList(items: DetectedMediaItem[]): void {
  currentItems = items;
  const countEl = document.getElementById("media-count");
  const listEl = document.getElementById("media-list");
  if (countEl) countEl.textContent = String(items.length);
  if (!listEl) return;

  listEl.replaceChildren();
  if (items.length === 0) {
    const empty = document.createElement("p");
    empty.className = "empty-media";
    empty.textContent = "No videos detected on this tab yet.";
    listEl.appendChild(empty);
    return;
  }

  for (const item of items.slice(0, 10)) {
    const row = document.createElement("div");
    row.className = "media-row";

    const mainRow = document.createElement("div");
    mainRow.className = "media-row-main";

    const thumbWrap = document.createElement("div");
    thumbWrap.className = "media-thumb";
    if (
      item.thumbnail &&
      (item.thumbnail.startsWith("http") || item.thumbnail.startsWith("data:"))
    ) {
      const img = document.createElement("img");
      img.src = item.thumbnail;
      img.alt = "";
      thumbWrap.appendChild(img);
    } else {
      thumbWrap.innerHTML = `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" aria-hidden="true"><polygon points="5 3 19 12 5 21 5 3"></polygon></svg>`;
    }

    const info = document.createElement("div");
    info.className = "media-info";

    const name = document.createElement("span");
    name.className = "media-name";
    name.textContent = item.title || item.label;
    name.title = item.url;

    const ext = document.createElement("span");
    ext.className = "media-ext";
    const metaParts = [
      (item.format ?? item.ext).toUpperCase(),
      item.resolution || item.quality || null,
      formatDuration(item.duration),
      item.isLive ? "LIVE" : null,
      item.hasDrm ? "DRM" : null,
      item.sizeBytes && item.sizeBytes > 0
        ? item.sizeBytes >= 1024 * 1024
          ? `${(item.sizeBytes / (1024 * 1024)).toFixed(1)} MB`
          : `${Math.max(1, Math.round(item.sizeBytes / 1024))} KB`
        : null,
    ].filter(Boolean);
    ext.textContent = metaParts.join(" · ");

    info.append(name, ext);

    let selectedUrl = item.levels?.[0]?.uri || item.url;

    const sendBtn = document.createElement("button");
    sendBtn.type = "button";
    sendBtn.className = "btn-secondary btn-compact";
    sendBtn.textContent = item.hasDrm ? "DRM" : "Download";
    sendBtn.disabled = Boolean(item.hasDrm || item.unsupported);
    sendBtn.addEventListener("click", () => {
      sendBtn.disabled = true;
      sendBtn.textContent = "Sent";
      void sendPopupMessage({
        type: "enqueue_url",
        url: selectedUrl,
        filename: item.filename ?? null,
        referer: activePageUrl,
        mimeType: item.mimeType ?? null,
        fileSize: item.sizeBytes ?? null,
      }).then(renderPopup);
    });

    mainRow.append(thumbWrap, info, sendBtn);
    row.appendChild(mainRow);

    if (item.levels && item.levels.length > 1) {
      const qualSelect = document.createElement("select");
      qualSelect.className = "media-quality-select";
      for (const lvl of item.levels) {
        const opt = document.createElement("option");
        opt.value = lvl.uri;
        opt.textContent = lvl.label;
        qualSelect.appendChild(opt);
      }
      qualSelect.addEventListener("change", () => {
        selectedUrl = qualSelect.value;
      });
      row.appendChild(qualSelect);
    }

    listEl.appendChild(row);
  }
}

async function initPopup(): Promise<void> {
  const [initial, tab] = await Promise.all([
    sendPopupMessage({ type: "ping_host" }),
    queryActiveTab(),
  ]);
  activeDomain = normalizeDomain(tab?.url);
  activePageUrl = tab?.url ?? null;
  renderPopup(initial);

  if (tab?.id !== undefined) {
    const [media, bgItems] = await Promise.all([
      collectActiveTabMedia(tab.id, tab.url ?? null),
      fetchBackgroundTabMedia(tab.id),
    ]);
    if (media.pageUrl) activePageUrl = media.pageUrl;
    renderMediaList(mergeMediaCandidates(bgItems, media.items, 16));
  }

  getPopupApi().runtime?.onMessage?.addListener((msg) => {
    if (
      msg?.type === "VIDEO_DETECTED" &&
      msg.payload &&
      "url" in msg.payload &&
      msg.payload.url
    ) {
      renderMediaList(
        mergeMediaCandidates(
          currentItems,
          [msg.payload as DetectedMediaItem],
          16,
        ),
      );
    }
  });

  const forceBtn = document.getElementById(
    "btn-force-detect",
  ) as HTMLButtonElement | null;
  forceBtn?.addEventListener("click", () => {
    if (tab?.id === undefined) return;
    forceBtn.disabled = true;
    forceBtn.textContent = "Reloading...";
    try {
      getPopupApi().tabs?.reload?.(tab.id, { bypassCache: true }, () => {
        void consumePopupLastError();
        window.close();
      });
    } catch {
      forceBtn.disabled = false;
      forceBtn.textContent = "Force Detect";
    }
  });

  const toggle = document.getElementById(
    "toggle-enabled",
  ) as HTMLInputElement | null;
  toggle?.addEventListener("change", () => {
    void sendPopupMessage({
      type: "set_enabled",
      enabled: Boolean(toggle.checked),
    }).then(renderPopup);
  });

  const excludeBtn = document.getElementById("btn-toggle-exclude");
  excludeBtn?.addEventListener("click", () => {
    if (!activeDomain) return;
    void sendPopupMessage({
      type: "toggle_exclude_domain",
      domain: activeDomain,
    }).then(renderPopup);
  });

  const pingBtn = document.getElementById("btn-ping");
  pingBtn?.addEventListener("click", () => {
    void sendPopupMessage({ type: "ping_host" }).then(renderPopup);
  });
}

if (typeof document !== "undefined") {
  void initPopup();
}
