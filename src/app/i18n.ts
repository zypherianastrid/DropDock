import i18n from "i18next";
import { initReactI18next } from "react-i18next";

export type SupportedLocale = "en-US" | "id-ID";

const LOCALE_STORAGE_KEY = "dropdock-locale";

const localeLoaders: Record<
  SupportedLocale,
  () => Promise<{ default: Record<string, unknown> }>
> = {
  "en-US": () => import("../locales/en-US.json"),
  "id-ID": () => import("../locales/id-ID.json"),
};

function normalizeLocale(raw: string | null | undefined): SupportedLocale {
  if (!raw) return "en-US";
  const lower = raw.toLowerCase();
  if (lower.startsWith("id")) return "id-ID";
  return "en-US";
}

function readStoredLocale(): SupportedLocale {
  if (typeof window === "undefined") return "en-US";
  try {
    const stored = window.localStorage.getItem(LOCALE_STORAGE_KEY);
    if (stored === "en-US" || stored === "id-ID") return stored;
    return normalizeLocale(window.navigator.language);
  } catch {
    return "en-US";
  }
}

function syncDocumentLang(locale: SupportedLocale) {
  if (typeof document !== "undefined") {
    document.documentElement.lang = locale;
  }
}

async function ensureLocaleLoaded(locale: SupportedLocale): Promise<void> {
  if (!i18n.hasResourceBundle(locale, "translation")) {
    const mod = await localeLoaders[locale]();
    i18n.addResourceBundle(locale, "translation", mod.default, true, true);
  }
}

export async function setAppLocale(locale: SupportedLocale): Promise<void> {
  await ensureLocaleLoaded(locale);
  await i18n.changeLanguage(locale);
  syncDocumentLang(locale);
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(LOCALE_STORAGE_KEY, locale);
    } catch {
      // Ignore storage failures
    }
  }
}

let initPromise: Promise<SupportedLocale> | null = null;

export function initI18n(): Promise<SupportedLocale> {
  if (initPromise) return initPromise;

  initPromise = (async () => {
    const initialLocale = readStoredLocale();
    const initialBundle = await localeLoaders[initialLocale]();

    await i18n.use(initReactI18next).init({
      lng: initialLocale,
      fallbackLng: "en-US",
      interpolation: {
        escapeValue: false,
      },
      resources: {
        [initialLocale]: {
          translation: initialBundle.default,
        },
      },
    });

    if (initialLocale !== "en-US") {
      // Ensure English fallback stays lazily available if needed
      void ensureLocaleLoaded("en-US");
    }

    syncDocumentLang(initialLocale);
    return initialLocale;
  })();

  return initPromise;
}

export { i18n };
