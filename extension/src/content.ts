// Self-contained content script (zero ES module imports for classic MV3 content_scripts compatibility)
(() => {
  interface ContentRuntime {
    lastError?: { message?: string };
    sendMessage?: (
      msg: unknown,
      cb?: (resp: unknown) => void,
    ) => Promise<unknown> | undefined;
  }

  const g = globalThis as unknown as {
    chrome?: { runtime?: ContentRuntime };
    browser?: { runtime?: ContentRuntime };
  };
  const runtime = g.chrome?.runtime ?? g.browser?.runtime;
  if (!runtime) return;

  function isHttpUrl(raw: string | undefined | null): raw is string {
    if (!raw) return false;
    try {
      const parsed = new URL(raw);
      return parsed.protocol === "http:" || parsed.protocol === "https:";
    } catch {
      return false;
    }
  }

  // Alt+Click bypass: notify background worker right before link triggers navigation/download
  document.addEventListener(
    "click",
    (event) => {
      if (!event.altKey) return;
      const target = event.target as Element | null;
      const anchor = target?.closest?.("a[href]") as HTMLAnchorElement | null;
      if (!anchor || !isHttpUrl(anchor.href)) return;
      try {
        const maybe = runtime.sendMessage?.(
          { type: "mark_alt_bypass", url: anchor.href },
          () => {
            void runtime.lastError;
          },
        );
        if (maybe && typeof maybe.catch === "function") {
          void maybe.catch(() => {});
        }
      } catch {
        // Ignore transient runtime disconnection
      }
    },
    true,
  );
})();
