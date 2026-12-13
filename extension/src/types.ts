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

export type PopupMessage =
  | { type: "get_status" }
  | { type: "ping_host" }
  | { type: "set_enabled"; enabled: boolean }
  | { type: "toggle_exclude_domain"; domain: string }
  | { type: "mark_alt_bypass"; url: string }
  | { type: "enqueue_video_url"; url: string; title?: string | null };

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
