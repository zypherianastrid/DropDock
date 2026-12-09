import {
  DEFAULT_EXTENSION_STATE,
  type DetectedMediaItem,
  type ExtensionState,
  mergeMediaCandidates,
  normalizeDomain,
  type PopupMessage,
} from "./types.js";

interface PopupBrowserRuntime {
  runtime?: {
    sendMessage?: (
      msg: PopupMessage,
      cb?: (res: ExtensionState) => void,
    ) => Promise<ExtensionState> | undefined;
  };
  tabs?: {
    query?: (
      info: { active: boolean; currentWindow: boolean },
      cb?: (tabs: Array<{ id?: number; url?: string }>) => void,
    ) => Promise<Array<{ id?: number; url?: string }>> | undefined;
    sendMessage?: (
      tabId: number,
      msg: { type: string },
      cb?: (res: { items?: DetectedMediaItem[]; pageUrl?: string }) => void,
    ) => Promise<{ items?: DetectedMediaItem[]; pageUrl?: string }> | undefined;
  };
}

function getPopupApi(): PopupBrowserRuntime {
  const g = globalThis as unknown as {
    chrome?: PopupBrowserRuntime;
    browser?: PopupBrowserRuntime;
  };
  return g.chrome ?? g.browser ?? {};
}

function sendPopupMessage(message: PopupMessage): Promise<ExtensionState> {
  const runtime = getPopupApi().runtime;
  if (!runtime?.sendMessage) {
    return Promise.resolve({ ...DEFAULT_EXTENSION_STATE });
  }
  return new Promise<ExtensionState>((resolve) => {
    try {
      const maybePromise = runtime.sendMessage?.(
        message,
        (resp: ExtensionState) => {
          resolve(resp ?? { ...DEFAULT_EXTENSION_STATE });
        },
      );
      if (maybePromise && typeof maybePromise.then === "function") {
        maybePromise
          .then(resolve)
          .catch(() => resolve({ ...DEFAULT_EXTENSION_STATE }));
      }
    } catch {
      resolve({ ...DEFAULT_EXTENSION_STATE });
    }
  });
}

async function queryActiveTab(): Promise<{ id?: number; url?: string } | null> {
  const tabsApi = getPopupApi().tabs;
  if (!tabsApi?.query) return null;
  return new Promise((resolve) => {
    try {
      const maybePromise = tabsApi.query?.(
        { active: true, currentWindow: true },
        (tabs) => resolve(tabs?.[0] ?? null),
      );
      if (maybePromise && typeof maybePromise.then === "function") {
        maybePromise
          .then((tabs) => resolve(tabs?.[0] ?? null))
          .catch(() => resolve(null));
      }
    } catch {
      resolve(null);
    }
  });
}

async function collectActiveTabMedia(
  tabId: number | undefined,
): Promise<{ items: DetectedMediaItem[]; pageUrl?: string }> {
  const tabsApi = getPopupApi().tabs;
  if (!tabsApi?.sendMessage || typeof tabId !== "number") {
    return { items: [] };
  }
  return new Promise((resolve) => {
    try {
      const maybePromise = tabsApi.sendMessage?.(
        tabId,
        { type: "collect_media" },
        (resp) => resolve({ items: resp?.items ?? [], pageUrl: resp?.pageUrl }),
      );
      if (maybePromise && typeof maybePromise.then === "function") {
        maybePromise
          .then((resp) =>
            resolve({ items: resp?.items ?? [], pageUrl: resp?.pageUrl }),
          )
          .catch(() => resolve({ items: [] }));
      }
    } catch {
      resolve({ items: [] });
    }
  });
}

let activeDomain: string | null = null;
let activePageUrl: string | null = null;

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
      : "Offline (Fail-open)";
  }
  if (toggle) {
    toggle.checked = state.enabled;
  }
  if (minSizeEl) {
    minSizeEl.textContent = `${state.minimumInterceptSizeKb.toLocaleString()} KB`;
  }
  if (countEl) {
    countEl.textContent = state.interceptedCount.toLocaleString();
  }
  if (versionEl) {
    versionEl.textContent = state.hostVersion
      ? `DropDock v${state.hostVersion}`
      : "Fail-open safe";
  }

  const excludedList = Array.isArray(state.excludedDomains)
    ? state.excludedDomains
    : [];

  if (siteRow && domainEl && excludeBtn) {
    if (activeDomain) {
      siteRow.hidden = false;
      domainEl.textContent = activeDomain;
      const isExcluded = excludedList.some(
        (d) => activeDomain === d || activeDomain?.endsWith(`.${d}`),
      );
      excludeBtn.setAttribute("data-excluded", isExcluded ? "true" : "false");
      excludeBtn.textContent = isExcluded ? "Allow Site" : "Exclude Site";
    } else {
      siteRow.hidden = true;
    }
  }

  if (excludedWrap && excludedChips) {
    excludedChips.replaceChildren();
    if (excludedList.length === 0) {
      excludedWrap.hidden = true;
    } else {
      excludedWrap.hidden = false;
      for (const dom of excludedList) {
        const chip = document.createElement("button");
        chip.type = "button";
        chip.className = "chip-btn";
        chip.textContent = `${dom} ×`;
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
  const countEl = document.getElementById("media-count");
  const listEl = document.getElementById("media-list");
  if (countEl) countEl.textContent = String(items.length);
  if (!listEl) return;

  listEl.replaceChildren();
  if (items.length === 0) {
    const empty = document.createElement("p");
    empty.className = "empty-media";
    empty.textContent = "No direct media links detected";
    listEl.appendChild(empty);
    return;
  }

  for (const item of items.slice(0, 6)) {
    const row = document.createElement("div");
    row.className = "media-row";

    const info = document.createElement("div");
    info.className = "media-info";

    const name = document.createElement("span");
    name.className = "media-name";
    name.textContent = item.label;
    name.title = item.url;

    const ext = document.createElement("span");
    ext.className = "media-ext";
    const metaParts = [
      item.ext.toUpperCase(),
      item.quality ?? item.kind,
      item.sizeBytes && item.sizeBytes > 0
        ? item.sizeBytes >= 1024 * 1024
          ? `${(item.sizeBytes / (1024 * 1024)).toFixed(1)} MB`
          : `${Math.max(1, Math.round(item.sizeBytes / 1024))} KB`
        : null,
    ].filter(Boolean);
    ext.textContent = metaParts.join(" · ");

    info.append(name, ext);

    const sendBtn = document.createElement("button");
    sendBtn.type = "button";
    sendBtn.className = "btn-secondary btn-compact";
    sendBtn.textContent = "Send";
    sendBtn.addEventListener("click", () => {
      sendBtn.disabled = true;
      sendBtn.textContent = "Sent";
      void sendPopupMessage({
        type: "enqueue_url",
        url: item.url,
        filename: item.filename ?? null,
        referer: activePageUrl,
        mimeType: item.mimeType ?? null,
        fileSize: item.sizeBytes ?? null,
      }).then(renderPopup);
    });

    row.append(info, sendBtn);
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
    const [media, bgResp] = await Promise.all([
      collectActiveTabMedia(tab.id),
      new Promise<{ items?: DetectedMediaItem[] }>((resolve) => {
        const rt = getPopupApi().runtime;
        if (!rt?.sendMessage) {
          resolve({ items: [] });
          return;
        }
        try {
          const maybe = rt.sendMessage(
            { type: "get_tab_media", tabId: tab.id },
            (resp) =>
              resolve(
                (resp as unknown as { items?: DetectedMediaItem[] }) ?? {
                  items: [],
                },
              ),
          );
          if (maybe && typeof maybe.then === "function") {
            maybe
              .then((resp) =>
                resolve(
                  (resp as unknown as { items?: DetectedMediaItem[] }) ?? {
                    items: [],
                  },
                ),
              )
              .catch(() => resolve({ items: [] }));
          }
        } catch {
          resolve({ items: [] });
        }
      }),
    ]);
    if (media.pageUrl) activePageUrl = media.pageUrl;
    renderMediaList(mergeMediaCandidates(bgResp?.items ?? [], media.items, 12));
  }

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
