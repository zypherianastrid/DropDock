// Self-contained content script (zero ES module imports for classic MV3 content_scripts compatibility)
(() => {
  const MEDIA_EXT_MAP: Record<string, string> = {
    mp4: "video",
    webm: "video",
    mkv: "video",
    mov: "video",
    avi: "video",
    m4v: "video",
    m3u8: "video",
    mpd: "video",
    mp3: "audio",
    flac: "audio",
    wav: "audio",
    aac: "audio",
    ogg: "audio",
    m4a: "audio",
    zip: "archive",
    "7z": "archive",
    rar: "archive",
    tar: "archive",
    gz: "archive",
    xz: "archive",
    zst: "archive",
    exe: "installer",
    msi: "installer",
    msix: "installer",
    iso: "installer",
    dmg: "installer",
    apk: "installer",
    pdf: "link",
  };

  interface ContentRuntime {
    sendMessage?: (msg: unknown) => Promise<unknown> | undefined;
    onMessage?: {
      addListener: (
        cb: (
          msg: { type?: string },
          sender: unknown,
          sendResponse: (resp: unknown) => void,
        ) => boolean | undefined,
      ) => void;
    };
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
        void runtime.sendMessage?.({
          type: "mark_alt_bypass",
          url: anchor.href,
        });
      } catch {
        // Ignore transient runtime disconnection
      }
    },
    true,
  );

  runtime.onMessage?.addListener((message, _sender, sendResponse) => {
    if (message?.type !== "collect_media") return undefined;

    const seen = new Set<string>();
    const items: Array<{
      url: string;
      label: string;
      kind: string;
      ext: string;
    }> = [];

    const pushCandidate = (
      rawUrl: string | undefined | null,
      rawLabel: string,
      explicitKind?: string,
    ) => {
      if (!isHttpUrl(rawUrl) || seen.has(rawUrl)) return;
      let parsed: URL;
      try {
        parsed = new URL(rawUrl);
      } catch {
        return;
      }
      const pathLast = parsed.pathname.split("/").filter(Boolean).pop() ?? "";
      const dotIdx = pathLast.lastIndexOf(".");
      const ext =
        dotIdx >= 0 && dotIdx < pathLast.length - 1
          ? pathLast.slice(dotIdx + 1).toLowerCase()
          : "";
      const mappedKind = MEDIA_EXT_MAP[ext];
      if (!explicitKind && !mappedKind) return;

      seen.add(rawUrl);
      const label =
        rawLabel.trim() || decodeURIComponent(pathLast || parsed.hostname);
      items.push({
        url: rawUrl,
        label,
        kind: mappedKind ?? explicitKind ?? "video",
        ext: ext || explicitKind || "file",
      });
    };

    for (const video of document.querySelectorAll("video")) {
      const el = video as HTMLVideoElement;
      pushCandidate(
        el.currentSrc || el.src,
        el.getAttribute("title") || "",
        "video",
      );
      for (const src of el.querySelectorAll("source")) {
        pushCandidate(
          (src as HTMLSourceElement).src,
          el.getAttribute("title") || "",
          "video",
        );
      }
    }

    for (const audio of document.querySelectorAll("audio")) {
      const el = audio as HTMLAudioElement;
      pushCandidate(
        el.currentSrc || el.src,
        el.getAttribute("title") || "",
        "audio",
      );
      for (const src of el.querySelectorAll("source")) {
        pushCandidate(
          (src as HTMLSourceElement).src,
          el.getAttribute("title") || "",
          "audio",
        );
      }
    }

    for (const anchor of document.querySelectorAll("a[href]")) {
      if (items.length >= 12) break;
      const el = anchor as HTMLAnchorElement;
      pushCandidate(el.href, el.textContent ?? "");
    }

    sendResponse({ items: items.slice(0, 12), pageUrl: location.href });
    return true;
  });
})();
