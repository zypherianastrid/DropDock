import {
  DEFAULT_EXTENSION_STATE,
  type ExtensionState,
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
  };
  tabs?: {
    query?: (
      info: { active: boolean; currentWindow: boolean },
      cb?: (tabs: Array<{ id?: number; url?: string }>) => void,
    ) => Promise<Array<{ id?: number; url?: string }>> | undefined;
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

let activeDomain: string | null = null;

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
      ? `Host v${state.hostVersion ?? "1.3.0"}`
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

async function initPopup(): Promise<void> {
  const [initial, tab] = await Promise.all([
    sendPopupMessage({ type: "ping_host" }),
    queryActiveTab(),
  ]);
  activeDomain = normalizeDomain(tab?.url);
  renderPopup(initial);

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
  document.addEventListener("DOMContentLoaded", () => {
    void initPopup();
  });
}
