import { useEffect, useState } from "react";

export type ThemePreference = "light" | "dark" | "system";
export type ResolvedTheme = "light" | "dark";
export type AccentColor =
  | "indigo"
  | "blue"
  | "emerald"
  | "teal"
  | "amber"
  | "rose"
  | "graphite";

export interface AccentOption {
  id: AccentColor;
  swatchLight: string;
  swatchDark: string;
}

export const ACCENT_OPTIONS: readonly AccentOption[] = [
  { id: "indigo", swatchLight: "#5048e5", swatchDark: "#818cf8" },
  { id: "blue", swatchLight: "#1d4ed8", swatchDark: "#60a5fa" },
  { id: "emerald", swatchLight: "#047857", swatchDark: "#34d399" },
  { id: "teal", swatchLight: "#0f766e", swatchDark: "#2dd4bf" },
  { id: "amber", swatchLight: "#b45309", swatchDark: "#fbbf24" },
  { id: "rose", swatchLight: "#be123c", swatchDark: "#fb7185" },
  { id: "graphite", swatchLight: "#181920", swatchDark: "#ededed" },
] as const;

const STORAGE_KEY = "dropdock-theme";
const ACCENT_STORAGE_KEY = "dropdock-accent";

const VALID_ACCENTS = new Set<string>(ACCENT_OPTIONS.map((a) => a.id));

function getSystemTheme(): ResolvedTheme {
  if (typeof window === "undefined" || !window.matchMedia) {
    return "light";
  }
  return window.matchMedia("(prefers-color-scheme: dark)").matches
    ? "dark"
    : "light";
}

function resolveTheme(preference: ThemePreference): ResolvedTheme {
  return preference === "system" ? getSystemTheme() : preference;
}

export function readStoredThemePreference(): ThemePreference {
  if (typeof window === "undefined") return "system";
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw === "light" || raw === "dark" || raw === "system") {
      return raw;
    }
  } catch {
    // Ignore storage access errors in restricted contexts
  }
  return "system";
}

export function readStoredAccent(): AccentColor {
  if (typeof window === "undefined") return "indigo";
  try {
    const raw = window.localStorage.getItem(ACCENT_STORAGE_KEY);
    if (raw && VALID_ACCENTS.has(raw)) {
      return raw as AccentColor;
    }
  } catch {
    // Ignore storage access errors in restricted contexts
  }
  return "indigo";
}

export function applyThemePreference(
  preference: ThemePreference,
): ResolvedTheme {
  const resolved = resolveTheme(preference);
  if (typeof document !== "undefined") {
    const root = document.documentElement;
    root.classList.remove("light", "dark");
    root.classList.add(resolved);
    root.dataset.themePreference = preference;
  }
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(STORAGE_KEY, preference);
    } catch {
      // Ignore storage access errors
    }
  }
  return resolved;
}

export function applyAccentColor(accent: AccentColor): AccentColor {
  if (typeof document !== "undefined") {
    const root = document.documentElement;
    if (accent === "graphite") {
      delete root.dataset.accent;
    } else {
      root.dataset.accent = accent;
    }
  }
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(ACCENT_STORAGE_KEY, accent);
    } catch {
      // Ignore storage access errors
    }
  }
  return accent;
}

export function initTheme(): ResolvedTheme {
  applyAccentColor(readStoredAccent());
  const pref = readStoredThemePreference();
  return applyThemePreference(pref);
}

export function useTheme() {
  const [preference, setPreference] = useState<ThemePreference>(() =>
    readStoredThemePreference(),
  );
  const [resolved, setResolved] = useState<ResolvedTheme>(() =>
    resolveTheme(readStoredThemePreference()),
  );
  const [accent, setAccent] = useState<AccentColor>(() => readStoredAccent());

  useEffect(() => {
    setResolved(applyThemePreference(preference));
  }, [preference]);

  useEffect(() => {
    applyAccentColor(accent);
  }, [accent]);

  useEffect(() => {
    if (preference !== "system" || !window.matchMedia) return;
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => setResolved(applyThemePreference("system"));
    media.addEventListener("change", onChange);
    return () => media.removeEventListener("change", onChange);
  }, [preference]);

  return { preference, setPreference, resolved, accent, setAccent };
}
