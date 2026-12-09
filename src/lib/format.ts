import { filesize } from "filesize";

export function formatBytes(bytes: number, locale = "en-US"): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "0 B";
  return filesize(bytes, {
    standard: "jedec",
    round: bytes >= 1024 * 1024 * 1024 ? 1 : bytes >= 1024 * 1024 ? 1 : 0,
    locale,
  });
}

export function formatSpeed(bytesPerSec: number, locale = "en-US"): string {
  return `${formatBytes(bytesPerSec, locale)}/s`;
}

export function formatNumber(value: number, locale = "en-US"): string {
  return new Intl.NumberFormat(locale).format(value);
}

export function formatDateTime(date: Date | number, locale = "en-US"): string {
  return new Intl.DateTimeFormat(locale, {
    month: "short",
    day: "numeric",
    year: "numeric",
    hour: "numeric",
    minute: "2-digit",
  }).format(date);
}
