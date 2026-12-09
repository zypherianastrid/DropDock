// Self-contained content script (zero ES module imports for classic MV3 content_scripts compatibility)
// Architecture modeled directly after Media Bridge (Direct, HLS, DASH, multi-frame & SPA detection)
(() => {
  type VideoFormatType = "direct" | "hls" | "m3u8" | "dash" | "unknown";

  interface MediaLevel {
    type: "stream" | "audio";
    label: string;
    uri: string;
    bitrate?: number;
    width?: number;
    height?: number;
    fps?: number;
    audioUri?: string;
  }

  interface DetectedItem {
    url: string;
    label: string;
    kind: "video" | "audio" | "archive" | "installer" | "link";
    ext: string;
    format?: VideoFormatType;
    pageUrl?: string;
    title?: string;
    thumbnail?: string;
    width?: number;
    height?: number;
    resolution?: string;
    duration?: number;
    quality?: string;
    sizeBytes?: number;
    mimeType?: string;
    filename?: string;
    hasAudio?: boolean;
    hasDrm?: boolean;
    unsupported?: boolean;
    isLive?: boolean;
    levels?: MediaLevel[];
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
          msg: {
            type?: string;
            items?: DetectedItem[];
            payload?: { url?: string };
          },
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

  const inIframe = window.self !== window.top;
  const DOM_SCAN_DEBOUNCE_MS = 1000;
  const MAX_SEEN_PATH_KEYS = 500;
  const MAX_MASTER_PLAYLISTS = 50;

  function isHttpUrl(raw: string | undefined | null): raw is string {
    if (!raw) return false;
    try {
      const parsed = new URL(raw);
      return parsed.protocol === "http:" || parsed.protocol === "https:";
    } catch {
      return false;
    }
  }

  function normalizeUrl(rawUrl: string): string {
    try {
      const u = new URL(rawUrl);
      u.hash = "";
      return u.href;
    } catch {
      const idx = rawUrl.indexOf("#");
      return idx >= 0 ? rawUrl.slice(0, idx) : rawUrl;
    }
  }

  function getPathKey(rawUrl: string): string {
    try {
      const u = new URL(rawUrl);
      return `${u.origin}${u.pathname}`;
    } catch {
      return rawUrl;
    }
  }

  function detectFormatFromUrl(rawUrl: string): VideoFormatType {
    if (rawUrl.startsWith("blob:") || rawUrl.startsWith("data:")) {
      return "direct";
    }
    let parsed: URL;
    try {
      parsed = new URL(rawUrl);
    } catch {
      return "unknown";
    }
    const lowerPath = parsed.pathname.toLowerCase();
    if (lowerPath.endsWith(".mpd")) return "dash";
    if (lowerPath.endsWith(".m3u8")) return "hls";
    const directExts = [
      ".mp4",
      ".webm",
      ".ogg",
      ".mov",
      ".avi",
      ".mkv",
      ".flv",
      ".wmv",
    ];
    if (directExts.some((ext) => lowerPath.endsWith(ext))) {
      return "direct";
    }
    if (/\/(video|stream|media|v|embed)\//i.test(parsed.pathname)) {
      return "direct";
    }
    return "unknown";
  }

  function isAudioOnlyUrl(rawUrl: string): boolean {
    const lower = rawUrl.toLowerCase();
    const patterns = [
      "/aud/",
      "/audio/",
      "/mp4a/",
      "/aac/",
      "/audio_track",
      "/sound/",
    ];
    if (patterns.some((p) => lower.includes(p))) return true;
    if (lower.includes("amplify_video")) {
      if (lower.includes("/aud/")) return true;
      if (lower.includes("/vid/") || lower.includes("/video/")) return false;
    }
    return false;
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
    const ogTitle = (
      document.querySelector(
        'meta[property="og:title"]',
      ) as HTMLMetaElement | null
    )?.content?.trim();
    if (ogTitle && !/^youtube$/i.test(ogTitle)) {
      return ogTitle;
    }
    const raw = (document.title || "")
      .replace(/\s*-\s*YouTube$/i, "")
      .replace(/^\(\d+\)\s*/, "")
      .trim();
    return raw && !/^youtube$/i.test(raw) ? raw : "";
  }

  function sanitizeFilename(title: string, ext: string): string {
    const safeExt = ext.toLowerCase().replace(/[^a-z0-9]/g, "") || "mp4";
    const base = title
      .replace(/\s*-\s*YouTube$/i, "")
      .replace(/^\(\d+\)\s*/, "")
      .replace(/[\\/:*?"<>|]+/g, " ")
      .replace(/\s+/g, " ")
      .trim()
      .replace(/^\.+|\.+$/g, "")
      .slice(0, 100)
      .trim();
    const chosen = base && !/^youtube$/i.test(base) ? base : "video";
    return chosen.toLowerCase().endsWith(`.${safeExt}`)
      ? chosen
      : `${chosen}.${safeExt}`;
  }

  function safeSendMessage<T = unknown>(message: unknown): Promise<T | null> {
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
        const maybe = runtime.sendMessage?.(message, (resp) => {
          if (runtime.lastError) {
            done(null);
            return;
          }
          done((resp as T) ?? null);
        });
        if (maybe && typeof maybe.then === "function") {
          maybe
            .then((resp) => done((resp as T) ?? null))
            .catch(() => done(null));
        }
      } catch {
        done(null);
      }
      setTimeout(() => done(null), 3000);
    });
  }

  /**
   * CORS-bypass text fetch routed through background Service Worker (Media Bridge FETCH_RESOURCE).
   */
  async function fetchTextViaBackground(url: string): Promise<string> {
    const resp = await safeSendMessage<{
      ok?: boolean;
      status?: number;
      statusText?: string;
      text?: string;
      error?: string;
    }>({
      type: "FETCH_RESOURCE",
      payload: {
        input: url,
        init: { method: "GET" },
      },
    });
    if (resp?.ok && typeof resp.text === "string") {
      return resp.text;
    }
    throw new Error(resp?.error || `HTTP ${resp?.status ?? 0}`);
  }

  function resolveAbsoluteUrl(baseUrl: string, relUrl: string): string {
    try {
      return new URL(relUrl.trim(), baseUrl).toString();
    } catch {
      return relUrl.trim();
    }
  }

  function parseHlsAttrs(raw: string): Record<string, string> {
    const attrs: Record<string, string> = {};
    const regex = /([A-Z0-9-]+)=("([^"]*)"|[^,\r\n]*)/gi;
    let m: RegExpExecArray | null = regex.exec(raw);
    while (m) {
      const k = m[1]?.toUpperCase();
      const v = m[3] !== undefined ? m[3] : (m[2] ?? "");
      if (k) attrs[k] = v.trim();
      m = regex.exec(raw);
    }
    return attrs;
  }

  function parseMasterHls(playlistText: string, baseUrl: string): MediaLevel[] {
    const lines = playlistText.split(/\r?\n/);
    const audioGroups = new Map<string, string>();
    const levels: MediaLevel[] = [];

    for (const rawLine of lines) {
      const line = rawLine.trim();
      if (line.startsWith("#EXT-X-MEDIA:")) {
        const attrs = parseHlsAttrs(line.slice("#EXT-X-MEDIA:".length));
        if (
          attrs.TYPE?.toUpperCase() === "AUDIO" &&
          attrs["GROUP-ID"] &&
          attrs.URI
        ) {
          if (!audioGroups.has(attrs["GROUP-ID"])) {
            audioGroups.set(
              attrs["GROUP-ID"],
              resolveAbsoluteUrl(baseUrl, attrs.URI),
            );
          }
        }
      }
    }

    for (let i = 0; i < lines.length; i += 1) {
      const line = lines[i]?.trim() ?? "";
      if (!line.startsWith("#EXT-X-STREAM-INF:")) continue;
      const attrs = parseHlsAttrs(line.slice("#EXT-X-STREAM-INF:".length));
      let nextUri = "";
      for (let j = i + 1; j < lines.length; j += 1) {
        const cand = lines[j]?.trim() ?? "";
        if (!cand) continue;
        if (!cand.startsWith("#")) {
          nextUri = cand;
          i = j;
          break;
        }
      }
      if (!nextUri) continue;

      const resM = attrs.RESOLUTION?.match(/^(\d+)x(\d+)$/i);
      const width = resM?.[1] ? Number(resM[1]) : undefined;
      const height = resM?.[2] ? Number(resM[2]) : undefined;
      const bitrate = attrs.BANDWIDTH ? Number(attrs.BANDWIDTH) : undefined;
      const fps = attrs["FRAME-RATE"] ? Number(attrs["FRAME-RATE"]) : undefined;
      const qualityName = height
        ? `${height}p${fps && fps >= 50 ? Math.round(fps) : ""}`
        : bitrate
          ? `${Math.round(bitrate / 1000)} kbps`
          : "Auto";

      levels.push({
        type: "stream",
        label: bitrate
          ? `${qualityName} (${Math.round(bitrate / 1000)} kbps)`
          : qualityName,
        uri: resolveAbsoluteUrl(baseUrl, nextUri),
        bitrate: Number.isFinite(bitrate) ? bitrate : undefined,
        width: Number.isFinite(width) ? width : undefined,
        height: Number.isFinite(height) ? height : undefined,
        fps: Number.isFinite(fps) ? fps : undefined,
        audioUri: attrs.AUDIO ? audioGroups.get(attrs.AUDIO) : undefined,
      });
    }

    levels.sort(
      (a, b) =>
        (b.height ?? 0) - (a.height ?? 0) ||
        (b.bitrate ?? 0) - (a.bitrate ?? 0),
    );
    return levels;
  }

  function hasDrmProtection(manifestText: string): boolean {
    const upper = manifestText.toUpperCase();
    return (
      upper.includes("METHOD=SAMPLE-AES") ||
      upper.includes("FAIRPLAY") ||
      upper.includes("WIDEVINE") ||
      upper.includes("PLAYREADY") ||
      upper.includes("<CONTENTPROTECTION")
    );
  }

  function extractThumbnail(videoEl?: HTMLVideoElement): string | undefined {
    if (videoEl?.poster) return videoEl.poster;
    if (videoEl) {
      try {
        if (videoEl.readyState >= 2) {
          const canvas = document.createElement("canvas");
          canvas.width = videoEl.videoWidth || 320;
          canvas.height = videoEl.videoHeight || 180;
          const ctx = canvas.getContext("2d");
          if (ctx) {
            ctx.drawImage(videoEl, 0, 0, canvas.width, canvas.height);
            return canvas.toDataURL("image/jpeg", 0.8);
          }
        }
      } catch {
        // Ignore tainted canvas CORS errors
      }
    }
    const selectors = [
      'meta[property="og:image"]',
      'meta[name="twitter:image"]',
      'link[rel="image_src"]',
    ];
    for (const sel of selectors) {
      const el = document.querySelector(sel);
      const val = el?.getAttribute("content") || el?.getAttribute("href");
      if (val) return val;
    }
    return undefined;
  }

  function resolutionLabel(height?: number): string | undefined {
    if (!height || !Number.isFinite(height) || height <= 0) return undefined;
    if (height >= 2160) return "4K";
    if (height >= 1440) return "1440p";
    if (height >= 1080) return "1080p";
    if (height >= 720) return "720p";
    if (height >= 480) return "480p";
    return `${height}p`;
  }

  function resolveDirectTitle(videoEl?: HTMLVideoElement): string {
    if (videoEl) {
      let container = videoEl.parentElement;
      let depth = 0;
      while (container && depth < 3) {
        const heading = container.querySelector("h1, h2, h3, h4");
        const txt = heading?.textContent?.trim();
        if (
          txt &&
          txt.length > 0 &&
          txt.length < 200 &&
          !/^youtube$/i.test(txt)
        ) {
          return txt;
        }
        container = container.parentElement;
        depth += 1;
      }
    }
    return cleanPageTitle() || document.title || "Video";
  }

  // Alt+Click bypass: notify background worker right before link triggers navigation/download
  document.addEventListener(
    "click",
    (event) => {
      if (!event.altKey) return;
      const target = event.target as Element | null;
      const anchor = target?.closest?.("a[href]") as HTMLAnchorElement | null;
      if (!anchor || !isHttpUrl(anchor.href)) return;
      void safeSendMessage({ type: "mark_alt_bypass", url: anchor.href });
    },
    true,
  );

  // --- Media Bridge Detection State & Handlers ---
  let detectedVideos: Record<string, DetectedItem> = {};
  let sentToPopup = new Set<string>();
  let lastUrl = location.href;

  function removeDetectedVideo(url: string): void {
    const norm = normalizeUrl(url);
    if (detectedVideos[norm]) {
      delete detectedVideos[norm];
      sentToPopup.delete(norm);
      void safeSendMessage({ type: "VIDEO_REMOVED", payload: { url: norm } });
      renderGrabberOverlay();
    }
  }

  function addDetectedVideo(video: DetectedItem): void {
    if (video.format === "unknown") return;
    if (!isHttpUrl(video.url)) return;
    const norm = normalizeUrl(video.url);
    const existing = detectedVideos[norm];

    void safeSendMessage({ type: "SET_ICON_BLUE" });

    if (existing) {
      let updated = false;
      if (!existing.title && video.title) {
        existing.title = video.title;
        updated = true;
      }
      if (!existing.thumbnail && video.thumbnail) {
        existing.thumbnail = video.thumbnail;
        updated = true;
      }
      if (!existing.resolution && video.resolution) {
        existing.resolution = video.resolution;
        updated = true;
      }
      if (!existing.duration && video.duration) {
        existing.duration = video.duration;
        updated = true;
      }
      if (
        (!existing.levels || existing.levels.length === 0) &&
        video.levels?.length
      ) {
        existing.levels = video.levels;
        updated = true;
      }
      if (updated) {
        void safeSendMessage({ type: "VIDEO_DETECTED", payload: existing });
        renderGrabberOverlay();
      }
      return;
    }

    detectedVideos[norm] = video;
    if (!sentToPopup.has(norm)) {
      sentToPopup.add(norm);
      void safeSendMessage({ type: "VIDEO_DETECTED", payload: video });
    }
    renderGrabberOverlay();
  }

  class DirectDetectionHandler {
    private capturedUrls = new Map<HTMLVideoElement, string>();
    private observer: MutationObserver | null = null;
    private scanTimer: ReturnType<typeof setTimeout> | null = null;
    private knownVideos = new WeakSet<HTMLVideoElement>();

    destroy(): void {
      this.observer?.disconnect();
      this.observer = null;
      if (this.scanTimer) {
        clearTimeout(this.scanTimer);
        this.scanTimer = null;
      }
      this.capturedUrls.clear();
      this.knownVideos = new WeakSet();
    }

    private isDirectVideoUrl(url: string): boolean {
      const fmt = detectFormatFromUrl(url);
      return fmt === "direct" && isHttpUrl(url);
    }

    handleNetworkRequest(url: string): void {
      if (!this.isDirectVideoUrl(url) || isAudioOnlyUrl(url)) return;
      const videos = Array.from(document.querySelectorAll("video"));
      let associated = false;
      for (const vid of videos) {
        this.knownVideos.add(vid);
        const existing = this.capturedUrls.get(vid);
        if (
          !existing ||
          existing.startsWith("blob:") ||
          existing.startsWith("data:")
        ) {
          this.capturedUrls.set(vid, url);
          this.emitDirect(url, vid);
          associated = true;
        }
      }
      if (!associated) {
        this.emitDirect(url, undefined);
      }
    }

    private emitDirect(url: string, videoEl?: HTMLVideoElement): void {
      if (!this.isDirectVideoUrl(url) || isAudioOnlyUrl(url)) return;
      const title = resolveDirectTitle(videoEl);
      let ext = "mp4";
      try {
        const last = new URL(url).pathname.split("/").pop() ?? "";
        const m = last.match(/\.([a-z0-9]{2,5})$/i);
        if (m?.[1]) ext = m[1].toLowerCase();
      } catch {
        // default mp4
      }
      const height = videoEl?.videoHeight || undefined;
      const width = videoEl?.videoWidth || undefined;
      const res = resolutionLabel(height);
      const item: DetectedItem = {
        url,
        label: res ? `${title} (${res})` : title,
        kind: "video",
        ext,
        format: "direct",
        pageUrl: location.href,
        title,
        thumbnail: extractThumbnail(videoEl),
        width,
        height,
        resolution: res,
        quality: res,
        duration:
          videoEl && Number.isFinite(videoEl.duration) && videoEl.duration > 0
            ? videoEl.duration
            : undefined,
        filename: sanitizeFilename(title, ext),
        hasAudio: true,
      };
      addDetectedVideo(item);
    }

    private getVideoElementHttpUrl(vid: HTMLVideoElement): string | null {
      const candidates = [
        vid.currentSrc,
        vid.src,
        ...Array.from(vid.querySelectorAll("source")).map(
          (s) => (s as HTMLSourceElement).src,
        ),
      ];
      for (const cand of candidates) {
        if (
          cand &&
          !cand.startsWith("blob:") &&
          !cand.startsWith("data:") &&
          isHttpUrl(cand)
        ) {
          return cand;
        }
      }
      return null;
    }

    scanDOMForVideos(): void {
      for (const vid of Array.from(document.querySelectorAll("video"))) {
        this.knownVideos.add(vid);
        const captured = this.capturedUrls.get(vid);
        if (captured) {
          this.emitDirect(captured, vid);
          continue;
        }
        const rawUrl = this.getVideoElementHttpUrl(vid);
        if (rawUrl) {
          this.emitDirect(rawUrl, vid);
        }
      }
    }

    setupDOMObserver(): void {
      if (!document.body) return;
      this.observer = new MutationObserver((mutations) => {
        let shouldScan = false;
        for (const mutation of mutations) {
          for (const node of Array.from(mutation.addedNodes)) {
            if (node.nodeType === Node.ELEMENT_NODE) {
              const el = node as Element;
              if (el.tagName === "VIDEO" || el.querySelector("video")) {
                shouldScan = true;
                break;
              }
            }
          }
          if (shouldScan) break;
        }
        if (shouldScan) {
          if (this.scanTimer) clearTimeout(this.scanTimer);
          this.scanTimer = setTimeout(() => {
            this.scanTimer = null;
            this.scanDOMForVideos();
          }, DOM_SCAN_DEBOUNCE_MS);
        }
      });
      this.observer.observe(document.body, { childList: true, subtree: true });
    }
  }

  class HlsDetectionHandler {
    private seenPathKeys = new Set<string>();
    private masterPlaylists = new Map<
      string,
      { variantUrls: Set<string>; variantKeys: Set<string> }
    >();

    destroy(): void {
      this.seenPathKeys.clear();
      this.masterPlaylists.clear();
    }

    async detect(url: string): Promise<void> {
      const lower = url.toLowerCase();
      if (!lower.includes(".m3u8")) return;
      const pathKey = getPathKey(url);
      if (this.seenPathKeys.has(pathKey)) return;
      if (this.seenPathKeys.size >= MAX_SEEN_PATH_KEYS) {
        const first = this.seenPathKeys.values().next().value;
        if (first) this.seenPathKeys.delete(first);
      }
      this.seenPathKeys.add(pathKey);

      try {
        const text = await fetchTextViaBackground(url);
        const norm = normalizeUrl(url);
        const hasDrm = hasDrmProtection(text);
        const unsupported = text.toUpperCase().includes("METHOD=SAMPLE-AES");
        const title = cleanPageTitle() || document.title || "HLS Video";
        const thumbnail = extractThumbnail();

        if (/#EXT-X-STREAM-INF:/i.test(text)) {
          const levels = parseMasterHls(text, url);
          const variantUrls = new Set<string>();
          const variantKeys = new Set<string>();
          for (const lvl of levels) {
            const vNorm = normalizeUrl(lvl.uri);
            variantUrls.add(vNorm);
            variantKeys.add(getPathKey(vNorm));
          }
          if (this.masterPlaylists.size >= MAX_MASTER_PLAYLISTS) {
            const firstKey = this.masterPlaylists.keys().next().value;
            if (firstKey) this.masterPlaylists.delete(firstKey);
          }
          this.masterPlaylists.set(norm, { variantUrls, variantKeys });
          for (const vUrl of variantUrls) {
            removeDetectedVideo(vUrl);
          }
          const topRes = levels[0]?.height ? `${levels[0].height}p` : undefined;
          addDetectedVideo({
            url,
            label: title,
            kind: "video",
            ext: "ts",
            format: "hls",
            pageUrl: location.href,
            title,
            thumbnail,
            resolution: topRes,
            quality: topRes,
            hasAudio: true,
            hasDrm,
            unsupported,
            isLive: false,
            levels,
            filename: sanitizeFilename(title, "ts"),
            mimeType: "application/vnd.apple.mpegurl",
          });
          return;
        }

        if (/#EXTINF:/i.test(text)) {
          for (const info of this.masterPlaylists.values()) {
            if (info.variantUrls.has(norm) || info.variantKeys.has(pathKey)) {
              removeDetectedVideo(norm);
              return;
            }
          }
          const isLive = !text.includes("#EXT-X-ENDLIST");
          addDetectedVideo({
            url,
            label: title,
            kind: "video",
            ext: "ts",
            format: "m3u8",
            pageUrl: location.href,
            title,
            thumbnail,
            hasAudio: true,
            hasDrm,
            unsupported,
            isLive,
            filename: sanitizeFilename(title, "ts"),
            mimeType: "application/vnd.apple.mpegurl",
          });
        }
      } catch {
        // Ignore transient playlist fetch failure
      }
    }
  }

  class DashDetectionHandler {
    private seenPathKeys = new Set<string>();

    destroy(): void {
      this.seenPathKeys.clear();
    }

    async detect(url: string): Promise<void> {
      if (!url.toLowerCase().includes(".mpd")) return;
      const pathKey = getPathKey(url);
      if (this.seenPathKeys.has(pathKey)) return;
      if (this.seenPathKeys.size >= MAX_SEEN_PATH_KEYS) {
        const first = this.seenPathKeys.values().next().value;
        if (first) this.seenPathKeys.delete(first);
      }
      this.seenPathKeys.add(pathKey);

      try {
        const mpdText = await fetchTextViaBackground(url);
        const drm = hasDrmProtection(mpdText);
        const isLive = /type\s*=\s*["']dynamic["']/i.test(mpdText);
        const title = cleanPageTitle() || document.title || "DASH Video";
        const levels: MediaLevel[] = [];
        const repRegex = /<Representation\b([^>]*)>/gi;
        let match: RegExpExecArray | null = repRegex.exec(mpdText);
        while (match) {
          const attrs = match[1] ?? "";
          const hM = attrs.match(/\bheight\s*=\s*["'](\d+)["']/i);
          const bM = attrs.match(/\bbandwidth\s*=\s*["'](\d+)["']/i);
          const mM = attrs.match(/\bmimeType\s*=\s*["']([^"']+)["']/i);
          if (!(mM?.[1] ?? "").startsWith("audio/") && (hM?.[1] || bM?.[1])) {
            const height = hM?.[1] ? Number(hM[1]) : undefined;
            const bitrate = bM?.[1] ? Number(bM[1]) : undefined;
            const q = height
              ? `${height}p`
              : bitrate
                ? `${Math.round(bitrate / 1000)} kbps`
                : "Stream";
            levels.push({
              type: "stream",
              label: bitrate ? `${q} (${Math.round(bitrate / 1000)} kbps)` : q,
              uri: url,
              height,
              bitrate,
            });
          }
          match = repRegex.exec(mpdText);
        }
        levels.sort(
          (a, b) =>
            (b.height ?? 0) - (a.height ?? 0) ||
            (b.bitrate ?? 0) - (a.bitrate ?? 0),
        );

        addDetectedVideo({
          url,
          label: title,
          kind: "video",
          ext: "mp4",
          format: "dash",
          pageUrl: location.href,
          title,
          thumbnail: extractThumbnail(),
          resolution: levels[0]?.height ? `${levels[0].height}p` : undefined,
          hasAudio: true,
          hasDrm: drm,
          unsupported: drm,
          isLive,
          levels,
          filename: sanitizeFilename(title, "mp4"),
          mimeType: "application/dash+xml",
        });
      } catch {
        // Ignore transient MPD fetch failure
      }
    }
  }

  class DetectionManager {
    readonly directHandler = new DirectDetectionHandler();
    private hlsHandler = new HlsDetectionHandler();
    private dashHandler = new DashDetectionHandler();

    handleNetworkRequest(url: string): void {
      const fmt = detectFormatFromUrl(url);
      if (fmt === "hls" || fmt === "m3u8") {
        void this.hlsHandler.detect(url);
      } else if (fmt === "dash") {
        void this.dashHandler.detect(url);
      } else if (fmt === "direct") {
        this.directHandler.handleNetworkRequest(url);
      }
    }

    init(): void {
      this.directHandler.setupDOMObserver();
      this.directHandler.scanDOMForVideos();
    }

    destroy(): void {
      this.directHandler.destroy();
      this.hlsHandler.destroy();
      this.dashHandler.destroy();
    }
  }

  let detectionManager = new DetectionManager();

  // --- Clean Shadow-DOM Floating Pill (renders when Media Bridge DetectionManager detects downloadable stream) ---
  let hostEl: HTMLDivElement | null = null;
  let shadowRoot: ShadowRoot | null = null;
  let menuOpen = false;
  let dismissedForUrl: string | null = null;
  let sentNotice: string | null = null;

  function findPrimaryVideoElement(): HTMLVideoElement | null {
    let best: HTMLVideoElement | null = null;
    let bestArea = 0;
    for (const vid of Array.from(document.querySelectorAll("video"))) {
      const rect = vid.getBoundingClientRect();
      if (rect.width < 260 || rect.height < 150) continue;
      if (rect.bottom < 0 || rect.top > window.innerHeight) continue;
      const area = rect.width * rect.height;
      if (area > bestArea) {
        bestArea = area;
        best = vid;
      }
    }
    return best;
  }

  function removeGrabberUi(): void {
    if (hostEl?.parentNode) {
      hostEl.parentNode.removeChild(hostEl);
    }
    hostEl = null;
    shadowRoot = null;
    menuOpen = false;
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
    shadowRoot = hostEl.attachShadow({ mode: "open" });

    const style = document.createElement("style");
    style.textContent = `
      :host { all: initial; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; }
      .wrap { position: relative; display: flex; flex-direction: column; align-items: flex-end; gap: 6px; user-select: none; }
      .pill-row { display: inline-flex; align-items: center; background: #141414; color: #FAFAFA; border: 1px solid rgba(255,255,255,0.16); border-radius: 8px; box-shadow: 0 8px 24px rgba(0,0,0,0.34); overflow: hidden; height: 32px; }
      .pill-btn { all: unset; display: inline-flex; align-items: center; gap: 7px; padding: 0 10px 0 9px; height: 100%; cursor: pointer; font-size: 12px; font-weight: 600; color: #FAFAFA; }
      .pill-btn:hover { background: rgba(255,255,255,0.08); }
      .badge { display: inline-flex; align-items: center; justify-content: center; min-width: 18px; height: 18px; padding: 0 5px; border-radius: 4px; background: #3B6B91; color: #FFFFFF; font-size: 10.5px; font-weight: 700; font-variant-numeric: tabular-nums; }
      .close-btn { all: unset; display: inline-flex; align-items: center; justify-content: center; width: 26px; height: 100%; border-left: 1px solid rgba(255,255,255,0.12); color: #A3A3A3; font-size: 14px; line-height: 1; cursor: pointer; }
      .close-btn:hover { color: #FFFFFF; background: rgba(255,255,255,0.08); }
      .menu { width: 328px; max-height: 310px; overflow-y: auto; background: #141414; color: #FAFAFA; border: 1px solid rgba(255,255,255,0.16); border-radius: 10px; box-shadow: 0 12px 32px rgba(0,0,0,0.45); padding: 6px; display: flex; flex-direction: column; gap: 6px; }
      .menu-head { display: flex; align-items: center; justify-content: space-between; padding: 5px 7px 6px; border-bottom: 1px solid rgba(255,255,255,0.1); }
      .menu-title { font-size: 11.5px; font-weight: 600; color: #E5E5E5; }
      .menu-sub { font-size: 10.5px; color: #A3A3A3; }
      .card { display: flex; flex-direction: column; gap: 6px; padding: 7px 8px; border-radius: 6px; background: rgba(255,255,255,0.03); border: 1px solid rgba(255,255,255,0.08); }
      .card-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
      .item-info { min-width: 0; flex: 1; display: flex; flex-direction: column; gap: 2px; }
      .item-name { font-size: 11.5px; font-weight: 600; color: #FAFAFA; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .item-meta { font-size: 10.5px; color: #A3A3A3; display: flex; align-items: center; gap: 6px; font-variant-numeric: tabular-nums; }
      .item-dl { all: unset; flex-shrink: 0; padding: 4px 10px; border-radius: 5px; background: #FAFAFA; color: #141414; font-size: 10.5px; font-weight: 700; cursor: pointer; }
      .item-dl:hover { opacity: 0.9; }
      .item-dl:disabled { opacity: 0.45; cursor: not-allowed; }
      .qual-select { width: 100%; background: #1F1F1F; color: #FAFAFA; border: 1px solid rgba(255,255,255,0.14); border-radius: 5px; padding: 4px 6px; font-size: 11px; outline: none; }
      .notice { font-size: 10.5px; color: #6EE7B7; padding: 2px 7px; font-weight: 600; }
    `;
    const wrap = document.createElement("div");
    wrap.className = "wrap";
    shadowRoot.append(style, wrap);
    document.body.appendChild(hostEl);
    return shadowRoot;
  }

  function renderGrabberOverlay(): void {
    if (dismissedForUrl === location.href) {
      removeGrabberUi();
      return;
    }

    const videos = Object.values(detectedVideos).filter((v) => !v.unsupported);
    const activeVideo = findPrimaryVideoElement();

    if (videos.length === 0 || !activeVideo) {
      removeGrabberUi();
      return;
    }

    const root = ensureGrabberShadow();
    if (!root || !hostEl) return;

    const rect = activeVideo.getBoundingClientRect();
    const top = Math.max(12, Math.min(window.innerHeight - 60, rect.top + 12));
    const right = Math.max(12, window.innerWidth - rect.right + 12);
    hostEl.style.top = `${Math.round(top)}px`;
    hostEl.style.right = `${Math.round(right)}px`;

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
    const badge = document.createElement("span");
    badge.className = "badge";
    badge.textContent = String(videos.length);
    pillBtn.append(iconSpan, labelSpan, badge);

    pillBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      menuOpen = !menuOpen;
      renderGrabberOverlay();
    });

    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "close-btn";
    closeBtn.title = "Tutup";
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
      headSub.textContent = `${videos.length} media`;
      head.append(headTitle, headSub);
      menu.appendChild(head);

      if (sentNotice) {
        const noticeEl = document.createElement("div");
        noticeEl.className = "notice";
        noticeEl.textContent = sentNotice;
        menu.appendChild(noticeEl);
      }

      for (const item of videos.slice(0, 10)) {
        const card = document.createElement("div");
        card.className = "card";

        const topRow = document.createElement("div");
        topRow.className = "card-top";

        const info = document.createElement("div");
        info.className = "item-info";

        const name = document.createElement("span");
        name.className = "item-name";
        name.textContent = item.title || item.label || "Video";

        const meta = document.createElement("span");
        meta.className = "item-meta";
        const fmtTag = (item.format ?? item.ext).toUpperCase();
        const parts = [
          fmtTag,
          item.resolution || item.quality || null,
          item.isLive ? "LIVE" : null,
          item.hasDrm ? "DRM" : null,
        ].filter(Boolean);
        meta.textContent = parts.join(" · ");

        info.append(name, meta);

        let selectedUrl = item.levels?.[0]?.uri || item.url;
        const dlBtn = document.createElement("button");
        dlBtn.type = "button";
        dlBtn.className = "item-dl";
        dlBtn.textContent = item.hasDrm ? "DRM" : "Unduh";
        dlBtn.disabled = Boolean(item.hasDrm || item.unsupported);
        dlBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          dlBtn.textContent = "...";
          void safeSendMessage({
            type: "enqueue_url",
            url: selectedUrl,
            filename:
              item.filename ??
              sanitizeFilename(item.title || item.label, item.ext),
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

        topRow.append(info, dlBtn);
        card.appendChild(topRow);

        if (item.levels && item.levels.length > 1) {
          const select = document.createElement("select");
          select.className = "qual-select";
          for (const lvl of item.levels) {
            const opt = document.createElement("option");
            opt.value = lvl.uri;
            opt.textContent = lvl.label;
            select.appendChild(opt);
          }
          select.addEventListener("change", () => {
            selectedUrl = select.value;
          });
          card.appendChild(select);
        }

        menu.appendChild(card);
      }
      wrap.appendChild(menu);
    }
  }

  function handleNavigation(): void {
    const currentUrl = location.href;
    if (currentUrl === lastUrl) return;
    lastUrl = currentUrl;
    detectionManager.destroy();
    detectedVideos = {};
    sentToPopup = new Set();
    dismissedForUrl = null;
    menuOpen = false;
    sentNotice = null;
    removeGrabberUi();
    void initDetection();
  }

  function initDetection(): void {
    if (!inIframe) {
      void safeSendMessage({ type: "SET_ICON_GRAY" });
    }
    detectionManager = new DetectionManager();
    detectionManager.init();
  }

  if (!inIframe) {
    window.addEventListener("popstate", handleNavigation);
    const origPushState = history.pushState.bind(history);
    const origReplaceState = history.replaceState.bind(history);
    history.pushState = (...args: Parameters<History["pushState"]>) => {
      origPushState(...args);
      handleNavigation();
    };
    history.replaceState = (...args: Parameters<History["replaceState"]>) => {
      origReplaceState(...args);
      handleNavigation();
    };
    window.addEventListener("scroll", () => renderGrabberOverlay(), {
      passive: true,
    });
    window.addEventListener("resize", () => renderGrabberOverlay(), {
      passive: true,
    });
    document.addEventListener("fullscreenchange", () => renderGrabberOverlay());
  }

  runtime.onMessage?.addListener((message, _sender, sendResponse) => {
    if (
      message?.type === "GET_DETECTED_VIDEOS" ||
      message?.type === "collect_media"
    ) {
      const list = Object.values(detectedVideos);
      sendResponse({ videos: list, items: list, pageUrl: location.href });
      return true;
    }
    if (message?.type === "NETWORK_URL_DETECTED") {
      const targetUrl = message.payload?.url;
      if (targetUrl) {
        detectionManager.handleNetworkRequest(targetUrl);
      }
      return false;
    }
    return false;
  });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", () => initDetection());
  } else {
    initDetection();
  }
})();
