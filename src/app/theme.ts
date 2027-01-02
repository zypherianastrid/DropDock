import { useCallback, useEffect, useState } from "react";
import { isTauriRuntime } from "../lib/ipc";

export type ThemePreference = "light" | "dark" | "system";
export type ResolvedTheme = "light" | "dark";
export type AccentColor =
  | "indigo"
  | "blue"
  | "emerald"
  | "teal"
  | "amber"
  | "rose"
  | "graphite"
  | "navy"
  | "sapphire"
  | "azure"
  | "cerulean"
  | "sky"
  | "cyan"
  | "lagoon"
  | "jade"
  | "mint"
  | "pine"
  | "forest"
  | "sage"
  | "olive"
  | "moss"
  | "ochre"
  | "gold"
  | "copper"
  | "terracotta"
  | "rust"
  | "crimson"
  | "ruby"
  | "coral"
  | "cherry"
  | "magenta"
  | "blush"
  | "plum"
  | "berry"
  | "violet"
  | "amethyst"
  | "slate"
  | "espresso"
  | "bronze"
  | "steel";

export interface AccentOption {
  id: AccentColor;
  swatchLight: string;
  containerLight: string;
  onPrimaryLight: string;
  swatchDark: string;
  containerDark: string;
  onPrimaryDark: string;
}

export const ACCENT_OPTIONS: readonly AccentOption[] = [
  { id: "indigo", swatchLight: "#5048e5", containerLight: "#453ec5", onPrimaryLight: "#ffffff", swatchDark: "#818cf8", containerDark: "#98a1f9", onPrimaryDark: "#111216" },
  { id: "blue", swatchLight: "#1d4ed8", containerLight: "#1943ba", onPrimaryLight: "#ffffff", swatchDark: "#60a5fa", containerDark: "#7db5fb", onPrimaryDark: "#111216" },
  { id: "emerald", swatchLight: "#047857", containerLight: "#03674b", onPrimaryLight: "#ffffff", swatchDark: "#34d399", containerDark: "#59dbab", onPrimaryDark: "#111216" },
  { id: "teal", swatchLight: "#0f766e", containerLight: "#0d655f", onPrimaryLight: "#ffffff", swatchDark: "#2dd4bf", containerDark: "#53dccb", onPrimaryDark: "#111216" },
  { id: "amber", swatchLight: "#b45309", containerLight: "#9b4708", onPrimaryLight: "#ffffff", swatchDark: "#fbbf24", containerDark: "#fccb4b", onPrimaryDark: "#111216" },
  { id: "rose", swatchLight: "#be123c", containerLight: "#a30f34", onPrimaryLight: "#ffffff", swatchDark: "#fb7185", containerDark: "#fc8b9b", onPrimaryDark: "#111216" },
  { id: "graphite", swatchLight: "#181920", containerLight: "#15161c", onPrimaryLight: "#ffffff", swatchDark: "#ededed", containerDark: "#f0f0f0", onPrimaryDark: "#111216" },
  { id: "navy", swatchLight: "#1e3a8a", containerLight: "#1a3277", onPrimaryLight: "#ffffff", swatchDark: "#93b4ff", containerDark: "#a6c2ff", onPrimaryDark: "#111216" },
  { id: "sapphire", swatchLight: "#0f52ba", containerLight: "#0d47a0", onPrimaryLight: "#ffffff", swatchDark: "#6ea8fe", containerDark: "#88b8fe", onPrimaryDark: "#111216" },
  { id: "azure", swatchLight: "#0066b2", containerLight: "#005899", onPrimaryLight: "#ffffff", swatchDark: "#5bb0ff", containerDark: "#79beff", onPrimaryDark: "#111216" },
  { id: "cerulean", swatchLight: "#006c94", containerLight: "#005d7f", onPrimaryLight: "#ffffff", swatchDark: "#4ec0e8", containerDark: "#6ecbec", onPrimaryDark: "#111216" },
  { id: "sky", swatchLight: "#0369a1", containerLight: "#035a8a", onPrimaryLight: "#ffffff", swatchDark: "#38bdf8", containerDark: "#5cc9f9", onPrimaryDark: "#111216" },
  { id: "cyan", swatchLight: "#0e7490", containerLight: "#0c647c", onPrimaryLight: "#ffffff", swatchDark: "#22d3ee", containerDark: "#4adbf1", onPrimaryDark: "#111216" },
  { id: "lagoon", swatchLight: "#0c6e78", containerLight: "#0a5f67", onPrimaryLight: "#ffffff", swatchDark: "#2fd0dc", containerDark: "#54d8e2", onPrimaryDark: "#111216" },
  { id: "jade", swatchLight: "#007a5a", containerLight: "#00694d", onPrimaryLight: "#ffffff", swatchDark: "#3ad1a3", containerDark: "#5dd9b4", onPrimaryDark: "#111216" },
  { id: "mint", swatchLight: "#067d62", containerLight: "#056c54", onPrimaryLight: "#ffffff", swatchDark: "#4fe0b5", containerDark: "#6fe6c2", onPrimaryDark: "#111216" },
  { id: "pine", swatchLight: "#1b6b4f", containerLight: "#175c44", onPrimaryLight: "#ffffff", swatchDark: "#54c99e", containerDark: "#73d3af", onPrimaryDark: "#111216" },
  { id: "forest", swatchLight: "#166534", containerLight: "#13572d", onPrimaryLight: "#ffffff", swatchDark: "#4ade80", containerDark: "#6be497", onPrimaryDark: "#111216" },
  { id: "sage", swatchLight: "#3f6a52", containerLight: "#365b47", onPrimaryLight: "#ffffff", swatchDark: "#82be9b", containerDark: "#98caad", onPrimaryDark: "#111216" },
  { id: "olive", swatchLight: "#4d6423", containerLight: "#42561e", onPrimaryLight: "#ffffff", swatchDark: "#a3c65e", containerDark: "#b4d07b", onPrimaryDark: "#111216" },
  { id: "moss", swatchLight: "#5a661a", containerLight: "#4d5816", onPrimaryLight: "#ffffff", swatchDark: "#bdd45a", containerDark: "#c9dc78", onPrimaryDark: "#111216" },
  { id: "ochre", swatchLight: "#8a5a00", containerLight: "#774d00", onPrimaryLight: "#ffffff", swatchDark: "#f0b429", containerDark: "#f3c250", onPrimaryDark: "#111216" },
  { id: "gold", swatchLight: "#946200", containerLight: "#7f5400", onPrimaryLight: "#ffffff", swatchDark: "#facc15", containerDark: "#fbd53f", onPrimaryDark: "#111216" },
  { id: "copper", swatchLight: "#a34a1f", containerLight: "#8c401b", onPrimaryLight: "#ffffff", swatchDark: "#f29463", containerDark: "#f4a77f", onPrimaryDark: "#111216" },
  { id: "terracotta", swatchLight: "#a83e2b", containerLight: "#903525", onPrimaryLight: "#ffffff", swatchDark: "#f08570", containerDark: "#f39b8a", onPrimaryDark: "#111216" },
  { id: "rust", swatchLight: "#9a3412", containerLight: "#842d0f", onPrimaryLight: "#ffffff", swatchDark: "#fb923c", containerDark: "#fca65f", onPrimaryDark: "#111216" },
  { id: "crimson", swatchLight: "#b91c1c", containerLight: "#9f1818", onPrimaryLight: "#ffffff", swatchDark: "#f87171", containerDark: "#f98b8b", onPrimaryDark: "#111216" },
  { id: "ruby", swatchLight: "#a81349", containerLight: "#90103f", onPrimaryLight: "#ffffff", swatchDark: "#f472a0", containerDark: "#f68bb1", onPrimaryDark: "#111216" },
  { id: "coral", swatchLight: "#c23b3b", containerLight: "#a73333", onPrimaryLight: "#ffffff", swatchDark: "#ff8a8a", containerDark: "#ff9f9f", onPrimaryDark: "#111216" },
  { id: "cherry", swatchLight: "#9f1239", containerLight: "#890f31", onPrimaryLight: "#ffffff", swatchDark: "#ff6b93", containerDark: "#ff86a6", onPrimaryDark: "#111216" },
  { id: "magenta", swatchLight: "#a21caf", containerLight: "#8b1896", onPrimaryLight: "#ffffff", swatchDark: "#e879f9", containerDark: "#ec91fa", onPrimaryDark: "#111216" },
  { id: "blush", swatchLight: "#9d3c63", containerLight: "#873455", onPrimaryLight: "#ffffff", swatchDark: "#f08fb3", containerDark: "#f3a3c1", onPrimaryDark: "#111216" },
  { id: "plum", swatchLight: "#7e22ce", containerLight: "#6c1db1", onPrimaryLight: "#ffffff", swatchDark: "#c084fc", containerDark: "#cb9afd", onPrimaryDark: "#111216" },
  { id: "berry", swatchLight: "#86198f", containerLight: "#73167b", onPrimaryLight: "#ffffff", swatchDark: "#df73e8", containerDark: "#e58cec", onPrimaryDark: "#111216" },
  { id: "violet", swatchLight: "#6d28d9", containerLight: "#5e22bb", onPrimaryLight: "#ffffff", swatchDark: "#a78bfa", containerDark: "#b7a0fb", onPrimaryDark: "#111216" },
  { id: "amethyst", swatchLight: "#5b42b8", containerLight: "#4e399e", onPrimaryLight: "#ffffff", swatchDark: "#9e8cf5", containerDark: "#afa1f7", onPrimaryDark: "#111216" },
  { id: "slate", swatchLight: "#334155", containerLight: "#2c3849", onPrimaryLight: "#ffffff", swatchDark: "#94a3b8", containerDark: "#a7b4c5", onPrimaryDark: "#111216" },
  { id: "espresso", swatchLight: "#4e342e", containerLight: "#432d28", onPrimaryLight: "#ffffff", swatchDark: "#c9a296", containerDark: "#d3b3a9", onPrimaryDark: "#111216" },
  { id: "bronze", swatchLight: "#6b4c35", containerLight: "#5c412e", onPrimaryLight: "#ffffff", swatchDark: "#d4ae8e", containerDark: "#dcbda2", onPrimaryDark: "#111216" },
  { id: "steel", swatchLight: "#365975", containerLight: "#2e4c64", onPrimaryLight: "#ffffff", swatchDark: "#84b3d6", containerDark: "#9cc2de", onPrimaryDark: "#111216" },
] as const;

const ACCENT_MAP = new Map<AccentColor, AccentOption>(
  ACCENT_OPTIONS.map((opt) => [opt.id, opt]),
);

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

function syncAccentCssVars(accent: AccentColor, resolvedTheme?: ResolvedTheme): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  if (accent === "graphite") {
    delete root.dataset.accent;
    root.style.removeProperty("--dd-primary");
    root.style.removeProperty("--dd-on-primary");
    root.style.removeProperty("--dd-primary-container");
    root.style.removeProperty("--dd-on-primary-container");
    return;
  }
  root.dataset.accent = accent;
  const opt = ACCENT_MAP.get(accent);
  if (!opt) return;
  const isDark =
    resolvedTheme === "dark" ||
    (resolvedTheme === undefined && root.classList.contains("dark"));
  root.style.setProperty("--dd-primary", isDark ? opt.swatchDark : opt.swatchLight);
  root.style.setProperty(
    "--dd-on-primary",
    isDark ? opt.onPrimaryDark : opt.onPrimaryLight,
  );
  root.style.setProperty(
    "--dd-primary-container",
    isDark ? opt.containerDark : opt.containerLight,
  );
  root.style.setProperty(
    "--dd-on-primary-container",
    isDark ? opt.onPrimaryDark : opt.onPrimaryLight,
  );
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
  syncAccentCssVars(readStoredAccent(), resolved);
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(STORAGE_KEY, preference);
    } catch {
      // Ignore storage access errors
    }
  }
  return resolved;
}

export function applyAccentColor(
  accent: AccentColor,
  resolvedTheme?: ResolvedTheme,
): AccentColor {
  syncAccentCssVars(accent, resolvedTheme);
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
  const pref = readStoredThemePreference();
  const resolved = applyThemePreference(pref);
  applyAccentColor(readStoredAccent(), resolved);
  return resolved;
}

const THEME_SYNC_EVENT = "dropdock://theme-changed";
const ACCENT_SYNC_EVENT = "dropdock://accent-changed";

function broadcastTauri(eventName: string, value: string): void {
  if (!isTauriRuntime()) return;
  void import("@tauri-apps/api/event")
    .then(({ emit }) => emit(eventName, value))
    .catch(() => {});
}

export function useTheme() {
  const [preference, setPreferenceState] = useState<ThemePreference>(() =>
    readStoredThemePreference(),
  );
  const [resolved, setResolved] = useState<ResolvedTheme>(() =>
    resolveTheme(readStoredThemePreference()),
  );
  const [accent, setAccentState] = useState<AccentColor>(() =>
    readStoredAccent(),
  );

  const setPreference = useCallback((next: ThemePreference) => {
    setPreferenceState(next);
    setResolved(applyThemePreference(next));
    broadcastTauri(THEME_SYNC_EVENT, next);
  }, []);

  const setAccent = useCallback(
    (next: AccentColor) => {
      setAccentState(next);
      applyAccentColor(next, resolved);
      broadcastTauri(ACCENT_SYNC_EVENT, next);
    },
    [resolved],
  );

  useEffect(() => {
    setResolved(applyThemePreference(preference));
  }, [preference]);

  useEffect(() => {
    applyAccentColor(accent, resolved);
  }, [accent, resolved]);

  useEffect(() => {
    if (preference !== "system" || !window.matchMedia) return;
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => setResolved(applyThemePreference("system"));
    media.addEventListener("change", onChange);
    return () => media.removeEventListener("change", onChange);
  }, [preference]);

  // Keep multiple windows (e.g. main window <-> mini window) live-synced
  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === STORAGE_KEY) {
        const next = readStoredThemePreference();
        setPreferenceState(next);
        setResolved(applyThemePreference(next));
      } else if (event.key === ACCENT_STORAGE_KEY) {
        const next = readStoredAccent();
        setAccentState(next);
        applyAccentColor(next);
      }
    };
    window.addEventListener("storage", onStorage);

    let disposed = false;
    let unlistenTheme: (() => void) | undefined;
    let unlistenAccent: (() => void) | undefined;

    if (isTauriRuntime()) {
      void import("@tauri-apps/api/event").then(async ({ listen }) => {
        if (disposed) return;
        const u1 = await listen<string>(THEME_SYNC_EVENT, (ev) => {
          const val = ev.payload;
          if (val === "light" || val === "dark" || val === "system") {
            setPreferenceState(val);
            setResolved(applyThemePreference(val));
          }
        });
        if (disposed) {
          u1();
          return;
        }
        unlistenTheme = u1;

        const u2 = await listen<string>(ACCENT_SYNC_EVENT, (ev) => {
          const val = ev.payload;
          if (VALID_ACCENTS.has(val)) {
            const next = val as AccentColor;
            setAccentState(next);
            applyAccentColor(next);
          }
        });
        if (disposed) {
          u2();
          return;
        }
        unlistenAccent = u2;
      });
    }

    return () => {
      disposed = true;
      window.removeEventListener("storage", onStorage);
      unlistenTheme?.();
      unlistenAccent?.();
    };
  }, []);

  return { preference, setPreference, resolved, accent, setAccent };
}
