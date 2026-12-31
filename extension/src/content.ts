// Self-contained content script (zero ES module imports for classic MV3 content_scripts compatibility)
(() => {
  interface RuntimeMessageResponse {
    ok?: boolean;
    error?: string;
  }

  interface ContentRuntime {
    lastError?: { message?: string };
    sendMessage?: (
      msg: unknown,
      cb?: (resp: RuntimeMessageResponse | undefined) => void,
    ) => Promise<RuntimeMessageResponse | undefined> | undefined;
  }

  const g = globalThis as unknown as {
    chrome?: { runtime?: ContentRuntime };
    browser?: { runtime?: ContentRuntime };
  };
  const rt = g.chrome?.runtime ?? g.browser?.runtime;
  if (!rt) return;
  const runtime = rt;

  function isHttpUrl(raw: string | undefined | null): raw is string {
    if (!raw) return false;
    try {
      const parsed = new URL(raw);
      return parsed.protocol === "http:" || parsed.protocol === "https:";
    } catch {
      return false;
    }
  }

  function cleanTitle(raw: string | null | undefined): string | null {
    if (!raw) return null;
    const cleaned = raw
      .replace(/^\(\d+\)\s*/, "")
      .replace(/\s*[-|]\s*YouTube\s*$/i, "")
      .replace(/\s+/g, " ")
      .trim();
    return cleaned.length > 0 ? cleaned : null;
  }

  function normalizeYouTubeUrl(rawUrl: string): string {
    try {
      const parsed = new URL(rawUrl);
      const host = parsed.hostname.toLowerCase().replace(/^www\./, "");
      if (
        (host === "youtube.com" ||
          host === "m.youtube.com" ||
          host === "youtube-nocookie.com") &&
        parsed.pathname.startsWith("/embed/")
      ) {
        const id = parsed.pathname.slice("/embed/".length).split("/")[0]?.trim();
        if (id) {
          return `https://www.youtube.com/watch?v=${encodeURIComponent(id)}`;
        }
      }
      return parsed.toString();
    } catch {
      return rawUrl;
    }
  }

  function resolveYouTubeCardInfo(
    video: HTMLVideoElement,
  ): { url: string; title: string | null } | null {
    const card = video.closest(
      "ytd-rich-item-renderer, ytd-video-renderer, ytd-compact-video-renderer, ytd-grid-video-renderer, ytd-reel-video-renderer, ytd-playlist-video-renderer, ytd-video-preview",
    );
    const link = (card?.querySelector(
      'a[href*="/watch?v="], a[href*="/shorts/"], a[href*="/live/"]',
    ) ??
      document.querySelector(
        'ytd-video-preview a[href*="/watch?v="], ytd-video-preview a[href*="/shorts/"]',
      )) as HTMLAnchorElement | null;
    if (!link?.href || !isHttpUrl(link.href)) return null;
    const scope: ParentNode | null = card ?? link.closest("ytd-video-preview");
    const titleEl = scope?.querySelector(
      "#video-title, h3 a, .title, [aria-label]",
    ) as HTMLElement | null;
    const rawTitle =
      titleEl?.textContent?.trim() ||
      link.getAttribute("title") ||
      link.getAttribute("aria-label") ||
      null;
    return {
      url: normalizeYouTubeUrl(link.href),
      title: cleanTitle(rawTitle),
    };
  }

  function resolveVideoTarget(
    video: HTMLVideoElement | null,
  ): { url: string; title: string | null } | null {
    const locUrl = window.location.href;
    let host = "";
    let pathname = "";
    try {
      const parsed = new URL(locUrl);
      host = parsed.hostname.toLowerCase().replace(/^www\./, "");
      pathname = parsed.pathname;
    } catch {
      // Ignore malformed location
    }

    const isYouTube =
      host === "youtube.com" ||
      host === "m.youtube.com" ||
      host === "music.youtube.com" ||
      host === "youtu.be" ||
      host === "youtube-nocookie.com";

    if (isYouTube) {
      const isDirectVideoPage =
        pathname === "/watch" ||
        pathname.startsWith("/shorts/") ||
        pathname.startsWith("/live/") ||
        pathname.startsWith("/embed/") ||
        host === "youtu.be";

      if (isDirectVideoPage) {
        const ytTitleEl = document.querySelector(
          "ytd-watch-metadata h1, h1.ytd-watch-metadata, ytd-reel-player-header-renderer h2, #title h1",
        );
        const title =
          cleanTitle(ytTitleEl?.textContent) ?? cleanTitle(document.title);
        return { url: normalizeYouTubeUrl(locUrl), title };
      }

      if (video) {
        const cardInfo = resolveYouTubeCardInfo(video);
        if (cardInfo) return cardInfo;
      }

      // Never send bare YouTube homepage / search URL to yt-dlp
      const src = video?.currentSrc;
      if (isHttpUrl(src)) {
        return { url: src, title: cleanTitle(document.title) };
      }
      return null;
    }

    const directSrc = video?.currentSrc;
    if (isHttpUrl(directSrc) && !/\.(m3u8|mpd)(\?|$)/i.test(directSrc)) {
      return { url: directSrc, title: cleanTitle(document.title) };
    }
    if (isHttpUrl(locUrl)) {
      return { url: locUrl, title: cleanTitle(document.title) };
    }
    return null;
  }

  function sendRuntimeMessageOnce(
    payload: unknown,
    timeoutMs = 12000,
  ): Promise<{ ok: boolean; error?: string; transient?: boolean }> {
    return new Promise((resolve) => {
      let settled = false;
      const timer = window.setTimeout(() => {
        if (settled) return;
        settled = true;
        resolve({ ok: false, error: "Request timed out", transient: true });
      }, timeoutMs);

      const finish = (result: {
        ok: boolean;
        error?: string;
        transient?: boolean;
      }) => {
        if (settled) return;
        settled = true;
        window.clearTimeout(timer);
        resolve(result);
      };

      const handleResponse = (resp: RuntimeMessageResponse | undefined) => {
        const lastErrMsg = runtime.lastError?.message;
        if (lastErrMsg) {
          const transient = /receiving end|port closed|disconnected/i.test(
            lastErrMsg,
          );
          finish({ ok: false, error: lastErrMsg, transient });
          return;
        }
        if (resp?.ok) {
          finish({ ok: true });
          return;
        }
        finish({
          ok: false,
          error: resp?.error || "DropDock rejected or is offline",
        });
      };

      try {
        const maybe = runtime.sendMessage?.(payload, handleResponse);
        if (maybe && typeof maybe.then === "function") {
          maybe
            .then((resp) => handleResponse(resp))
            .catch((err: unknown) => {
              const msg = err instanceof Error ? err.message : String(err);
              const transient = /receiving end|port closed|disconnected/i.test(
                msg,
              );
              finish({ ok: false, error: msg, transient });
            });
        }
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        finish({ ok: false, error: msg });
      }
    });
  }

  async function sendVideoToDropDock(
    url: string,
    title: string | null,
  ): Promise<{ ok: boolean; error?: string }> {
    const payload = {
      type: "enqueue_video_url",
      url,
      title,
    };
    const first = await sendRuntimeMessageOnce(payload);
    if (first.ok || !first.transient) {
      return first;
    }
    await new Promise((r) => window.setTimeout(r, 150));
    return sendRuntimeMessageOnce(payload);
  }

  // Alt+Click bypass: notify background worker right before link triggers navigation/download
  document.addEventListener(
    "click",
    (event) => {
      if (!event.altKey) return;
      const target = event.target as Element | null;
      const anchor = target?.closest?.("a[href]") as HTMLAnchorElement | null;
      if (!anchor || !isHttpUrl(anchor.href)) return;
      try {
        const maybe = runtime.sendMessage?.(
          { type: "mark_alt_bypass", url: anchor.href },
          () => {
            void runtime.lastError;
          },
        );
        if (maybe && typeof maybe.catch === "function") {
          void maybe.catch(() => {});
        }
      } catch {
        // Ignore transient runtime disconnection
      }
    },
    true,
  );

  // Floating video download button anchored to visible <video> players (>= 180x100px)
  const HOST_ID = "dropdock-floating-video-host";
  const MIN_WIDTH = 180;
  const MIN_HEIGHT = 100;

  let activeVideo: HTMLVideoElement | null = null;
  let activeTarget: { url: string; title: string | null } | null = null;
  let hideTimer: number | null = null;
  let pointerInsideHost = false;
  let sending = false;
  let resetLabelTimer: number | null = null;
  let pendingPoint: { x: number; y: number } | null = null;
  let rafId: number | null = null;

  function setButtonState(
    btn: HTMLButtonElement,
    labelEl: HTMLSpanElement,
    mode: "idle" | "sending" | "sent" | "error",
    errorText?: string,
  ) {
    if (resetLabelTimer !== null) {
      window.clearTimeout(resetLabelTimer);
      resetLabelTimer = null;
    }
    btn.dataset.state = mode;
    btn.disabled = mode === "sending";
    if (mode === "sending") {
      labelEl.textContent = "Sending...";
      btn.title = "Sending video URL to DropDock";
    } else if (mode === "sent") {
      labelEl.textContent = "Sent";
      btn.title = "Sent to DropDock";
      resetLabelTimer = window.setTimeout(() => {
        setButtonState(btn, labelEl, "idle");
      }, 1800);
    } else if (mode === "error") {
      const msg = errorText || "DropDock could not receive this video";
      console.warn("[DropDock] Video download failed:", msg);
      labelEl.textContent = /context invalidated/i.test(msg)
        ? "Reload tab"
        : "Failed";
      btn.title = msg;
      resetLabelTimer = window.setTimeout(() => {
        setButtonState(btn, labelEl, "idle");
      }, 3200);
    } else {
      labelEl.textContent = "Download";
      btn.title = "Download video with DropDock";
    }
  }

  function mountHostInActiveRoot(host: HTMLDivElement) {
    const targetRoot = document.fullscreenElement ?? document.documentElement;
    if (host.parentElement !== targetRoot) {
      targetRoot.appendChild(host);
    }
  }

  function ensureFloatingButton(): {
    host: HTMLDivElement;
    btn: HTMLButtonElement;
    labelEl: HTMLSpanElement;
  } {
    let host = document.getElementById(HOST_ID) as HTMLDivElement | null;
    if (host?.shadowRoot) {
      mountHostInActiveRoot(host);
      const btn = host.shadowRoot.querySelector("button") as HTMLButtonElement;
      const labelEl = host.shadowRoot.querySelector(
        ".dd-label",
      ) as HTMLSpanElement;
      return { host, btn, labelEl };
    }

    host = document.createElement("div");
    host.id = HOST_ID;
    host.style.position = "fixed";
    host.style.zIndex = "2147483647";
    host.style.display = "none";
    host.style.pointerEvents = "auto";
    host.style.top = "0px";
    host.style.left = "0px";
    const shadow = host.attachShadow({ mode: "open" });

    const style = document.createElement("style");
    style.textContent = `
      button {
        all: unset;
        box-sizing: border-box;
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 6px 12px;
        border-radius: 8px;
        background: rgba(20, 22, 30, 0.9);
        color: #ffffff;
        border: 1px solid rgba(255, 255, 255, 0.18);
        font: 500 12px/1.2 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
        cursor: pointer;
        user-select: none;
        box-shadow: 0 4px 14px rgba(0, 0, 0, 0.32);
        transition: background 140ms ease, border-color 140ms ease, transform 120ms ease;
      }
      button:hover:not(:disabled) {
        background: #5048e5;
        border-color: rgba(255, 255, 255, 0.3);
      }
      button:active:not(:disabled) {
        transform: scale(0.97);
      }
      button:disabled {
        cursor: wait;
        opacity: 0.9;
      }
      button[data-state="sent"] {
        background: #047857;
        border-color: rgba(255, 255, 255, 0.25);
      }
      button[data-state="error"] {
        background: #b91c1c;
        border-color: rgba(255, 255, 255, 0.25);
      }
      svg {
        width: 14px;
        height: 14px;
        flex-shrink: 0;
      }
    `;

    const btn = document.createElement("button");
    btn.type = "button";
    btn.dataset.state = "idle";
    btn.title = "Download video with DropDock";
    btn.setAttribute("aria-label", "Download video with DropDock");

    const svgNS = "http://www.w3.org/2000/svg";
    const icon = document.createElementNS(svgNS, "svg");
    icon.setAttribute("viewBox", "0 0 24 24");
    icon.setAttribute("fill", "none");
    icon.setAttribute("stroke", "currentColor");
    icon.setAttribute("stroke-width", "2");
    icon.setAttribute("stroke-linecap", "round");
    icon.setAttribute("stroke-linejoin", "round");
    icon.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(svgNS, "path");
    path.setAttribute("d", "M12 3v12m0 0l-4-4m4 4l4-4M4 17v2a2 2 0 002 2h12a2 2 0 002-2v-2");
    icon.appendChild(path);

    const labelEl = document.createElement("span");
    labelEl.className = "dd-label";
    labelEl.textContent = "Download";

    btn.appendChild(icon);
    btn.appendChild(labelEl);

    const stopPlayerHijack = (e: Event) => {
      e.preventDefault();
      e.stopPropagation();
    };
    btn.addEventListener("pointerdown", stopPlayerHijack);
    btn.addEventListener("mousedown", stopPlayerHijack);
    btn.addEventListener("mouseup", stopPlayerHijack);

    btn.addEventListener("click", (e) => {
      stopPlayerHijack(e);
      if (sending) return;
      const target = resolveVideoTarget(activeVideo) ?? activeTarget;
      if (!target) {
        setButtonState(btn, labelEl, "error", "No downloadable video URL found");
        return;
      }
      sending = true;
      setButtonState(btn, labelEl, "sending");
      void sendVideoToDropDock(target.url, target.title)
        .then((res) => {
          if (res.ok) {
            setButtonState(btn, labelEl, "sent");
          } else {
            setButtonState(btn, labelEl, "error", res.error);
          }
        })
        .finally(() => {
          sending = false;
        });
    });

    host.addEventListener("mouseenter", () => {
      pointerInsideHost = true;
      cancelHide();
    });
    host.addEventListener("mouseleave", () => {
      pointerInsideHost = false;
      scheduleHide(250);
    });

    shadow.appendChild(style);
    shadow.appendChild(btn);
    mountHostInActiveRoot(host);
    return { host, btn, labelEl };
  }

  function cancelHide() {
    if (hideTimer !== null) {
      window.clearTimeout(hideTimer);
      hideTimer = null;
    }
  }

  function hideImmediately() {
    cancelHide();
    const host = document.getElementById(HOST_ID) as HTMLDivElement | null;
    if (host) {
      host.style.display = "none";
    }
  }

  function scheduleHide(delayMs = 350) {
    if (pointerInsideHost || sending) return;
    cancelHide();
    hideTimer = window.setTimeout(() => {
      hideTimer = null;
      if (!pointerInsideHost && !sending) {
        hideImmediately();
      }
    }, delayMs);
  }

  function isVideoVisible(rect: DOMRect): boolean {
    return (
      rect.width >= MIN_WIDTH &&
      rect.height >= MIN_HEIGHT &&
      rect.bottom > 24 &&
      rect.top < window.innerHeight - 24 &&
      rect.right > 24 &&
      rect.left < window.innerWidth - 24
    );
  }

  function positionForVideo(
    video: HTMLVideoElement,
    resolvedTarget?: { url: string; title: string | null } | null,
  ) {
    if (!video.isConnected) {
      activeVideo = null;
      activeTarget = null;
      hideImmediately();
      return;
    }
    const rect = video.getBoundingClientRect();
    if (!isVideoVisible(rect)) {
      hideImmediately();
      return;
    }
    const { host, btn } = ensureFloatingButton();
    activeVideo = video;
    if (resolvedTarget) {
      activeTarget = resolvedTarget;
    }
    cancelHide();
    host.style.display = "block";
    const btnWidth = btn.offsetWidth || 98;
    const top = Math.max(8, Math.min(window.innerHeight - 40, Math.round(rect.top + 12)));
    const left = Math.max(
      8,
      Math.min(window.innerWidth - btnWidth - 8, Math.round(rect.right - btnWidth - 12)),
    );
    host.style.top = `${top}px`;
    host.style.left = `${left}px`;
  }

  function findVideoAtPoint(clientX: number, clientY: number): HTMLVideoElement | null {
    const videos = document.querySelectorAll("video");
    let best: HTMLVideoElement | null = null;
    let bestArea = 0;

    for (let i = 0; i < videos.length; i += 1) {
      const video = videos[i] as HTMLVideoElement;
      const rect = video.getBoundingClientRect();
      if (!isVideoVisible(rect)) continue;
      if (
        clientX >= rect.left &&
        clientX <= rect.right &&
        clientY >= rect.top &&
        clientY <= rect.bottom
      ) {
        const area = rect.width * rect.height;
        if (area >= bestArea) {
          best = video;
          bestArea = area;
        }
      }
    }
    return best;
  }

  function processPointerCheck() {
    rafId = null;
    if (!pendingPoint) return;
    const { x, y } = pendingPoint;
    pendingPoint = null;
    if (pointerInsideHost) return;

    const hit = findVideoAtPoint(x, y);
    if (hit) {
      // Only show button when we can actually resolve a video URL (avoids broken button on blank home feed)
      const resolved = resolveVideoTarget(hit);
      if (resolved) {
        positionForVideo(hit, resolved);
      } else {
        scheduleHide(250);
      }
    } else {
      scheduleHide(350);
    }
  }

  function onPointerMove(event: PointerEvent | MouseEvent) {
    pendingPoint = { x: event.clientX, y: event.clientY };
    if (rafId === null) {
      rafId = window.requestAnimationFrame(processPointerMoveSafe);
    }
  }

  function processPointerMoveSafe() {
    processPointerCheck();
  }

  document.addEventListener("pointermove", onPointerMove, {
    capture: true,
    passive: true,
  });
  document.addEventListener("mousemove", onPointerMove, {
    capture: true,
    passive: true,
  });
  document.addEventListener(
    "mouseleave",
    () => {
      if (!pointerInsideHost) scheduleHide(200);
    },
    true,
  );

  window.addEventListener(
    "scroll",
    () => {
      if (activeVideo) {
        const host = document.getElementById(HOST_ID) as HTMLDivElement | null;
        if (host && host.style.display !== "none") {
          positionForVideo(activeVideo);
        }
      }
    },
    { passive: true },
  );

  window.addEventListener(
    "resize",
    () => {
      if (activeVideo) {
        const host = document.getElementById(HOST_ID) as HTMLDivElement | null;
        if (host && host.style.display !== "none") {
          positionForVideo(activeVideo);
        }
      }
    },
    { passive: true },
  );

  document.addEventListener("fullscreenchange", () => {
    const host = document.getElementById(HOST_ID) as HTMLDivElement | null;
    if (host) {
      mountHostInActiveRoot(host);
      if (activeVideo && host.style.display !== "none") {
        positionForVideo(activeVideo);
      }
    }
  });

  // Reset state cleanly across YouTube SPA navigations
  document.addEventListener("yt-navigate-finish", () => {
    activeVideo = null;
    activeTarget = null;
    hideImmediately();
  });
  window.addEventListener("popstate", () => {
    activeVideo = null;
    activeTarget = null;
    hideImmediately();
  });
})();
