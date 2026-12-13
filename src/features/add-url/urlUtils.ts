import type { Category } from "../../lib/bindings";
import { resolveFileTypeMeta } from "../../lib/fileExtensions";

export function isMagnetUriClient(raw: string): boolean {
  return raw.trim().toLowerCase().startsWith("magnet:?");
}

export function isTorrentSourceClient(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed) return false;
  if (isMagnetUriClient(trimmed)) return true;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol === "http:" || parsed.protocol === "https:") {
      return parsed.pathname.toLowerCase().endsWith(".torrent");
    }
  } catch {
    // Local file path check
  }
  return /\.torrent$/i.test(trimmed);
}

export function extractUrlsFromText(rawText: string): string[] {
  const seen = new Set<string>();
  const results: string[] = [];
  for (const token of rawText.split(/\s+/)) {
    const clean = token
      .replace(/^[<"'([]+/, "")
      .replace(/[>"')\].,;]+$/, "")
      .trim();
    if (!clean) continue;
    if (isMagnetUriClient(clean)) {
      if (!seen.has(clean)) {
        seen.add(clean);
        results.push(clean);
      }
      continue;
    }
    try {
      const parsed = new URL(clean);
      if (
        (parsed.protocol === "http:" ||
          parsed.protocol === "https:" ||
          parsed.protocol === "ftp:" ||
          parsed.protocol === "ftps:") &&
        parsed.hostname
      ) {
        const canonical = parsed.toString();
        if (!seen.has(canonical)) {
          seen.add(canonical);
          results.push(canonical);
        }
      }
    } catch {
      // Ignore non-URL tokens
    }
  }
  return results;
}

const WILDCARD_TOKEN_RE =
  /\[(?:(\d+)\.\.(\d+)|([a-zA-Z])\.\.([a-zA-Z]))(?::(\d+))?\]/;

function expandWildcardRange(match: RegExpExecArray, cap: number): string[] {
  const [, numStartStr, numEndStr, alphaStart, alphaEnd, stepStr] = match;
  const step = Math.max(1, stepStr ? Number.parseInt(stepStr, 10) : 1);
  const out: string[] = [];

  if (numStartStr !== undefined && numEndStr !== undefined) {
    const startNum = Number.parseInt(numStartStr, 10);
    const endNum = Number.parseInt(numEndStr, 10);
    const zeroPad =
      (numStartStr.length > 1 && numStartStr.startsWith("0")) ||
      (numEndStr.length > 1 && numEndStr.startsWith("0"))
        ? Math.max(numStartStr.length, numEndStr.length)
        : 0;
    const dir = startNum <= endNum ? 1 : -1;
    let cur = startNum;
    while (out.length < cap && (dir > 0 ? cur <= endNum : cur >= endNum)) {
      const formatted =
        zeroPad > 0 ? String(cur).padStart(zeroPad, "0") : String(cur);
      out.push(formatted);
      cur += dir * step;
    }
    return out;
  }

  if (alphaStart && alphaEnd) {
    const startCode = alphaStart.charCodeAt(0);
    const endCode = alphaEnd.charCodeAt(0);
    const sameCase =
      (startCode >= 65 && startCode <= 90 && endCode >= 65 && endCode <= 90) ||
      (startCode >= 97 && startCode <= 122 && endCode >= 97 && endCode <= 122);
    if (!sameCase) return out;
    const dir = startCode <= endCode ? 1 : -1;
    let cur = startCode;
    while (out.length < cap && (dir > 0 ? cur <= endCode : cur >= endCode)) {
      out.push(String.fromCharCode(cur));
      cur += dir * step;
    }
  }
  return out;
}

export function hasWildcardSequence(rawText: string): boolean {
  return WILDCARD_TOKEN_RE.test(rawText);
}

export function expandBatchUrlsFromText(
  rawText: string,
  maxUrls = 500,
): string[] {
  const seen = new Set<string>();
  const results: string[] = [];

  for (const rawToken of rawText.split(/\s+/)) {
    const clean = rawToken
      .replace(/^[<"'([]+/, "")
      .replace(/[>"')\].,;]+$/, "")
      .trim();
    if (!clean) continue;

    let candidates = [clean];
    while (
      candidates.length > 0 &&
      candidates.some((c) => WILDCARD_TOKEN_RE.test(c))
    ) {
      const nextRound: string[] = [];
      for (const candidate of candidates) {
        const match = WILDCARD_TOKEN_RE.exec(candidate);
        if (!match) {
          nextRound.push(candidate);
          continue;
        }
        const values = expandWildcardRange(match, maxUrls);
        if (values.length === 0) continue;
        const prefix = candidate.slice(0, match.index);
        const suffix = candidate.slice(match.index + match[0].length);
        for (const val of values) {
          if (nextRound.length >= maxUrls) break;
          nextRound.push(`${prefix}${val}${suffix}`);
        }
        if (nextRound.length >= maxUrls) break;
      }
      candidates = nextRound;
    }

    for (const candidate of candidates) {
      if (results.length >= maxUrls) return results;
      try {
        const parsed = new URL(candidate);
        if (
          (parsed.protocol === "http:" || parsed.protocol === "https:") &&
          parsed.hostname
        ) {
          const canonical = parsed.toString();
          if (!seen.has(canonical)) {
            seen.add(canonical);
            results.push(canonical);
          }
        }
      } catch {
        // Ignore invalid URL token
      }
    }
  }

  return results;
}

export function inferFilenameFromUrlClient(rawUrl: string): string {
  if (isMagnetUriClient(rawUrl)) {
    try {
      const qs = rawUrl.trim().slice("magnet:?".length);
      const params = new URLSearchParams(qs);
      const dn = params.get("dn")?.trim();
      if (dn) return dn;
    } catch {
      // ignore malformed magnet params
    }
    return "torrent-download";
  }
  if (
    /\.torrent$/i.test(rawUrl.trim()) &&
    !/^https?:\/\//i.test(rawUrl.trim())
  ) {
    const parts = rawUrl.trim().split(/[\\/]/);
    const tail = parts[parts.length - 1];
    if (tail) return tail.replace(/\.torrent$/i, "") || tail;
  }
  try {
    const parsed = new URL(rawUrl.trim());
    const segments = parsed.pathname.split("/").filter(Boolean);
    const tail = segments[segments.length - 1];
    if (tail) {
      const decoded = decodeURIComponent(tail);
      if (decoded && decoded !== "." && decoded !== "..") {
        return decoded;
      }
    }
  } catch {
    // Fallback below
  }
  return "download.bin";
}

export function inferCategoryFromFilenameClient(filename: string): Category {
  return resolveFileTypeMeta(filename).category;
}

export function extractExtensionFromFilename(filename: string): string | null {
  const dot = filename.trim().lastIndexOf(".");
  if (dot < 0 || dot === filename.trim().length - 1) return null;
  const ext = filename
    .trim()
    .slice(dot + 1)
    .toLowerCase();
  return /^[a-z0-9]{1,16}$/.test(ext) ? ext : null;
}

export function categorySubfolderClient(category: Category): string {
  switch (category) {
    case "documents":
      return "Documents";
    case "media":
      return "Media & Video";
    case "applications":
      return "Applications";
    case "compressed":
      return "Compressed";
    default:
      return "Others";
  }
}
