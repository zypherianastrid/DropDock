import Fuse from "fuse.js";
import type {
  DownloadItem_Serialize,
  DownloadStatus,
  IntegrityStatus,
  SegmentItem_Serialize,
} from "../../lib/bindings";
import { formatBytes } from "../../lib/format";

export type DownloadSortField =
  | "added"
  | "name"
  | "size"
  | "speed"
  | "progress"
  | "completed"
  | "scheduled"
  | "priority";

export type SortDirection = "ascending" | "descending";

const ACTIVE_STATUS_SET = new Set<DownloadStatus>([
  "queued",
  "probing",
  "downloading",
  "finalizing",
  "verifying",
]);

export function isActiveTransferStatus(status: DownloadStatus): boolean {
  return ACTIVE_STATUS_SET.has(status);
}

const MEDIA_EXT_SET = new Set([
  ".mp4",
  ".mkv",
  ".webm",
  ".mov",
  ".avi",
  ".flv",
  ".wmv",
  ".m4v",
  ".mp3",
  ".wav",
  ".flac",
  ".opus",
  ".m4a",
  ".ogg",
  ".aac",
]);

export function isMediaFileItem(item: DownloadItem_Serialize): boolean {
  const lower = item.filename.toLowerCase();
  const dot = lower.lastIndexOf(".");
  if (dot < 0) return false;
  return MEDIA_EXT_SET.has(lower.slice(dot));
}

export function extractHost(rawUrl: string): string {
  try {
    return new URL(rawUrl).hostname || rawUrl;
  } catch {
    return rawUrl;
  }
}

export function extractParentFolder(savePath: string): string {
  const normalized = savePath.replace(/\\/g, "/");
  const idx = normalized.lastIndexOf("/");
  if (idx <= 0) return savePath;
  const dir = savePath.slice(0, idx);
  return dir || savePath;
}

export function computeProgressPercent(item: DownloadItem_Serialize): number {
  if (item.status === "completed") return 100;
  if (!item.totalBytes || item.totalBytes <= 0) return 0;
  const pct = (item.downloadedBytes / item.totalBytes) * 100;
  return Math.max(0, Math.min(100, pct));
}

export function computeEtaSeconds(
  downloadedBytes: number,
  totalBytes: number | null,
  speedBytesPerSec: number,
): number | null {
  if (!totalBytes || totalBytes <= downloadedBytes || speedBytesPerSec <= 0) {
    return null;
  }
  return Math.ceil((totalBytes - downloadedBytes) / speedBytesPerSec);
}

export function computeAggregateRemainingBytes(
  items: readonly DownloadItem_Serialize[],
): number {
  let remaining = 0;
  for (const item of items) {
    if (!isActiveTransferStatus(item.status)) continue;
    if (item.totalBytes && item.totalBytes > item.downloadedBytes) {
      remaining += item.totalBytes - item.downloadedBytes;
    }
  }
  return remaining;
}

export function formatEtaDuration(seconds: number | null): string {
  if (seconds === null || !Number.isFinite(seconds) || seconds < 0) {
    return "—";
  }
  if (seconds < 60) {
    return `${seconds}s`;
  }
  const mins = Math.floor(seconds / 60);
  const secs = seconds % 60;
  if (mins < 60) {
    return `${mins}m ${String(secs).padStart(2, "0")}s`;
  }
  const hours = Math.floor(mins / 60);
  const remMins = mins % 60;
  return `${hours}h ${String(remMins).padStart(2, "0")}m`;
}

export function formatTransferDuration(
  item: DownloadItem_Serialize,
  locale: string,
): string | null {
  const isId = locale.toLowerCase().startsWith("id");
  const isCompleted = item.status === "completed";
  if (
    !isCompleted &&
    !isActiveTransferStatus(item.status) &&
    item.downloadedBytes === 0
  ) {
    return null;
  }
  const endTs = isCompleted ? (item.completedAt ?? item.updatedAt) : Date.now();
  const elapsedMs = Math.max(
    0,
    (isCompleted ? endTs : Math.max(endTs, item.updatedAt)) - item.createdAt,
  );
  if (elapsedMs < 1000) {
    return isId ? "< 1 dtk" : "< 1s";
  }
  const totalSec = Math.round(elapsedMs / 1000);
  if (totalSec < 60) {
    return isId ? `${totalSec} dtk` : `${totalSec}s`;
  }
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  if (mins < 60) {
    return isId
      ? `${mins}m ${String(secs).padStart(2, "0")}d`
      : `${mins}m ${String(secs).padStart(2, "0")}s`;
  }
  const hours = Math.floor(mins / 60);
  const remMins = mins % 60;
  return isId
    ? `${hours}j ${String(remMins).padStart(2, "0")}m`
    : `${hours}h ${String(remMins).padStart(2, "0")}m`;
}

export function isZipArchiveItem(item: DownloadItem_Serialize): boolean {
  const nameLower = item.filename.toLowerCase();
  const mimeLower = (item.mimeType ?? "").toLowerCase();
  return nameLower.endsWith(".zip") || mimeLower.includes("zip");
}

export function mapIntegrityDisplay(status: IntegrityStatus): {
  key:
    | "sha256Verified"
    | "archiveVerified"
    | "verifying"
    | "hashMismatch"
    | "completed";
  tone: "success" | "warning" | "error" | "neutral";
} {
  switch (status) {
    case "sha256Verified":
      return { key: "sha256Verified", tone: "success" };
    case "archiveVerified":
      return { key: "archiveVerified", tone: "success" };
    case "verifying":
      return { key: "verifying", tone: "warning" };
    case "hashMismatch":
      return { key: "hashMismatch", tone: "error" };
    default:
      return { key: "completed", tone: "success" };
  }
}

export function filterDownloadsBySearch(
  items: readonly DownloadItem_Serialize[],
  query: string,
): DownloadItem_Serialize[] {
  const trimmed = query.trim();
  if (!trimmed) {
    return items.slice();
  }
  const fuse = new Fuse(items, {
    keys: [
      { name: "filename", weight: 0.65 },
      { name: "url", weight: 0.2 },
      { name: "savePath", weight: 0.15 },
    ],
    threshold: 0.35,
    ignoreLocation: true,
    minMatchCharLength: 1,
  });
  return fuse.search(trimmed).map((entry) => entry.item);
}

export function sortDownloads(
  items: readonly DownloadItem_Serialize[],
  field: DownloadSortField,
  direction: SortDirection,
): DownloadItem_Serialize[] {
  const factor = direction === "ascending" ? 1 : -1;
  return items.slice().sort((a, b) => {
    let cmp = 0;
    switch (field) {
      case "name":
        cmp = a.filename.localeCompare(b.filename);
        break;
      case "speed":
        cmp = a.speedBytesPerSec - b.speedBytesPerSec;
        break;
      case "size":
        cmp =
          (a.totalBytes ?? a.downloadedBytes) -
          (b.totalBytes ?? b.downloadedBytes);
        break;
      case "progress":
        cmp = computeProgressPercent(a) - computeProgressPercent(b);
        break;
      case "completed":
        cmp = (a.completedAt ?? a.updatedAt) - (b.completedAt ?? b.updatedAt);
        break;
      case "scheduled":
        cmp = (a.scheduledFor ?? a.createdAt) - (b.scheduledFor ?? b.createdAt);
        break;
      case "priority":
        cmp = a.priority - b.priority;
        break;
      default:
        cmp = a.createdAt - b.createdAt;
        break;
    }
    if (cmp !== 0) return cmp * factor;
    return a.id.localeCompare(b.id);
  });
}

export function buildSegmentSlicesFromItem(
  item: DownloadItem_Serialize,
  segments?: readonly SegmentItem_Serialize[],
): Array<{
  id: string | number;
  progress: number;
  status: "active" | "completed" | "paused" | "error";
}> {
  if (segments && segments.length > 0) {
    return segments.map((seg) => {
      const span =
        seg.endByte >= seg.startByte ? seg.endByte - seg.startByte + 1 : 0;
      const progress =
        seg.status === "completed"
          ? 1
          : span > 0
            ? Math.min(1, seg.downloadedBytes / span)
            : 0;
      const status =
        seg.status === "completed"
          ? "completed"
          : seg.status === "failed"
            ? "error"
            : seg.status === "paused"
              ? "paused"
              : "active";
      return {
        id: seg.segmentIndex,
        progress,
        status,
      };
    });
  }

  const count = Math.max(1, Math.min(item.maxConnections, 8));
  const pct = computeProgressPercent(item) / 100;
  const fallbackStatus =
    item.status === "completed"
      ? "completed"
      : item.status === "failed"
        ? "error"
        : item.status === "paused"
          ? "paused"
          : "active";

  return Array.from({ length: count }, (_, idx) => ({
    id: idx,
    progress: item.status === "completed" ? 1 : pct,
    status: fallbackStatus,
  }));
}

export function formatDownloadSizeSummary(
  item: DownloadItem_Serialize,
  locale: string,
  unknownSizeText: string,
): string {
  if (item.totalBytes && item.totalBytes > 0) {
    return formatBytes(item.totalBytes, locale);
  }
  if (item.downloadedBytes > 0) {
    return formatBytes(item.downloadedBytes, locale);
  }
  return unknownSizeText;
}
