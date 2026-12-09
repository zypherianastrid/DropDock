export const NATIVE_HOST_NAME = "com.dropdock.host";
export const STORAGE_KEY_STATE = "dropdock_extension_state_v1";

interface NativePingRequest {
  type: "ping";
  browser?: string | null;
  extensionVersion?: string | null;
}

export interface NativeEnqueueRequest {
  type: "enqueue_browser_download";
  url: string;
  filename: string | null;
  referer: string | null;
  cookies: string | null;
  userAgent: string | null;
  mimeType: string | null;
  fileSize: number | null;
  force: boolean;
  source: string;
}

export type NativeRequest = NativePingRequest | NativeEnqueueRequest;

export interface NativePingResponse {
  ok: boolean;
  action: "pong";
  version: string;
  interceptBrowserDownloads: boolean;
  minimumInterceptSizeKb: number;
}

export interface NativeEnqueueResponse {
  ok: boolean;
  action: "enqueue";
  accepted: boolean;
  downloadId?: string | null;
  reason?: string | null;
  error?: string | null;
}

export type NativeResponse = NativePingResponse | NativeEnqueueResponse;

export interface ExtensionState {
  enabled: boolean;
  interceptedCount: number;
  hostConnected: boolean;
  hostVersion: string | null;
  interceptBrowserDownloads: boolean;
  minimumInterceptSizeKb: number;
  excludedDomains: string[];
  lastCheckedAt: number;
}

export const DEFAULT_EXTENSION_STATE: ExtensionState = {
  enabled: true,
  interceptedCount: 0,
  hostConnected: false,
  hostVersion: null,
  interceptBrowserDownloads: true,
  minimumInterceptSizeKb: 1024,
  excludedDomains: [],
  lastCheckedAt: 0,
};

export type MediaBridgeFormat = "direct" | "hls" | "m3u8" | "dash" | "unknown";

export interface MediaBridgeLevel {
  type: "stream" | "audio";
  label: string;
  uri: string;
  bitrate?: number;
  width?: number;
  height?: number;
  fps?: number;
  audioUri?: string;
}

export interface DetectedMediaItem {
  url: string;
  label: string;
  kind: "video" | "audio" | "archive" | "installer" | "link";
  ext: string;
  format?: MediaBridgeFormat;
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
  levels?: MediaBridgeLevel[];
}

export type PopupMessage =
  | { type: "get_status" }
  | { type: "ping_host" }
  | { type: "set_enabled"; enabled: boolean }
  | { type: "toggle_exclude_domain"; domain: string }
  | { type: "mark_alt_bypass"; url: string }
  | { type: "get_tab_media"; tabId?: number }
  | {
      type: "cache_tab_media";
      tabId?: number;
      items: DetectedMediaItem[];
      pageUrl?: string | null;
      pageTitle?: string | null;
    }
  | { type: "GET_DETECTED_VIDEOS" }
  | { type: "NETWORK_URL_DETECTED"; payload?: { url?: string } }
  | { type: "VIDEO_DETECTED"; payload: DetectedMediaItem }
  | { type: "VIDEO_REMOVED"; payload?: { url?: string } }
  | { type: "SET_ICON_BLUE" }
  | { type: "SET_ICON_GRAY" }
  | {
      type: "FETCH_RESOURCE";
      payload: {
        input: string;
        init?: {
          method?: string;
          headers?: Record<string, string>;
        };
      };
    }
  | {
      type: "enqueue_url";
      url: string;
      filename?: string | null;
      referer?: string | null;
      mimeType?: string | null;
      fileSize?: number | null;
    };

export interface TabMediaResponse {
  items: DetectedMediaItem[];
  pageUrl?: string;
  pageTitle?: string;
}

const DOWNLOADABLE_EXT_KINDS = new Map<string, DetectedMediaItem["kind"]>([
  ["mp4", "video"],
  ["webm", "video"],
  ["mkv", "video"],
  ["mov", "video"],
  ["avi", "video"],
  ["m4v", "video"],
  ["m3u8", "video"],
  ["mpd", "video"],
  ["ts", "video"],
  ["mp3", "audio"],
  ["flac", "audio"],
  ["wav", "audio"],
  ["aac", "audio"],
  ["ogg", "audio"],
  ["m4a", "audio"],
  ["opus", "audio"],
  ["zip", "archive"],
  ["7z", "archive"],
  ["rar", "archive"],
  ["tar", "archive"],
  ["gz", "archive"],
  ["xz", "archive"],
  ["zst", "archive"],
  ["exe", "installer"],
  ["msi", "installer"],
  ["msix", "installer"],
  ["iso", "installer"],
  ["dmg", "installer"],
  ["apk", "installer"],
  ["pdf", "link"],
]);

export function normalizeDomain(
  input: string | null | undefined,
): string | null {
  if (!input) return null;
  const trimmed = input.trim();
  if (!trimmed) return null;
  let host = trimmed;
  try {
    if (trimmed.includes("://")) {
      const parsed = new URL(trimmed);
      if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
        return null;
      }
      host = parsed.hostname;
    } else {
      host = trimmed.split("/")[0] ?? "";
    }
  } catch {
    return null;
  }
  const clean = host
    .trim()
    .toLowerCase()
    .replace(/^www\./, "");
  return clean.length > 0 ? clean : null;
}

export function isDomainExcluded(
  url: string,
  referer: string | null | undefined,
  excludedDomains: string[] | undefined,
): boolean {
  if (!excludedDomains || excludedDomains.length === 0) return false;
  const normalizedList = excludedDomains
    .map((d) => normalizeDomain(d))
    .filter((d): d is string => d !== null);
  if (normalizedList.length === 0) return false;

  const hosts = [normalizeDomain(url), normalizeDomain(referer)].filter(
    (h): h is string => h !== null,
  );
  return hosts.some((host) =>
    normalizedList.some(
      (excluded) => host === excluded || host.endsWith(`.${excluded}`),
    ),
  );
}

export function filterDownloadableMediaLinks(
  rawItems: Array<{ url: string; label?: string; kind?: string }>,
): DetectedMediaItem[] {
  const seen = new Set<string>();
  const results: DetectedMediaItem[] = [];

  for (const raw of rawItems) {
    if (!isHttpDownloadUrl(raw.url)) continue;
    let parsed: URL;
    try {
      parsed = new URL(raw.url);
    } catch {
      continue;
    }
    const canonical = parsed.toString();
    if (seen.has(canonical)) continue;

    const pathLast = parsed.pathname.split("/").filter(Boolean).pop() ?? "";
    const dotIdx = pathLast.lastIndexOf(".");
    const ext =
      dotIdx >= 0 && dotIdx < pathLast.length - 1
        ? pathLast.slice(dotIdx + 1).toLowerCase()
        : "";
    const extKind = DOWNLOADABLE_EXT_KINDS.get(ext);

    const isExplicitMedia = raw.kind === "video" || raw.kind === "audio";
    if (!isExplicitMedia && !extKind) continue;

    const kind: DetectedMediaItem["kind"] =
      extKind ?? (raw.kind === "audio" ? "audio" : "video");
    const fallbackName = pathLast || parsed.hostname;
    const label = raw.label?.trim() || decodeURIComponent(fallbackName);

    seen.add(canonical);
    results.push({
      url: canonical,
      label,
      kind,
      ext: ext || (kind === "video" ? "video" : "audio"),
    });
    if (results.length >= 12) break;
  }

  return results;
}

export function isHttpDownloadUrl(
  rawUrl: string | undefined | null,
): rawUrl is string {
  if (!rawUrl) return false;
  try {
    const parsed = new URL(rawUrl);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export function shouldFailOpenBySize(
  fileSizeBytes: number | null | undefined,
  minimumSizeKb: number,
  force: boolean,
): boolean {
  if (force) return false;
  if (
    typeof fileSizeBytes !== "number" ||
    !Number.isFinite(fileSizeBytes) ||
    fileSizeBytes <= 0
  ) {
    return false;
  }
  const thresholdBytes = Math.max(0, minimumSizeKb) * 1024;
  return fileSizeBytes < thresholdBytes;
}

interface ItagProfile {
  quality: string;
  ext: string;
  kind: "video" | "audio";
  mimeType: string;
  hasAudio: boolean;
}

const YOUTUBE_ITAG_PROFILES: Record<string, ItagProfile> = {
  "18": {
    quality: "360p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: true,
  },
  "22": {
    quality: "720p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: true,
  },
  "37": {
    quality: "1080p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: true,
  },
  "59": {
    quality: "480p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: true,
  },
  "78": {
    quality: "480p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: true,
  },
  "133": {
    quality: "240p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "134": {
    quality: "360p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "135": {
    quality: "480p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "136": {
    quality: "720p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "137": {
    quality: "1080p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "138": {
    quality: "2160p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "160": {
    quality: "144p",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "298": {
    quality: "720p60",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "299": {
    quality: "1080p60",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "242": {
    quality: "240p",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "243": {
    quality: "360p",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "244": {
    quality: "480p",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "247": {
    quality: "720p",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "248": {
    quality: "1080p",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "271": {
    quality: "1440p",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "278": {
    quality: "144p",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "302": {
    quality: "720p60",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "303": {
    quality: "1080p60",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "308": {
    quality: "1440p60",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "313": {
    quality: "2160p",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "315": {
    quality: "2160p60",
    ext: "webm",
    kind: "video",
    mimeType: "video/webm",
    hasAudio: false,
  },
  "394": {
    quality: "144p AV1",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "395": {
    quality: "240p AV1",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "396": {
    quality: "360p AV1",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "397": {
    quality: "480p AV1",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "398": {
    quality: "720p60 AV1",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "399": {
    quality: "1080p60 AV1",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "400": {
    quality: "1440p60 AV1",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "401": {
    quality: "2160p60 AV1",
    ext: "mp4",
    kind: "video",
    mimeType: "video/mp4",
    hasAudio: false,
  },
  "139": {
    quality: "48kbps",
    ext: "m4a",
    kind: "audio",
    mimeType: "audio/mp4",
    hasAudio: true,
  },
  "140": {
    quality: "128kbps",
    ext: "m4a",
    kind: "audio",
    mimeType: "audio/mp4",
    hasAudio: true,
  },
  "141": {
    quality: "256kbps",
    ext: "m4a",
    kind: "audio",
    mimeType: "audio/mp4",
    hasAudio: true,
  },
  "249": {
    quality: "50kbps Opus",
    ext: "webm",
    kind: "audio",
    mimeType: "audio/webm",
    hasAudio: true,
  },
  "250": {
    quality: "70kbps Opus",
    ext: "webm",
    kind: "audio",
    mimeType: "audio/webm",
    hasAudio: true,
  },
  "251": {
    quality: "160kbps Opus",
    ext: "webm",
    kind: "audio",
    mimeType: "audio/webm",
    hasAudio: true,
  },
};

const ALWAYS_STRIP_CHUNK_PARAMS = new Set(["range", "rn", "rbuf"]);
const OPTIONAL_CHUNK_PARAMS = new Set(["ump", "srfvp", "alr", "rqh"]);

export function extractCleanYouTubeTitle(
  rawTitle: string | null | undefined,
): string {
  const cleaned = (rawTitle ?? "")
    .replace(/\s*-\s*YouTube$/i, "")
    .replace(/^\(\d+\)\s*/, "")
    .trim();
  if (!cleaned || /^youtube$/i.test(cleaned)) {
    return "";
  }
  return cleaned;
}

export function parseYouTubeVideoId(
  rawUrl: string | null | undefined,
): string | null {
  if (!rawUrl) return null;
  try {
    const parsed = new URL(rawUrl);
    const host = parsed.hostname.toLowerCase();
    if (host === "youtu.be" || host === "www.youtu.be") {
      const seg = parsed.pathname.split("/").filter(Boolean)[0];
      return seg && /^[a-zA-Z0-9_-]{6,20}$/.test(seg) ? seg : null;
    }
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
      (parts[0] === "shorts" || parts[0] === "live" || parts[0] === "embed") &&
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

export function sanitizeDownloadFilename(
  rawTitle: string | null | undefined,
  ext: string,
): string {
  const safeExt =
    ext
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]/g, "") || "mp4";
  const cleanedBase = (rawTitle ?? "")
    .replace(/\s*-\s*YouTube$/i, "")
    .replace(/^\(\d+\)\s*/, "")
    .replace(/[\\/:*?"<>|]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/^\.+|\.+$/g, "")
    .slice(0, 110)
    .trim();
  const base =
    cleanedBase && !/^youtube$/i.test(cleanedBase) ? cleanedBase : "video";
  if (base.toLowerCase().endsWith(`.${safeExt}`)) {
    return base;
  }
  return `${base}.${safeExt}`;
}

function extensionFromMimeType(
  mimeType: string | null | undefined,
): { ext: string; kind: "video" | "audio" } | null {
  if (!mimeType) return null;
  const lower = mimeType.split(";")[0]?.trim().toLowerCase() ?? "";
  if (lower === "video/mp4") return { ext: "mp4", kind: "video" };
  if (lower === "video/webm") return { ext: "webm", kind: "video" };
  if (lower === "video/x-matroska") return { ext: "mkv", kind: "video" };
  if (lower === "audio/mp4" || lower === "audio/aac")
    return { ext: "m4a", kind: "audio" };
  if (lower === "audio/mpeg") return { ext: "mp3", kind: "audio" };
  if (lower === "audio/webm" || lower === "audio/opus")
    return { ext: "webm", kind: "audio" };
  if (lower === "audio/ogg") return { ext: "ogg", kind: "audio" };
  if (
    lower === "application/vnd.apple.mpegurl" ||
    lower === "application/x-mpegurl"
  ) {
    return { ext: "m3u8", kind: "video" };
  }
  if (lower === "application/dash+xml") return { ext: "mpd", kind: "video" };
  if (lower.startsWith("video/")) return { ext: "mp4", kind: "video" };
  if (lower.startsWith("audio/")) return { ext: "m4a", kind: "audio" };
  return null;
}

export function parseGoogleVideoStream(
  rawUrl: string,
  options?: {
    pageTitle?: string | null;
    headerContentLength?: number | null;
    headerMimeType?: string | null;
  },
): DetectedMediaItem | null {
  let parsed: URL;
  try {
    parsed = new URL(rawUrl);
  } catch {
    return null;
  }
  if (
    (parsed.protocol !== "http:" && parsed.protocol !== "https:") ||
    !parsed.hostname.toLowerCase().endsWith("googlevideo.com") ||
    !parsed.pathname.includes("/videoplayback")
  ) {
    return null;
  }

  // Chrome's WEB MSE/SABR player requests (c=WEB with ump=1 or pot=) return HTTP 403 to external GET;
  // direct playable streams are resolved via InnerTube ANDROID/IOS endpoints instead.
  const clientParam = (parsed.searchParams.get("c") ?? "").toUpperCase();
  if (
    clientParam === "WEB" &&
    (parsed.searchParams.get("ump") === "1" || parsed.searchParams.has("pot"))
  ) {
    return null;
  }

  const signedParams = new Set(
    (parsed.searchParams.get("sparams") ?? "")
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean),
  );
  for (const param of ALWAYS_STRIP_CHUNK_PARAMS) {
    parsed.searchParams.delete(param);
  }
  for (const param of OPTIONAL_CHUNK_PARAMS) {
    if (!signedParams.has(param)) {
      parsed.searchParams.delete(param);
    }
  }
  const cleanUrl = parsed.toString();

  const itag = parsed.searchParams.get("itag") ?? "";
  const profile = itag ? YOUTUBE_ITAG_PROFILES[itag] : undefined;
  const queryMime = parsed.searchParams.get("mime");
  const mimeGuess =
    extensionFromMimeType(queryMime) ??
    extensionFromMimeType(options?.headerMimeType);

  const kind: DetectedMediaItem["kind"] =
    profile?.kind ?? mimeGuess?.kind ?? "video";
  const ext = profile?.ext ?? mimeGuess?.ext ?? "mp4";
  const quality = profile?.quality;
  const hasAudio = profile?.hasAudio ?? kind === "audio";
  const mimeType =
    profile?.mimeType ??
    queryMime ??
    options?.headerMimeType ??
    (kind === "audio" ? "audio/mp4" : "video/mp4");

  const clenRaw = Number(parsed.searchParams.get("clen"));
  const sizeBytes =
    Number.isFinite(clenRaw) && clenRaw > 0
      ? clenRaw
      : typeof options?.headerContentLength === "number" &&
          Number.isFinite(options.headerContentLength) &&
          options.headerContentLength > 0
        ? options.headerContentLength
        : undefined;

  const baseTitle = extractCleanYouTubeTitle(options?.pageTitle);
  const suffix = quality
    ? hasAudio && kind === "video"
      ? `${quality} · Audio`
      : quality
    : ext.toUpperCase();
  const label = baseTitle
    ? `${baseTitle} (${suffix})`
    : `YouTube Stream (${suffix})`;
  const filename = sanitizeDownloadFilename(
    baseTitle
      ? `${baseTitle} [${quality ?? itag ?? ext}]`
      : `youtube_${itag || "stream"}`,
    ext,
  );

  return {
    url: cleanUrl,
    label,
    kind,
    ext,
    quality,
    sizeBytes,
    mimeType,
    filename,
    hasAudio,
  };
}

export function detectMediaStreamFromUrl(
  rawUrl: string,
  options?: {
    pageTitle?: string | null;
    headerContentLength?: number | null;
    headerMimeType?: string | null;
  },
): DetectedMediaItem | null {
  const yt = parseGoogleVideoStream(rawUrl, options);
  if (yt) return yt;

  if (!isHttpDownloadUrl(rawUrl)) return null;
  let parsed: URL;
  try {
    parsed = new URL(rawUrl);
  } catch {
    return null;
  }

  const pathLast = parsed.pathname.split("/").filter(Boolean).pop() ?? "";
  const dotIdx = pathLast.lastIndexOf(".");
  const pathExt =
    dotIdx >= 0 && dotIdx < pathLast.length - 1
      ? pathLast.slice(dotIdx + 1).toLowerCase()
      : "";
  const pathKind = DOWNLOADABLE_EXT_KINDS.get(pathExt);
  const mimeGuess = extensionFromMimeType(options?.headerMimeType);

  const isMediaByExt = pathKind === "video" || pathKind === "audio";
  const isMediaByMime = mimeGuess !== null;
  if (!isMediaByExt && !isMediaByMime) {
    return null;
  }

  const kind: DetectedMediaItem["kind"] =
    pathKind === "video" || pathKind === "audio"
      ? pathKind
      : (mimeGuess?.kind ?? "video");
  const ext = (isMediaByExt ? pathExt : mimeGuess?.ext) || "mp4";

  // Skip tiny initialization/thumbnail segments (< 150 KB) unless HLS/DASH playlist
  const sizeBytes =
    typeof options?.headerContentLength === "number" &&
    Number.isFinite(options.headerContentLength) &&
    options.headerContentLength > 0
      ? options.headerContentLength
      : undefined;
  if (
    ext !== "m3u8" &&
    ext !== "mpd" &&
    sizeBytes !== undefined &&
    sizeBytes < 150 * 1024
  ) {
    return null;
  }

  const cleanTitle = (options?.pageTitle ?? "").trim();
  const decodedFile = pathLast
    ? decodeURIComponent(pathLast)
    : cleanTitle || parsed.hostname;
  const filename = sanitizeDownloadFilename(cleanTitle || decodedFile, ext);

  return {
    url: parsed.toString(),
    label: cleanTitle ? `${cleanTitle} (${ext.toUpperCase()})` : decodedFile,
    kind,
    ext,
    sizeBytes,
    mimeType: options?.headerMimeType ?? undefined,
    filename,
    hasAudio: true,
  };
}

function qualityScore(item: DetectedMediaItem): number {
  let score = 0;
  if (item.kind === "video") score += 1000;
  if (item.hasAudio) score += 500;
  const resMatch = item.quality?.match(/(\d{3,4})p/);
  if (resMatch?.[1]) {
    score += Number(resMatch[1]);
  }
  if (item.ext === "mp4") score += 20;
  return score;
}

function mediaStreamDedupKey(item: DetectedMediaItem): string {
  try {
    const parsed = new URL(item.url);
    if (
      parsed.hostname.toLowerCase().endsWith("googlevideo.com") &&
      parsed.pathname.includes("/videoplayback")
    ) {
      const itag = parsed.searchParams.get("itag") ?? "";
      const id = parsed.searchParams.get("id") ?? "";
      return `yt:${id}:${itag || parsed.pathname}`;
    }
    return parsed.toString();
  } catch {
    return item.url;
  }
}

export function mergeMediaCandidates(
  existing: DetectedMediaItem[],
  incoming: DetectedMediaItem[],
  limit = 16,
): DetectedMediaItem[] {
  const byKey = new Map<string, DetectedMediaItem>();
  for (const item of [...existing, ...incoming]) {
    if (!item?.url || !isHttpDownloadUrl(item.url)) continue;
    const key = mediaStreamDedupKey(item);
    const prev = byKey.get(key);
    if (!prev) {
      byKey.set(key, item);
      continue;
    }
    // Prefer entry with fuller metadata (URL refreshed / known size)
    byKey.set(key, {
      ...prev,
      ...item,
      sizeBytes: item.sizeBytes ?? prev.sizeBytes,
      quality: item.quality ?? prev.quality,
      filename: item.filename ?? prev.filename,
      mimeType: item.mimeType ?? prev.mimeType,
    });
  }

  return Array.from(byKey.values())
    .sort((a, b) => qualityScore(b) - qualityScore(a))
    .slice(0, limit);
}

/**
 * Media Bridge URL normalization (removes hash fragment cleanly).
 */
export function normalizeMediaBridgeUrl(url: string): string {
  try {
    const parsed = new URL(url);
    parsed.hash = "";
    return parsed.href;
  } catch {
    const idx = url.indexOf("#");
    return idx >= 0 ? url.slice(0, idx) : url;
  }
}

/**
 * Media Bridge format detection from URL path/pattern.
 */
export function detectVideoFormatFromUrl(url: string): MediaBridgeFormat {
  if (url.startsWith("blob:") || url.startsWith("data:")) {
    return "direct";
  }
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return "unknown";
  }
  const pathnameLower = parsed.pathname.toLowerCase();
  if (pathnameLower.endsWith(".mpd")) {
    return "dash";
  }
  if (pathnameLower.endsWith(".m3u8")) {
    return "hls";
  }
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
  if (directExts.some((ext) => pathnameLower.endsWith(ext))) {
    return "direct";
  }
  if (/\/(video|stream|media|v|embed)\//i.test(parsed.pathname)) {
    return "direct";
  }
  return "unknown";
}

export function isAudioOnlyMediaUrl(url: string): boolean {
  const lower = url.toLowerCase();
  const audioPatterns = [
    "/aud/",
    "/audio/",
    "/mp4a/",
    "/aac/",
    "/audio_track",
    "/sound/",
  ];
  if (audioPatterns.some((p) => lower.includes(p))) {
    return true;
  }
  if (lower.includes("amplify_video")) {
    if (lower.includes("/aud/")) return true;
    if (lower.includes("/vid/") || lower.includes("/video/")) return false;
  }
  return false;
}

export function isHlsMasterPlaylist(playlistText: string): boolean {
  return (
    /#EXT-X-STREAM-INF:/i.test(playlistText) ||
    /#EXT-X-MEDIA:[^\r\n]*TYPE=AUDIO/i.test(playlistText)
  );
}

export function isHlsMediaPlaylist(playlistText: string): boolean {
  return /#EXTINF:/i.test(playlistText);
}

export function hasHlsOrDashDrm(manifestText: string): boolean {
  const upper = manifestText.toUpperCase();
  return (
    upper.includes("METHOD=SAMPLE-AES") ||
    upper.includes("FAIRPLAY") ||
    upper.includes("COM.APPLE.FPS") ||
    upper.includes("WIDEVINE") ||
    upper.includes("PLAYREADY") ||
    upper.includes("<CONTENTPROTECTION") ||
    upper.includes("EDEF8BA9-79D6-4ACE-A3C8-27DCD51D21ED") ||
    upper.includes("9A04F079-9840-4286-AB92-E65BE0885F95")
  );
}

export function canDecryptHlsPlaylist(playlistText: string): boolean {
  const upper = playlistText.toUpperCase();
  if (upper.includes("METHOD=SAMPLE-AES") || upper.includes("FAIRPLAY")) {
    return false;
  }
  return true;
}

function parseHlsAttrList(raw: string): Record<string, string> {
  const attrs: Record<string, string> = {};
  const regex = /([A-Z0-9-]+)=("([^"]*)"|[^,\r\n]*)/gi;
  let match: RegExpExecArray | null = regex.exec(raw);
  while (match) {
    const key = match[1]?.toUpperCase();
    const val = match[3] !== undefined ? match[3] : (match[2] ?? "");
    if (key) attrs[key] = val.trim();
    match = regex.exec(raw);
  }
  return attrs;
}

export function resolveAbsoluteManifestUrl(
  baseUrl: string,
  relUrl: string,
): string {
  try {
    return new URL(relUrl.trim(), baseUrl).toString();
  } catch {
    return relUrl.trim();
  }
}

export function parseHlsMasterLevels(
  playlistText: string,
  baseUrl: string,
): MediaBridgeLevel[] {
  const lines = playlistText.split(/\r?\n/);
  const audioGroups = new Map<string, string>();
  const streamLevels: MediaBridgeLevel[] = [];

  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (line.startsWith("#EXT-X-MEDIA:")) {
      const attrs = parseHlsAttrList(line.slice("#EXT-X-MEDIA:".length));
      if (
        attrs.TYPE?.toUpperCase() === "AUDIO" &&
        attrs["GROUP-ID"] &&
        attrs.URI
      ) {
        if (!audioGroups.has(attrs["GROUP-ID"])) {
          audioGroups.set(
            attrs["GROUP-ID"],
            resolveAbsoluteManifestUrl(baseUrl, attrs.URI),
          );
        }
      }
    }
  }

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i]?.trim() ?? "";
    if (!line.startsWith("#EXT-X-STREAM-INF:")) continue;
    const attrs = parseHlsAttrList(line.slice("#EXT-X-STREAM-INF:".length));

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

    const absUri = resolveAbsoluteManifestUrl(baseUrl, nextUri);
    const resMatch = attrs.RESOLUTION?.match(/^(\d+)x(\d+)$/i);
    const width = resMatch?.[1] ? Number(resMatch[1]) : undefined;
    const height = resMatch?.[2] ? Number(resMatch[2]) : undefined;
    const bitrate = attrs.BANDWIDTH ? Number(attrs.BANDWIDTH) : undefined;
    const fps = attrs["FRAME-RATE"] ? Number(attrs["FRAME-RATE"]) : undefined;
    const audioUri = attrs.AUDIO ? audioGroups.get(attrs.AUDIO) : undefined;

    const qualityName = height
      ? `${height}p${fps && fps >= 50 ? Math.round(fps) : ""}`
      : bitrate
        ? `${Math.round(bitrate / 1000)} kbps`
        : "Auto";

    streamLevels.push({
      type: "stream",
      label: bitrate
        ? `${qualityName} (${Math.round(bitrate / 1000)} kbps)`
        : qualityName,
      uri: absUri,
      bitrate: Number.isFinite(bitrate) ? bitrate : undefined,
      width: Number.isFinite(width) ? width : undefined,
      height: Number.isFinite(height) ? height : undefined,
      fps: Number.isFinite(fps) ? fps : undefined,
      audioUri,
    });
  }

  streamLevels.sort(
    (a, b) =>
      (b.height ?? 0) - (a.height ?? 0) || (b.bitrate ?? 0) - (a.bitrate ?? 0),
  );
  return streamLevels;
}

export function parseDashMpdSummary(
  mpdText: string,
  mpdUrl: string,
): {
  isLive: boolean;
  hasDrm: boolean;
  levels: MediaBridgeLevel[];
} {
  const isLive = /type\s*=\s*["']dynamic["']/i.test(mpdText);
  const hasDrm = hasHlsOrDashDrm(mpdText);
  const levels: MediaBridgeLevel[] = [];

  const repRegex = /<Representation\b([^>]*)>/gi;
  let match: RegExpExecArray | null = repRegex.exec(mpdText);
  while (match) {
    const attrStr = match[1] ?? "";
    const heightM = attrStr.match(/\bheight\s*=\s*["'](\d+)["']/i);
    const widthM = attrStr.match(/\bwidth\s*=\s*["'](\d+)["']/i);
    const bwM = attrStr.match(/\bbandwidth\s*=\s*["'](\d+)["']/i);
    const mimeM = attrStr.match(/\bmimeType\s*=\s*["']([^"']+)["']/i);
    const mime = mimeM?.[1]?.toLowerCase() ?? "";
    if (!mime.startsWith("audio/") && (heightM?.[1] || bwM?.[1])) {
      const height = heightM?.[1] ? Number(heightM[1]) : undefined;
      const width = widthM?.[1] ? Number(widthM[1]) : undefined;
      const bitrate = bwM?.[1] ? Number(bwM[1]) : undefined;
      const qLabel = height
        ? `${height}p`
        : bitrate
          ? `${Math.round(bitrate / 1000)} kbps`
          : "Stream";
      levels.push({
        type: "stream",
        label: bitrate
          ? `${qLabel} (${Math.round(bitrate / 1000)} kbps)`
          : qLabel,
        uri: mpdUrl,
        width,
        height,
        bitrate,
      });
    }
    match = repRegex.exec(mpdText);
  }

  levels.sort(
    (a, b) =>
      (b.height ?? 0) - (a.height ?? 0) || (b.bitrate ?? 0) - (a.bitrate ?? 0),
  );
  return { isLive, hasDrm, levels };
}
