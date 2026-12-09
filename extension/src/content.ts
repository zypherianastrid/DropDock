// Self-contained content script (zero ES module imports for classic MV3 content_scripts compatibility)
(() => {
  interface DetectedItem {
    url: string;
    label: string;
    kind: string;
    ext: string;
    quality?: string;
    sizeBytes?: number;
    mimeType?: string;
    filename?: string;
    hasAudio?: boolean;
  }

  interface ContentRuntime {
    lastError?: { message?: string };
    sendMessage?: (
      msg: unknown,
      cb?: (resp: unknown) => void,
    ) => Promise<unknown> | undefined;
    onMessage?: {
      addListener: (
        cb: (
          msg: { type?: string; items?: DetectedItem[] },
          sender: unknown,
          sendResponse: (resp: unknown) => void,
        ) => boolean | undefined,
      ) => void;
    };
  }

  const g = globalThis as unknown as {
    chrome?: { runtime?: ContentRuntime };
    browser?: { runtime?: ContentRuntime };
  };
  const runtime = g.chrome?.runtime ?? g.browser?.runtime;
  if (!runtime) return;

  const MEDIA_EXT_MAP: Record<string, string> = {
    mp4: "video",
    webm: "video",
    mkv: "video",
    mov: "video",
    avi: "video",
    m4v: "video",
    m3u8: "video",
    mpd: "video",
    mp3: "audio",
    flac: "audio",
    wav: "audio",
    aac: "audio",
    ogg: "audio",
    m4a: "audio",
    opus: "audio",
    zip: "archive",
    "7z": "archive",
    rar: "archive",
    tar: "archive",
    gz: "archive",
    xz: "archive",
    zst: "archive",
    exe: "installer",
    msi: "installer",
    msix: "installer",
    iso: "installer",
    dmg: "installer",
    apk: "installer",
    pdf: "link",
  };

  const ITAG_META: Record<
    string,
    {
      quality: string;
      ext: string;
      kind: "video" | "audio";
      hasAudio: boolean;
      mimeType: string;
    }
  > = {
    "18": {
      quality: "360p",
      ext: "mp4",
      kind: "video",
      hasAudio: true,
      mimeType: "video/mp4",
    },
    "22": {
      quality: "720p",
      ext: "mp4",
      kind: "video",
      hasAudio: true,
      mimeType: "video/mp4",
    },
    "37": {
      quality: "1080p",
      ext: "mp4",
      kind: "video",
      hasAudio: true,
      mimeType: "video/mp4",
    },
    "134": {
      quality: "360p",
      ext: "mp4",
      kind: "video",
      hasAudio: false,
      mimeType: "video/mp4",
    },
    "135": {
      quality: "480p",
      ext: "mp4",
      kind: "video",
      hasAudio: false,
      mimeType: "video/mp4",
    },
    "136": {
      quality: "720p",
      ext: "mp4",
      kind: "video",
      hasAudio: false,
      mimeType: "video/mp4",
    },
    "137": {
      quality: "1080p",
      ext: "mp4",
      kind: "video",
      hasAudio: false,
      mimeType: "video/mp4",
    },
    "298": {
      quality: "720p60",
      ext: "mp4",
      kind: "video",
      hasAudio: false,
      mimeType: "video/mp4",
    },
    "299": {
      quality: "1080p60",
      ext: "mp4",
      kind: "video",
      hasAudio: false,
      mimeType: "video/mp4",
    },
    "244": {
      quality: "480p",
      ext: "webm",
      kind: "video",
      hasAudio: false,
      mimeType: "video/webm",
    },
    "247": {
      quality: "720p",
      ext: "webm",
      kind: "video",
      hasAudio: false,
      mimeType: "video/webm",
    },
    "248": {
      quality: "1080p",
      ext: "webm",
      kind: "video",
      hasAudio: false,
      mimeType: "video/webm",
    },
    "271": {
      quality: "1440p",
      ext: "webm",
      kind: "video",
      hasAudio: false,
      mimeType: "video/webm",
    },
    "313": {
      quality: "2160p",
      ext: "webm",
      kind: "video",
      hasAudio: false,
      mimeType: "video/webm",
    },
    "140": {
      quality: "128kbps",
      ext: "m4a",
      kind: "audio",
      hasAudio: true,
      mimeType: "audio/mp4",
    },
    "251": {
      quality: "160kbps Opus",
      ext: "webm",
      kind: "audio",
      hasAudio: true,
      mimeType: "audio/webm",
    },
  };

  function isHttpUrl(raw: string | undefined | null): raw is string {
    if (!raw) return false;
    try {
      const parsed = new URL(raw);
      return parsed.protocol === "http:" || parsed.protocol === "https:";
    } catch {
      return false;
    }
  }

  function cleanPageTitle(): string {
    const h1Title = document
      .querySelector(
        "h1.ytd-watch-metadata yt-formatted-string, #title h1 yt-formatted-string",
      )
      ?.textContent?.trim();
    if (h1Title && !/^youtube$/i.test(h1Title)) {
      return h1Title;
    }
    const raw = (document.title || "")
      .replace(/\s*-\s*YouTube$/i, "")
      .replace(/^\(\d+\)\s*/, "")
      .trim();
    return raw && !/^youtube$/i.test(raw) ? raw : "";
  }

  function extractYouTubeVideoId(rawHref: string): string | null {
    try {
      const parsed = new URL(rawHref);
      const host = parsed.hostname.toLowerCase();
      if (
        !host.endsWith("youtube.com") &&
        !host.endsWith("youtube-nocookie.com")
      ) {
        return null;
      }
      if (parsed.pathname === "/watch") {
        const v = parsed.searchParams.get("v");
        return v && /^[a-zA-Z0-9_-]{6,20}$/.test(v) ? v : null;
      }
      const parts = parsed.pathname.split("/").filter(Boolean);
      if (
        (parts[0] === "shorts" ||
          parts[0] === "live" ||
          parts[0] === "embed") &&
        parts[1] &&
        /^[a-zA-Z0-9_-]{6,20}$/.test(parts[1])
      ) {
        return parts[1];
      }
      return null;
    } catch {
      return null;
    }
  }

  function extractInnerTubeApiKey(): string | null {
    for (const scriptEl of document.querySelectorAll("script")) {
      const txt = scriptEl.textContent ?? "";
      const match = txt.match(/"INNERTUBE_API_KEY":"([^"]+)"/);
      if (match?.[1]) return match[1];
    }
    return null;
  }

  function sanitizeFilename(title: string, ext: string): string {
    const safeExt = ext.toLowerCase().replace(/[^a-z0-9]/g, "") || "mp4";
    const base = title
      .replace(/[\\/:*?"<>|]+/g, " ")
      .replace(/\s+/g, " ")
      .trim()
      .replace(/^\.+|\.+$/g, "")
      .slice(0, 110)
      .trim();
    return `${base || "video"}.${safeExt}`;
  }

  function formatBytesCompact(bytes?: number): string {
    if (!bytes || !Number.isFinite(bytes) || bytes <= 0) return "";
    if (bytes >= 1024 * 1024 * 1024) {
      return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
    }
    if (bytes >= 1024 * 1024) {
      return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    }
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  function sendRuntimeMsg<T = unknown>(msg: unknown): Promise<T | null> {
    if (!runtime?.sendMessage) return Promise.resolve(null);
    return new Promise((resolve) => {
      let settled = false;
      const done = (val: T | null) => {
        if (!settled) {
          settled = true;
          resolve(val);
        }
      };
      try {
        const maybePromise = runtime.sendMessage?.(msg, (resp) => {
          if (runtime.lastError) {
            done(null);
            return;
          }
          done((resp as T) ?? null);
        });
        if (maybePromise && typeof maybePromise.then === "function") {
          maybePromise
            .then((resp) => done((resp as T) ?? null))
            .catch(() => done(null));
        }
      } catch {
        done(null);
      }
      setTimeout(() => done(null), 1500);
    });
  }

  // Alt+Click bypass: notify background worker right before link triggers navigation/download
  document.addEventListener(
    "click",
    (event) => {
      if (!event.altKey) return;
      const target = event.target as Element | null;
      const anchor = target?.closest?.("a[href]") as HTMLAnchorElement | null;
      if (!anchor || !isHttpUrl(anchor.href)) return;
      void sendRuntimeMsg({
        type: "mark_alt_bypass",
        url: anchor.href,
      });
    },
    true,
  );

  function extractInlineYouTubeFormats(): DetectedItem[] {
    if (!location.hostname.includes("youtube.com")) return [];
    const results: DetectedItem[] = [];
    const title = cleanPageTitle() || "YouTube Video";
    const scripts = document.querySelectorAll("script");
    for (const scriptEl of scripts) {
      const text = scriptEl.textContent ?? "";
      if (
        !text.includes("streamingData") ||
        !text.includes("googlevideo.com")
      ) {
        continue;
      }
      const marker = '"streamingData":';
      const idx = text.indexOf(marker);
      if (idx < 0) continue;
      const start = text.indexOf("{", idx + marker.length);
      if (start < 0) continue;
      let depth = 0;
      let inStr = false;
      let escaped = false;
      let end = -1;
      const limit = Math.min(text.length, start + 180_000);
      for (let i = start; i < limit; i++) {
        const ch = text[i];
        if (inStr) {
          if (escaped) {
            escaped = false;
          } else if (ch === "\\") {
            escaped = true;
          } else if (ch === '"') {
            inStr = false;
          }
          continue;
        }
        if (ch === '"') {
          inStr = true;
        } else if (ch === "{") {
          depth++;
        } else if (ch === "}") {
          depth--;
          if (depth === 0) {
            end = i;
            break;
          }
        }
      }
      if (end <= start) continue;
      try {
        const streaming = JSON.parse(text.slice(start, end + 1)) as {
          formats?: Array<{
            url?: string;
            itag?: number;
            qualityLabel?: string;
            mimeType?: string;
            contentLength?: string;
          }>;
          adaptiveFormats?: Array<{
            url?: string;
            itag?: number;
            qualityLabel?: string;
            mimeType?: string;
            contentLength?: string;
          }>;
        };
        const allFormats = [
          ...(streaming.formats ?? []).map((f) => ({ ...f, hasAudio: true })),
          ...(streaming.adaptiveFormats ?? []).map((f) => ({
            ...f,
            hasAudio: false,
          })),
        ];
        for (const fmt of allFormats) {
          if (!isHttpUrl(fmt.url)) continue;
          const itagKey = fmt.itag ? String(fmt.itag) : "";
          const profile = itagKey ? ITAG_META[itagKey] : undefined;
          const rawMime =
            fmt.mimeType?.split(";")[0]?.trim() ??
            profile?.mimeType ??
            "video/mp4";
          const isAudio = rawMime.startsWith("audio/");
          const ext =
            profile?.ext ??
            (rawMime.includes("webm") ? "webm" : isAudio ? "m4a" : "mp4");
          const quality = fmt.qualityLabel || profile?.quality;
          const hasAudio =
            isAudio || fmt.hasAudio || Boolean(profile?.hasAudio);
          const sizeBytes = fmt.contentLength
            ? Number(fmt.contentLength)
            : undefined;
          const suffix = quality
            ? hasAudio && !isAudio
              ? `${quality} · Audio`
              : quality
            : ext.toUpperCase();
          results.push({
            url: fmt.url,
            label: `${title} (${suffix})`,
            kind: isAudio ? "audio" : "video",
            ext,
            quality,
            sizeBytes:
              Number.isFinite(sizeBytes) && (sizeBytes ?? 0) > 0
                ? sizeBytes
                : undefined,
            mimeType: rawMime,
            filename: sanitizeFilename(`${title} [${quality ?? ext}]`, ext),
            hasAudio,
          });
        }
      } catch {
        // Malformed/encrypted inline JSON ignored safely
      }
      if (results.length > 0) break;
    }
    return results;
  }

  function collectDomMediaLinks(includeAnchors = true): DetectedItem[] {
    const seen = new Set<string>();
    const items: DetectedItem[] = [];
    const pageTitle = cleanPageTitle();

    const pushCandidate = (
      rawUrl: string | undefined | null,
      rawLabel: string,
      explicitKind?: string,
    ) => {
      if (!isHttpUrl(rawUrl) || seen.has(rawUrl)) return;
      let parsed: URL;
      try {
        parsed = new URL(rawUrl);
      } catch {
        return;
      }
      const pathLast = parsed.pathname.split("/").filter(Boolean).pop() ?? "";
      const dotIdx = pathLast.lastIndexOf(".");
      const ext =
        dotIdx >= 0 && dotIdx < pathLast.length - 1
          ? pathLast.slice(dotIdx + 1).toLowerCase()
          : "";
      const mappedKind = MEDIA_EXT_MAP[ext];
      if (!explicitKind && !mappedKind) return;

      seen.add(rawUrl);
      const kind = mappedKind ?? explicitKind ?? "video";
      const resolvedExt = ext || (kind === "audio" ? "m4a" : "mp4");
      const label =
        rawLabel.trim() ||
        pageTitle ||
        decodeURIComponent(pathLast || parsed.hostname);
      items.push({
        url: rawUrl,
        label,
        kind,
        ext: resolvedExt,
        filename:
          kind === "video" || kind === "audio"
            ? sanitizeFilename(label, resolvedExt)
            : undefined,
        hasAudio: kind === "video" || kind === "audio",
      });
    };

    for (const video of document.querySelectorAll("video")) {
      const el = video as HTMLVideoElement;
      const vTitle =
        el.getAttribute("title") || el.getAttribute("aria-label") || "";
      pushCandidate(el.currentSrc || el.src, vTitle, "video");
      for (const src of el.querySelectorAll("source")) {
        pushCandidate((src as HTMLSourceElement).src, vTitle, "video");
      }
    }

    for (const audio of document.querySelectorAll("audio")) {
      const el = audio as HTMLAudioElement;
      const aTitle =
        el.getAttribute("title") || el.getAttribute("aria-label") || "";
      pushCandidate(el.currentSrc || el.src, aTitle, "audio");
      for (const src of el.querySelectorAll("source")) {
        pushCandidate((src as HTMLSourceElement).src, aTitle, "audio");
      }
    }

    for (const ytItem of extractInlineYouTubeFormats()) {
      if (!seen.has(ytItem.url)) {
        seen.add(ytItem.url);
        items.push(ytItem);
      }
    }

    if (includeAnchors) {
      for (const anchor of document.querySelectorAll("a[href]")) {
        if (items.length >= 14) break;
        const el = anchor as HTMLAnchorElement;
        pushCandidate(el.href, el.textContent ?? "");
      }
    }

    return items.slice(0, 14);
  }

  function mergeStreams(a: DetectedItem[], b: DetectedItem[]): DetectedItem[] {
    const byKey = new Map<string, DetectedItem>();
    for (const item of [...a, ...b]) {
      if (!item?.url || !isHttpUrl(item.url)) continue;
      let key = item.url;
      try {
        const parsed = new URL(item.url);
        if (
          parsed.hostname.endsWith("googlevideo.com") &&
          parsed.pathname.includes("/videoplayback")
        ) {
          key = `yt:${parsed.searchParams.get("itag") ?? ""}:${parsed.searchParams.get("id") ?? ""}`;
        }
      } catch {
        // keep url key
      }
      const prev = byKey.get(key);
      byKey.set(
        key,
        prev
          ? { ...prev, ...item, sizeBytes: item.sizeBytes ?? prev.sizeBytes }
          : item,
      );
    }
    return Array.from(byKey.values()).slice(0, 16);
  }

  // --- Floating On-Page Media Grabber Overlay (Shadow DOM isolated) ---
  let capturedNetworkMedia: DetectedItem[] = [];
  let resolvedYouTubeMedia: DetectedItem[] = [];
  let lastResolvedVideoId: string | null = null;
  let resolvingVideoId: string | null = null;
  let hostEl: HTMLDivElement | null = null;
  let shadowRoot: ShadowRoot | null = null;
  let menuOpen = false;
  let dismissedForUrl: string | null = null;
  let lastKnownHref = location.href;
  let sentNotice: string | null = null;

  async function resolveYouTubeInnerTubeStreams(
    videoId: string,
    forceRefresh = false,
  ): Promise<void> {
    if (
      !forceRefresh &&
      lastResolvedVideoId === videoId &&
      resolvedYouTubeMedia.length > 0
    ) {
      return;
    }
    if (resolvingVideoId === videoId) return;
    const apiKey = extractInnerTubeApiKey();
    if (!apiKey) return;

    resolvingVideoId = videoId;
    try {
      const clients = [
        {
          clientName: "ANDROID",
          clientVersion: "20.10.38",
          androidSdkVersion: 30,
        },
        {
          clientName: "IOS",
          clientVersion: "20.10.4",
          deviceMake: "Apple",
          deviceModel: "iPhone16,2",
          osName: "iPhone",
          osVersion: "18.3.2.22D82",
        },
      ];

      let collected: DetectedItem[] = [];
      let resolvedTitle = cleanPageTitle() || "YouTube Video";

      for (const clientCfg of clients) {
        const res = await fetch(
          `https://www.youtube.com/youtubei/v1/player?key=${encodeURIComponent(apiKey)}`,
          {
            method: "POST",
            credentials: "omit",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
              context: { client: clientCfg },
              videoId,
              contentCheckOk: true,
              racyCheckOk: true,
            }),
          },
        );
        if (!res.ok) continue;
        const json = (await res.json()) as {
          playabilityStatus?: { status?: string };
          videoDetails?: { title?: string };
          streamingData?: {
            formats?: Array<{
              url?: string;
              itag?: number;
              qualityLabel?: string;
              mimeType?: string;
              contentLength?: string;
            }>;
            adaptiveFormats?: Array<{
              url?: string;
              itag?: number;
              qualityLabel?: string;
              mimeType?: string;
              contentLength?: string;
            }>;
          };
        };
        if (
          json.videoDetails?.title &&
          !/^youtube$/i.test(json.videoDetails.title.trim())
        ) {
          resolvedTitle = json.videoDetails.title.trim();
        }
        const formats = json.streamingData?.formats ?? [];
        const adaptive = json.streamingData?.adaptiveFormats ?? [];
        const all = [
          ...formats.map((f) => ({ ...f, hasAudio: true })),
          ...adaptive.map((f) => ({ ...f, hasAudio: false })),
        ];

        const parsedItems: DetectedItem[] = [];
        for (const fmt of all) {
          if (!isHttpUrl(fmt.url)) continue;
          const itagKey = fmt.itag ? String(fmt.itag) : "";
          const profile = itagKey ? ITAG_META[itagKey] : undefined;
          const rawMime =
            fmt.mimeType?.split(";")[0]?.trim() ??
            profile?.mimeType ??
            "video/mp4";
          const isAudio = rawMime.startsWith("audio/");
          const ext =
            profile?.ext ??
            (rawMime.includes("webm") ? "webm" : isAudio ? "m4a" : "mp4");
          const quality = fmt.qualityLabel || profile?.quality;
          const hasAudio =
            isAudio || fmt.hasAudio || Boolean(profile?.hasAudio);
          const sizeBytes = fmt.contentLength
            ? Number(fmt.contentLength)
            : undefined;
          const suffix = quality
            ? hasAudio && !isAudio
              ? `${quality} · Audio`
              : quality
            : ext.toUpperCase();
          parsedItems.push({
            url: fmt.url,
            label: `${resolvedTitle} (${suffix})`,
            kind: isAudio ? "audio" : "video",
            ext,
            quality,
            sizeBytes:
              Number.isFinite(sizeBytes) && (sizeBytes ?? 0) > 0
                ? sizeBytes
                : undefined,
            mimeType: rawMime,
            filename: sanitizeFilename(
              `${resolvedTitle} [${quality ?? ext}]`,
              ext,
            ),
            hasAudio,
          });
        }
        if (parsedItems.length > 0) {
          collected = mergeStreams(collected, parsedItems);
          // Once we have at least one progressive format + adaptive formats, stop early
          if (formats.length > 0) break;
        }
      }

      if (extractYouTubeVideoId(location.href) !== videoId) {
        return;
      }

      if (collected.length > 0) {
        // Prioritize Video+Audio first, then higher resolution MP4/WebM, then M4A/WebM Audio
        collected.sort((a, b) => {
          const score = (item: DetectedItem) => {
            let s = 0;
            if (item.kind === "video") s += 2000;
            if (item.hasAudio && item.kind === "video") s += 1500;
            const m = item.quality?.match(/(\d{3,4})p/);
            if (m?.[1]) s += Number(m[1]);
            if (item.ext === "mp4") s += 50;
            return s;
          };
          return score(b) - score(a);
        });
        resolvedYouTubeMedia = collected.slice(0, 14);
        lastResolvedVideoId = videoId;
        void sendRuntimeMsg({
          type: "cache_tab_media",
          items: resolvedYouTubeMedia,
          pageUrl: location.href,
          pageTitle: resolvedTitle,
        });
        renderGrabberOverlay();
      }
    } catch {
      // Ignore transient network errors during navigation
    } finally {
      if (resolvingVideoId === videoId) {
        resolvingVideoId = null;
      }
    }
  }

  function findPrimaryVideoElement(): HTMLVideoElement | null {
    const videos = Array.from(document.querySelectorAll("video"));
    let best: HTMLVideoElement | null = null;
    let bestArea = 0;
    for (const vid of videos) {
      const rect = vid.getBoundingClientRect();
      if (rect.width < 220 || rect.height < 120) continue;
      if (rect.bottom < 0 || rect.top > window.innerHeight) continue;
      const area = rect.width * rect.height;
      if (area > bestArea) {
        bestArea = area;
        best = vid;
      }
    }
    return best;
  }

  function ensureGrabberShadow(): ShadowRoot | null {
    if (!document.body) return null;
    if (hostEl && document.body.contains(hostEl) && shadowRoot) {
      return shadowRoot;
    }
    hostEl = document.createElement("div");
    hostEl.id = "dropdock-media-grabber-root";
    hostEl.style.position = "fixed";
    hostEl.style.zIndex = "2147483647";
    hostEl.style.pointerEvents = "auto";
    hostEl.style.top = "16px";
    hostEl.style.right = "16px";
    hostEl.style.margin = "0";
    hostEl.style.padding = "0";

    shadowRoot = hostEl.attachShadow({ mode: "open" });
    const style = document.createElement("style");
    style.textContent = `
      :host { all: initial; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; }
      .wrap { position: relative; display: flex; flex-direction: column; align-items: flex-end; gap: 6px; user-select: none; }
      .pill-row { display: inline-flex; align-items: center; background: #141414; color: #FAFAFA; border: 1px solid rgba(255,255,255,0.16); border-radius: 8px; box-shadow: 0 8px 24px rgba(0,0,0,0.34); overflow: hidden; height: 32px; }
      .pill-btn { all: unset; display: inline-flex; align-items: center; gap: 7px; padding: 0 10px 0 9px; height: 100%; cursor: pointer; font-size: 12px; font-weight: 600; letter-spacing: -0.01em; color: #FAFAFA; }
      .pill-btn:hover { background: rgba(255,255,255,0.08); }
      .badge { display: inline-flex; align-items: center; justify-content: center; min-width: 18px; height: 18px; padding: 0 5px; border-radius: 4px; background: #3B6B91; color: #FFFFFF; font-size: 10.5px; font-weight: 700; font-variant-numeric: tabular-nums; }
      .close-btn { all: unset; display: inline-flex; align-items: center; justify-content: center; width: 26px; height: 100%; border-left: 1px solid rgba(255,255,255,0.12); color: #A3A3A3; font-size: 14px; line-height: 1; cursor: pointer; }
      .close-btn:hover { color: #FFFFFF; background: rgba(255,255,255,0.08); }
      .menu { width: 312px; max-height: 290px; overflow-y: auto; background: #141414; color: #FAFAFA; border: 1px solid rgba(255,255,255,0.16); border-radius: 10px; box-shadow: 0 12px 32px rgba(0,0,0,0.45); padding: 6px; display: flex; flex-direction: column; gap: 4px; }
      .menu-head { display: flex; align-items: center; justify-content: space-between; padding: 5px 7px 6px; border-bottom: 1px solid rgba(255,255,255,0.1); }
      .menu-title { font-size: 11.5px; font-weight: 600; color: #E5E5E5; }
      .menu-sub { font-size: 10.5px; color: #A3A3A3; }
      .item-btn { all: unset; display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 7px 8px; border-radius: 6px; cursor: pointer; background: rgba(255,255,255,0.02); border: 1px solid transparent; }
      .item-btn:hover { background: rgba(255,255,255,0.08); border-color: rgba(255,255,255,0.12); }
      .item-info { min-width: 0; flex: 1; display: flex; flex-direction: column; gap: 2px; }
      .item-name { font-size: 11.5px; font-weight: 600; color: #FAFAFA; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .item-meta { font-size: 10.5px; color: #A3A3A3; display: flex; align-items: center; gap: 6px; font-variant-numeric: tabular-nums; }
      .item-dl { flex-shrink: 0; padding: 3px 8px; border-radius: 5px; background: #FAFAFA; color: #141414; font-size: 10.5px; font-weight: 700; }
      .empty-box { padding: 10px 8px; font-size: 11px; color: #A3A3A3; line-height: 1.45; display: flex; flex-direction: column; gap: 8px; }
      .retry-btn { all: unset; align-self: flex-start; padding: 4px 10px; border-radius: 5px; background: rgba(255,255,255,0.12); color: #FAFAFA; font-size: 11px; font-weight: 600; cursor: pointer; }
      .retry-btn:hover { background: rgba(255,255,255,0.2); }
      .notice { font-size: 10.5px; color: #6EE7B7; padding: 2px 7px; font-weight: 600; }
    `;
    const container = document.createElement("div");
    container.className = "wrap";
    shadowRoot.append(style, container);
    document.body.appendChild(hostEl);
    return shadowRoot;
  }

  function removeGrabberUi(): void {
    if (hostEl?.parentNode) {
      hostEl.parentNode.removeChild(hostEl);
    }
    hostEl = null;
    shadowRoot = null;
    menuOpen = false;
  }

  function getCombinedStreams(): DetectedItem[] {
    if (location.hostname.includes("youtube.com")) {
      const domStreams = collectDomMediaLinks(false).filter(
        (i) => i.kind === "video" || i.kind === "audio",
      );
      return mergeStreams(
        resolvedYouTubeMedia,
        mergeStreams(capturedNetworkMedia, domStreams),
      );
    }
    const domStreams = collectDomMediaLinks(false).filter(
      (i) => i.kind === "video" || i.kind === "audio",
    );
    return mergeStreams(capturedNetworkMedia, domStreams);
  }

  function renderGrabberOverlay(): void {
    if (dismissedForUrl === location.href) {
      removeGrabberUi();
      return;
    }

    const activeVideo = findPrimaryVideoElement();
    const ytVideoId = extractYouTubeVideoId(location.href);
    const isYouTubeDomain = location.hostname.includes("youtube.com");

    // Never float over YouTube homepage / search thumbnail hover previews
    if (isYouTubeDomain && !ytVideoId) {
      removeGrabberUi();
      return;
    }

    const streams = getCombinedStreams();

    if (!activeVideo && (!ytVideoId || streams.length === 0)) {
      removeGrabberUi();
      return;
    }

    const root = ensureGrabberShadow();
    if (!root || !hostEl) return;

    if (activeVideo) {
      const rect = activeVideo.getBoundingClientRect();
      const top = Math.max(
        12,
        Math.min(window.innerHeight - 60, rect.top + 12),
      );
      const right = Math.max(12, window.innerWidth - rect.right + 12);
      hostEl.style.top = `${Math.round(top)}px`;
      hostEl.style.right = `${Math.round(right)}px`;
    } else {
      hostEl.style.top = "72px";
      hostEl.style.right = "20px";
    }

    const wrap = root.querySelector(".wrap");
    if (!wrap) return;
    wrap.replaceChildren();

    const pillRow = document.createElement("div");
    pillRow.className = "pill-row";

    const pillBtn = document.createElement("button");
    pillBtn.type = "button";
    pillBtn.className = "pill-btn";
    pillBtn.setAttribute("data-dropdock-trigger", "true");

    const iconSpan = document.createElement("span");
    iconSpan.innerHTML = `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" aria-hidden="true"><rect x="2" y="2" width="20" height="20" rx="5" fill="#3B6B91"/><path d="M12 6.5V14.5M12 14.5L8.5 11M12 14.5L15.5 11M7.5 17.5H16.5" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
    const labelSpan = document.createElement("span");
    labelSpan.textContent = sentNotice ? sentNotice : "Unduh Video";

    pillBtn.append(iconSpan, labelSpan);
    if (streams.length > 0 && !sentNotice) {
      const badge = document.createElement("span");
      badge.className = "badge";
      badge.textContent = String(streams.length);
      pillBtn.appendChild(badge);
    }

    pillBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      menuOpen = !menuOpen;
      if (menuOpen && streams.length === 0) {
        void refreshTabMediaFromBackground();
      }
      renderGrabberOverlay();
    });

    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "close-btn";
    closeBtn.title = "Tutup tombol DropDock";
    closeBtn.textContent = "×";
    closeBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      dismissedForUrl = location.href;
      menuOpen = false;
      renderGrabberOverlay();
    });

    pillRow.append(pillBtn, closeBtn);
    wrap.appendChild(pillRow);

    if (menuOpen) {
      const menu = document.createElement("div");
      menu.className = "menu";

      const head = document.createElement("div");
      head.className = "menu-head";
      const headTitle = document.createElement("span");
      headTitle.className = "menu-title";
      headTitle.textContent = "DropDock Media Grabber";
      const headSub = document.createElement("span");
      headSub.className = "menu-sub";
      headSub.textContent = `${streams.length} stream`;
      head.append(headTitle, headSub);
      menu.appendChild(head);

      if (sentNotice) {
        const noticeEl = document.createElement("div");
        noticeEl.className = "notice";
        noticeEl.textContent = sentNotice;
        menu.appendChild(noticeEl);
      }

      if (streams.length === 0) {
        const emptyBox = document.createElement("div");
        emptyBox.className = "empty-box";
        const msg = document.createElement("div");
        msg.textContent =
          "Stream video belum tertangkap. Putar video sejenak lalu muat ulang daftar stream.";
        const retryBtn = document.createElement("button");
        retryBtn.type = "button";
        retryBtn.className = "retry-btn";
        retryBtn.textContent = "Muat Ulang Stream";
        retryBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          void refreshTabMediaFromBackground();
        });
        emptyBox.append(msg, retryBtn);
        menu.appendChild(emptyBox);
      } else {
        for (const item of streams.slice(0, 10)) {
          const btn = document.createElement("button");
          btn.type = "button";
          btn.className = "item-btn";

          const info = document.createElement("div");
          info.className = "item-info";

          const name = document.createElement("span");
          name.className = "item-name";
          name.textContent = item.label || item.filename || "Media Stream";

          const meta = document.createElement("span");
          meta.className = "item-meta";
          const parts = [
            item.ext.toUpperCase(),
            item.quality ?? (item.kind === "audio" ? "Audio" : "Video"),
            item.kind === "video" && item.hasAudio === false
              ? "Video-only"
              : null,
            formatBytesCompact(item.sizeBytes) || null,
          ].filter(Boolean);
          meta.textContent = parts.join(" · ");

          info.append(name, meta);

          const dlPill = document.createElement("span");
          dlPill.className = "item-dl";
          dlPill.textContent = "Unduh";

          btn.append(info, dlPill);
          btn.addEventListener("click", (e) => {
            e.stopPropagation();
            dlPill.textContent = "...";
            void sendRuntimeMsg({
              type: "enqueue_url",
              url: item.url,
              filename:
                item.filename ??
                sanitizeFilename(cleanPageTitle() || item.label, item.ext),
              referer: location.href,
              mimeType: item.mimeType ?? null,
              fileSize: item.sizeBytes ?? null,
            }).then(() => {
              sentNotice = "Dikirim ke DropDock";
              menuOpen = false;
              renderGrabberOverlay();
              setTimeout(() => {
                sentNotice = null;
                renderGrabberOverlay();
              }, 2600);
            });
          });

          menu.appendChild(btn);
        }
      }

      wrap.appendChild(menu);
    }
  }

  async function refreshTabMediaFromBackground(): Promise<void> {
    const ytId = extractYouTubeVideoId(location.href);
    if (ytId) {
      void resolveYouTubeInnerTubeStreams(ytId, false);
    }
    const resp = await sendRuntimeMsg<{ items?: DetectedItem[] }>({
      type: "get_tab_media",
    });
    if (Array.isArray(resp?.items)) {
      capturedNetworkMedia = resp.items;
      renderGrabberOverlay();
    }
  }

  function handleNavigationCheck(): void {
    if (location.href !== lastKnownHref) {
      lastKnownHref = location.href;
      capturedNetworkMedia = [];
      resolvedYouTubeMedia = [];
      lastResolvedVideoId = null;
      resolvingVideoId = null;
      dismissedForUrl = null;
      menuOpen = false;
      sentNotice = null;
      void refreshTabMediaFromBackground();
    }
    const ytId = extractYouTubeVideoId(location.href);
    if (ytId && lastResolvedVideoId !== ytId && resolvingVideoId !== ytId) {
      void resolveYouTubeInnerTubeStreams(ytId, false);
    }
    renderGrabberOverlay();
  }

  runtime.onMessage?.addListener((message, _sender, sendResponse) => {
    if (message?.type === "collect_media") {
      const combined = mergeStreams(
        resolvedYouTubeMedia,
        mergeStreams(capturedNetworkMedia, collectDomMediaLinks(true)),
      );
      sendResponse({ items: combined.slice(0, 14), pageUrl: location.href });
      return true;
    }
    if (
      message?.type === "dropdock_media_updated" &&
      Array.isArray(message.items)
    ) {
      capturedNetworkMedia = message.items;
      renderGrabberOverlay();
      return undefined;
    }
    return undefined;
  });

  window.addEventListener("yt-navigate-finish", () => {
    handleNavigationCheck();
    setTimeout(() => void refreshTabMediaFromBackground(), 400);
  });
  window.addEventListener("popstate", handleNavigationCheck);
  window.addEventListener("scroll", () => renderGrabberOverlay(), {
    passive: true,
  });
  window.addEventListener("resize", () => renderGrabberOverlay(), {
    passive: true,
  });
  document.addEventListener("fullscreenchange", () => renderGrabberOverlay());

  let renderQueued = false;
  const scheduleRender = () => {
    if (renderQueued) return;
    renderQueued = true;
    requestAnimationFrame(() => {
      renderQueued = false;
      handleNavigationCheck();
    });
  };

  if (document.documentElement) {
    const observer = new MutationObserver(scheduleRender);
    observer.observe(document.documentElement, {
      childList: true,
      subtree: true,
    });
  }

  void refreshTabMediaFromBackground();
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", () => renderGrabberOverlay());
  } else {
    renderGrabberOverlay();
  }
})();
