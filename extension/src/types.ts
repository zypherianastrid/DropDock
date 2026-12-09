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

export interface DetectedMediaItem {
  url: string;
  label: string;
  kind: "video" | "audio" | "archive" | "installer" | "link";
  ext: string;
}

export type PopupMessage =
  | { type: "get_status" }
  | { type: "ping_host" }
  | { type: "set_enabled"; enabled: boolean }
  | { type: "toggle_exclude_domain"; domain: string }
  | { type: "mark_alt_bypass"; url: string }
  | { type: "enqueue_url"; url: string; referer?: string | null };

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
