// Self-contained content script (zero ES module imports for classic MV3 content_scripts compatibility)
(() => {
  interface ContentRuntime {
    lastError?: { message?: string };
    sendMessage?: (
      msg: unknown,
      cb?: (resp: unknown) => void,
    ) => Promise<unknown> | undefined;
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
  let activeVideo: HTMLVideoElement | null = null;
  let hideTimer: number | null = null;

  function ensureFloatingButton(): {
    host: HTMLDivElement;
    btn: HTMLButtonElement;
  } {
    let host = document.getElementById(HOST_ID) as HTMLDivElement | null;
    if (host?.shadowRoot) {
      const btn = host.shadowRoot.querySelector("button") as HTMLButtonElement;
      return { host, btn };
    }
    host = document.createElement("div");
    host.id = HOST_ID;
    host.style.position = "absolute";
    host.style.zIndex = "2147483647";
    host.style.display = "none";
    host.style.pointerEvents = "auto";
    const shadow = host.attachShadow({ mode: "open" });

    const style = document.createElement("style");
    style.textContent = `
      button {
        all: unset;
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 6px 12px;
        border-radius: 8px;
        background: rgba(23, 23, 23, 0.92);
        color: #ffffff;
        border: 1px solid rgba(255, 255, 255, 0.16);
        font: 500 12px/1.2 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
        cursor: pointer;
        box-shadow: 0 4px 12px rgba(0, 0, 0, 0.28);
        transition: background 150ms ease, transform 120ms ease;
      }
      button:hover {
        background: #171717;
        transform: translateY(-1px);
      }
      button:active {
        transform: scale(0.98);
      }
    `;

    const btn = document.createElement("button");
    btn.type = "button";
    btn.textContent = "Download";
    btn.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      const targetUrl =
        activeVideo?.currentSrc && activeVideo.currentSrc.startsWith("http")
          ? activeVideo.currentSrc
          : window.location.href;
      try {
        const pageTitle = (document.title || "")
          .replace(/\s*[-|]\s*YouTube\s*$/i, "")
          .trim();
        const maybe = runtime.sendMessage?.(
          {
            type: "enqueue_video_url",
            url: isHttpUrl(window.location.href) ? window.location.href : targetUrl,
            title: pageTitle || null,
          },
          () => {
            void runtime.lastError;
          },
        );
        if (maybe && typeof maybe.catch === "function") {
          void maybe.catch(() => {});
        }
        btn.textContent = "Sent";
        window.setTimeout(() => {
          btn.textContent = "Download";
        }, 1800);
      } catch {
        // Ignore transient runtime disconnection
      }
    });

    host.addEventListener("mouseenter", () => {
      if (hideTimer !== null) {
        window.clearTimeout(hideTimer);
        hideTimer = null;
      }
    });
    host.addEventListener("mouseleave", () => {
      hideTimer = window.setTimeout(() => {
        if (host) host.style.display = "none";
      }, 300);
    });

    shadow.appendChild(style);
    shadow.appendChild(btn);
    document.documentElement.appendChild(host);
    return { host, btn };
  }

  function scheduleHide() {
    if (hideTimer !== null) {
      window.clearTimeout(hideTimer);
    }
    hideTimer = window.setTimeout(() => {
      const host = document.getElementById(HOST_ID) as HTMLDivElement | null;
      if (host) host.style.display = "none";
      hideTimer = null;
    }, 250);
  }

  function positionForVideo(video: HTMLVideoElement) {
    const rect = video.getBoundingClientRect();
    if (
      rect.width < 180 ||
      rect.height < 100 ||
      rect.bottom <= 20 ||
      rect.top >= window.innerHeight
    ) {
      const existing = document.getElementById(HOST_ID) as HTMLDivElement | null;
      if (existing) existing.style.display = "none";
      return;
    }
    const { host, btn } = ensureFloatingButton();
    if (activeVideo !== video) {
      activeVideo = video;
      if (!video.dataset.dropdockHoverBound) {
        video.dataset.dropdockHoverBound = "1";
        video.addEventListener("mouseleave", scheduleHide);
      }
    }
    if (hideTimer !== null) {
      window.clearTimeout(hideTimer);
      hideTimer = null;
    }
    host.style.display = "block";
    const btnWidth = btn.offsetWidth || 82;
    host.style.top = `${Math.round(rect.top + window.scrollY + 12)}px`;
    host.style.left = `${Math.round(rect.right + window.scrollX - btnWidth - 12)}px`;
  }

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

  document.addEventListener(
    "mouseover",
    (event) => {
      const target = event.target as Element | null;
      const video = target?.closest?.("video") as HTMLVideoElement | null;
      if (video) {
        positionForVideo(video);
      }
    },
    true,
  );
})();
