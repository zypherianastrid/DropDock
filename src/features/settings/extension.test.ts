import { afterEach, describe, expect, it, vi } from "vitest";
import {
  DEFAULT_EXTENSION_STATE,
  detectMediaStreamFromUrl,
  detectVideoFormatFromUrl,
  extractCleanYouTubeTitle,
  filterDownloadableMediaLinks,
  isAudioOnlyMediaUrl,
  isDomainExcluded,
  isHttpDownloadUrl,
  mergeMediaCandidates,
  NATIVE_HOST_NAME,
  normalizeDomain,
  parseDashMpdSummary,
  parseGoogleVideoStream,
  parseHlsMasterLevels,
  parseYouTubeVideoId,
  shouldFailOpenBySize,
} from "../../../extension/src/types";

describe("DropDock Browser Extension Logic & Protocol", () => {
  afterEach(() => {
    delete (globalThis as Record<string, unknown>).chrome;
    vi.restoreAllMocks();
  });

  it("validates interceptable HTTP/HTTPS URLs and enforces minimum size fail-open", () => {
    expect(isHttpDownloadUrl("https://releases.ubuntu.com/ubuntu.iso")).toBe(
      true,
    );
    expect(isHttpDownloadUrl("http://localhost:8080/file.zip")).toBe(true);
    expect(isHttpDownloadUrl("blob:https://example.com/123")).toBe(false);
    expect(isHttpDownloadUrl("data:text/plain,hello")).toBe(false);

    // 512 KB < 1024 KB threshold -> fail-open (do not intercept)
    expect(shouldFailOpenBySize(512 * 1024, 1024, false)).toBe(true);
    // 2048 KB >= 1024 KB threshold -> intercept
    expect(shouldFailOpenBySize(2048 * 1024, 1024, false)).toBe(false);
    // Context menu forced download ignores min size threshold
    expect(shouldFailOpenBySize(128, 1024, true)).toBe(false);
  });

  it("cancels browser download ONLY when DropDock accepts and fails open when offline", async () => {
    const store = new Map<string, unknown>();
    let determiningListener:
      | ((item: Record<string, unknown>, suggest: () => void) => boolean)
      | null = null;
    const cancelSpy = vi.fn().mockResolvedValue(undefined);
    const eraseSpy = vi.fn().mockResolvedValue([]);
    let nativeMode: "accept" | "offline" = "accept";
    const sentNativeMessages: unknown[] = [];

    (globalThis as Record<string, unknown>).chrome = {
      runtime: {
        lastError: undefined,
        onInstalled: { addListener: vi.fn() },
        onStartup: { addListener: vi.fn() },
        onMessage: { addListener: vi.fn() },
        sendNativeMessage: (
          host: string,
          payload: unknown,
          cb?: (resp: unknown) => void,
        ) => {
          expect(host).toBe(NATIVE_HOST_NAME);
          sentNativeMessages.push(payload);
          if (nativeMode === "offline") {
            (
              (globalThis as Record<string, unknown>).chrome as {
                runtime: { lastError?: { message: string } };
              }
            ).runtime.lastError = {
              message: "Specified native messaging host not found.",
            };
            cb?.(undefined);
            return;
          }
          (
            (globalThis as Record<string, unknown>).chrome as {
              runtime: { lastError?: undefined };
            }
          ).runtime.lastError = undefined;
          cb?.({
            ok: true,
            action: "enqueue",
            accepted: true,
            downloadId: "dl-1",
          });
        },
      },
      storage: {
        local: {
          get: async (key: string) => ({ [key]: store.get(key) }),
          set: async (obj: Record<string, unknown>) => {
            for (const [k, v] of Object.entries(obj)) store.set(k, v);
          },
        },
      },
      downloads: {
        onCreated: { addListener: vi.fn() },
        onDeterminingFilename: {
          addListener: (
            cb: (item: Record<string, unknown>, suggest: () => void) => boolean,
          ) => {
            determiningListener = cb;
          },
        },
        cancel: cancelSpy,
        erase: eraseSpy,
      },
      cookies: {
        getAll: async () => [{ name: "sid", value: "xyz" }],
      },
      contextMenus: {
        removeAll: vi.fn(),
        create: vi.fn(),
        onClicked: { addListener: vi.fn() },
      },
      action: {
        setBadgeText: vi.fn().mockResolvedValue(undefined),
        setBadgeBackgroundColor: vi.fn().mockResolvedValue(undefined),
      },
      alarms: {
        create: vi.fn(),
        onAlarm: { addListener: vi.fn() },
      },
    };

    const { registerExtensionListeners } = await import(
      "../../../extension/src/background"
    );
    store.set("dropdock_extension_state_v1", { ...DEFAULT_EXTENSION_STATE });
    registerExtensionListeners();

    expect(determiningListener).toBeTruthy();

    // 1) Host online -> accepts download -> cancels & erases Chrome item + forwards Cookie header
    await new Promise<void>((resolve) => {
      determiningListener?.(
        {
          id: 42,
          url: "https://example.com/installer.exe",
          referrer: "https://example.com/downloads",
          filename: "installer.exe",
          totalBytes: 8 * 1024 * 1024,
        },
        () => resolve(),
      );
      setTimeout(resolve, 40);
    });
    expect(cancelSpy).toHaveBeenCalledWith(42);
    expect(eraseSpy).toHaveBeenCalledWith({ id: 42 });
    expect(sentNativeMessages[0]).toMatchObject({
      type: "enqueue_browser_download",
      url: "https://example.com/installer.exe",
      referer: "https://example.com/downloads",
      cookies: "sid=xyz",
    });

    // 2) Host offline -> fails open (calls suggest(), does NOT cancel download 43)
    nativeMode = "offline";
    cancelSpy.mockClear();
    let suggested = false;
    await new Promise<void>((resolve) => {
      determiningListener?.(
        {
          id: 43,
          url: "https://example.com/file.zip",
          totalBytes: 4 * 1024 * 1024,
        },
        () => {
          suggested = true;
          resolve();
        },
      );
      setTimeout(resolve, 40);
    });
    expect(suggested).toBe(true);
    expect(cancelSpy).not.toHaveBeenCalled();
  });

  it("matches excluded domains cleanly and extracts downloadable media links", () => {
    expect(normalizeDomain("https://www.Example.COM/path")).toBe("example.com");
    expect(
      isDomainExcluded("https://cdn.example.com/files/archive.zip", null, [
        "example.com",
      ]),
    ).toBe(true);
    expect(
      isDomainExcluded(
        "https://files.other.org/a.zip",
        "https://docs.example.com/download",
        ["example.com"],
      ),
    ).toBe(true);
    expect(
      isDomainExcluded("https://notexample.com/files/a.zip", null, [
        "example.com",
      ]),
    ).toBe(false);

    const media = filterDownloadableMediaLinks([
      {
        url: "https://cdn.example.org/trailer.mp4",
        label: "Trailer HD",
        kind: "video",
      },
      {
        url: "https://cdn.example.org/trailer.mp4",
        label: "Duplicate",
        kind: "link",
      },
      {
        url: "https://cdn.example.org/about.html",
        label: "About",
        kind: "link",
      },
      {
        url: "https://cdn.example.org/sdk-v1.zip",
        label: "SDK Bundle",
        kind: "link",
      },
    ]);
    expect(media).toHaveLength(2);
    expect(media[0]?.url).toBe("https://cdn.example.org/trailer.mp4");
    expect(media[1]?.url).toBe("https://cdn.example.org/sdk-v1.zip");
  });

  it("skips interception for excluded domains and Alt+Click bypass links, and handles toggle_exclude_domain", async () => {
    const store = new Map<string, unknown>();
    let determiningListener:
      | ((item: Record<string, unknown>, suggest: () => void) => boolean)
      | null = null;
    let messageListener:
      | ((
          msg: Record<string, unknown>,
          sender: unknown,
          sendResponse: (resp: unknown) => void,
        ) => boolean)
      | null = null;
    const cancelSpy = vi.fn().mockResolvedValue(undefined);
    const eraseSpy = vi.fn().mockResolvedValue([]);

    (globalThis as Record<string, unknown>).chrome = {
      runtime: {
        lastError: undefined,
        onInstalled: { addListener: vi.fn() },
        onStartup: { addListener: vi.fn() },
        onMessage: {
          addListener: (
            cb: (
              msg: Record<string, unknown>,
              sender: unknown,
              sendResponse: (resp: unknown) => void,
            ) => boolean,
          ) => {
            messageListener = cb;
          },
        },
        sendNativeMessage: (
          _host: string,
          _payload: unknown,
          cb?: (resp: unknown) => void,
        ) => {
          cb?.({
            ok: true,
            action: "enqueue",
            accepted: true,
            downloadId: "dl-2",
          });
        },
      },
      storage: {
        local: {
          get: async (key: string) => ({ [key]: store.get(key) }),
          set: async (obj: Record<string, unknown>) => {
            for (const [k, v] of Object.entries(obj)) store.set(k, v);
          },
        },
      },
      downloads: {
        onCreated: { addListener: vi.fn() },
        onDeterminingFilename: {
          addListener: (
            cb: (item: Record<string, unknown>, suggest: () => void) => boolean,
          ) => {
            determiningListener = cb;
          },
        },
        cancel: cancelSpy,
        erase: eraseSpy,
      },
      cookies: { getAll: async () => [] },
      contextMenus: {
        removeAll: vi.fn(),
        create: vi.fn(),
        onClicked: { addListener: vi.fn() },
      },
      action: {
        setBadgeText: vi.fn().mockResolvedValue(undefined),
        setBadgeBackgroundColor: vi.fn().mockResolvedValue(undefined),
      },
      alarms: {
        create: vi.fn(),
        onAlarm: { addListener: vi.fn() },
      },
    };

    const { registerExtensionListeners } = await import(
      "../../../extension/src/background"
    );
    store.set("dropdock_extension_state_v1", { ...DEFAULT_EXTENSION_STATE });
    registerExtensionListeners();

    // 1) Toggle exclusion for example.com
    const afterExclude = await new Promise<{ excludedDomains: string[] }>(
      (resolve) => {
        messageListener?.(
          { type: "toggle_exclude_domain", domain: "www.example.com" },
          {},
          (resp) => resolve(resp as { excludedDomains: string[] }),
        );
      },
    );
    expect(afterExclude.excludedDomains).toEqual(["example.com"]);

    // Download from excluded domain must fail open (suggest called, not cancelled)
    let suggestedExcluded = false;
    await new Promise<void>((resolve) => {
      determiningListener?.(
        {
          id: 80,
          url: "https://cdn.example.com/build.zip",
          totalBytes: 8 * 1024 * 1024,
        },
        () => {
          suggestedExcluded = true;
          resolve();
        },
      );
      setTimeout(resolve, 40);
    });
    expect(suggestedExcluded).toBe(true);
    expect(cancelSpy).not.toHaveBeenCalled();

    // 2) Alt+Click temporary bypass for non-excluded domain
    await new Promise<void>((resolve) => {
      messageListener?.(
        {
          type: "mark_alt_bypass",
          url: "https://mirror.trusted.org/app-setup.exe",
        },
        {},
        () => resolve(),
      );
    });
    let suggestedBypassed = false;
    await new Promise<void>((resolve) => {
      determiningListener?.(
        {
          id: 81,
          url: "https://mirror.trusted.org/app-setup.exe",
          totalBytes: 8 * 1024 * 1024,
        },
        () => {
          suggestedBypassed = true;
          resolve();
        },
      );
      setTimeout(resolve, 40);
    });
    expect(suggestedBypassed).toBe(true);
    expect(cancelSpy).not.toHaveBeenCalled();
  });

  it("parses YouTube googlevideo playback URLs, strips range params, and captures webRequest streams per tab", async () => {
    const rawProgressive =
      "https://rr2---sn-4g5ednsd.googlevideo.com/videoplayback?expire=1800000000&id=abc123&itag=22&mime=video%2Fmp4&clen=48291042&range=0-1048575&rn=4&rbuf=1200&ump=1&srfvp=1&sig=TOKEN123";
    const parsed = parseGoogleVideoStream(rawProgressive, {
      pageTitle: "DropDock Demo Video - YouTube",
    });

    expect(parsed).toBeTruthy();
    expect(parsed?.url).toContain("itag=22");
    expect(parsed?.url).toContain("sig=TOKEN123");
    expect(parsed?.url).not.toContain("range=");
    expect(parsed?.url).not.toContain("rbuf=");
    expect(parsed?.quality).toBe("720p");
    expect(parsed?.ext).toBe("mp4");
    expect(parsed?.hasAudio).toBe(true);
    expect(parsed?.sizeBytes).toBe(48291042);
    expect(parsed?.filename).toBe("DropDock Demo Video [720p].mp4");

    const audioOnly = detectMediaStreamFromUrl(
      "https://rr2---sn-4g5ednsd.googlevideo.com/videoplayback?id=abc123&itag=140&mime=audio%2Fmp4&clen=4120000&range=0-65535",
      { pageTitle: "DropDock Demo Video - YouTube" },
    );
    expect(audioOnly?.kind).toBe("audio");
    expect(audioOnly?.ext).toBe("m4a");

    const merged =
      audioOnly && parsed
        ? mergeMediaCandidates(
            [audioOnly],
            [
              parsed,
              {
                ...parsed,
                url: parsed.url.replace("sig=TOKEN123", "sig=REFRESHED"),
              },
            ],
          )
        : [];
    expect(merged).toHaveLength(2);
    expect(merged[0]?.kind).toBe("video");
    expect(merged[0]?.url).toContain("sig=REFRESHED");

    const store = new Map<string, unknown>();
    const webRequestRef: {
      fn:
        | ((details: {
            tabId: number;
            url: string;
            responseHeaders?: Array<{ name?: string; value?: string }>;
          }) => void)
        | null;
    } = { fn: null };
    const tabUpdatedRef: {
      fn:
        | ((
            tabId: number,
            changeInfo: { url?: string; title?: string },
            tab?: { id?: number; url?: string; title?: string },
          ) => void)
        | null;
    } = { fn: null };
    let messageListener:
      | ((
          msg: Record<string, unknown>,
          sender: unknown,
          sendResponse: (resp: unknown) => void,
        ) => boolean)
      | null = null;
    const tabMessages: Array<{ tabId: number; payload: unknown }> = [];
    const sentNative: unknown[] = [];

    (globalThis as Record<string, unknown>).chrome = {
      runtime: {
        lastError: undefined,
        onInstalled: { addListener: vi.fn() },
        onStartup: { addListener: vi.fn() },
        onMessage: {
          addListener: (
            cb: (
              msg: Record<string, unknown>,
              sender: unknown,
              sendResponse: (resp: unknown) => void,
            ) => boolean,
          ) => {
            messageListener = cb;
          },
        },
        sendNativeMessage: (
          _host: string,
          payload: unknown,
          cb?: (resp: unknown) => void,
        ) => {
          sentNative.push(payload);
          cb?.({
            ok: true,
            action: "enqueue",
            accepted: true,
            downloadId: "dl-yt",
          });
        },
      },
      storage: {
        local: {
          get: async (key: string) => ({ [key]: store.get(key) }),
          set: async (obj: Record<string, unknown>) => {
            for (const [k, v] of Object.entries(obj)) store.set(k, v);
          },
        },
      },
      downloads: {
        onCreated: { addListener: vi.fn() },
        cancel: vi.fn(),
        erase: vi.fn(),
      },
      cookies: { getAll: async () => [] },
      contextMenus: {
        removeAll: vi.fn(),
        create: vi.fn(),
        onClicked: { addListener: vi.fn() },
      },
      action: {
        setBadgeText: vi.fn().mockResolvedValue(undefined),
        setBadgeBackgroundColor: vi.fn().mockResolvedValue(undefined),
      },
      alarms: {
        create: vi.fn(),
        onAlarm: { addListener: vi.fn() },
      },
      webRequest: {
        onHeadersReceived: {
          addListener: (
            cb: (details: {
              tabId: number;
              url: string;
              responseHeaders?: Array<{ name?: string; value?: string }>;
            }) => void,
          ) => {
            webRequestRef.fn = cb;
          },
        },
      },
      tabs: {
        onRemoved: { addListener: vi.fn() },
        onUpdated: {
          addListener: (
            cb: (
              tabId: number,
              changeInfo: { url?: string; title?: string },
              tab?: { id?: number; url?: string; title?: string },
            ) => void,
          ) => {
            tabUpdatedRef.fn = cb;
          },
        },
        sendMessage: (tabId: number, payload: unknown) => {
          tabMessages.push({ tabId, payload });
          return Promise.resolve();
        },
      },
    };

    const { registerExtensionListeners, clearCapturedMediaForTab } =
      await import("../../../extension/src/background");
    clearCapturedMediaForTab(99);
    store.set("dropdock_extension_state_v1", { ...DEFAULT_EXTENSION_STATE });
    registerExtensionListeners();

    expect(webRequestRef.fn).toBeTruthy();
    webRequestRef.fn?.({
      tabId: 99,
      url: rawProgressive,
      responseHeaders: [{ name: "Content-Type", value: "video/mp4" }],
    });

    expect(tabMessages.length).toBeGreaterThan(0);
    const tabMediaResp = await new Promise<{ items: Array<{ url: string }> }>(
      (resolve) => {
        messageListener?.(
          { type: "get_tab_media", tabId: 99 },
          {
            tab: {
              id: 99,
              title: "My Track - YouTube",
              url: "https://www.youtube.com/watch?v=abc123",
            },
          },
          (resp) => resolve(resp as { items: Array<{ url: string }> }),
        );
      },
    );
    expect(tabMediaResp.items).toHaveLength(1);
    expect(tabMediaResp.items[0]?.url).not.toContain("range=");

    if (!parsed) {
      throw new Error("Expected parsed stream");
    }

    await new Promise<void>((resolve) => {
      messageListener?.(
        {
          type: "enqueue_url",
          url: parsed.url,
          filename: parsed.filename,
          referer: "https://www.youtube.com/watch?v=abc123",
          mimeType: "video/mp4",
          fileSize: 48291042,
        },
        {},
        () => resolve(),
      );
    });
    expect(sentNative[0]).toMatchObject({
      type: "enqueue_browser_download",
      filename: "DropDock Demo Video [720p].mp4",
      mimeType: "video/mp4",
      fileSize: 48291042,
    });

    tabUpdatedRef.fn?.(
      99,
      { url: "https://www.youtube.com/watch?v=differentVideo" },
      { id: 99, url: "https://www.youtube.com/watch?v=differentVideo" },
    );
    const cleared = await new Promise<{ items: unknown[] }>((resolve) => {
      messageListener?.({ type: "get_tab_media", tabId: 99 }, {}, (resp) =>
        resolve(resp as { items: unknown[] }),
      );
    });
    expect(cleared.items).toHaveLength(0);
  });

  it("consumes runtime.lastError and skips non-HTTP tabs in popup helpers to prevent unchecked lastError logs", async () => {
    let lastErrorChecked = false;
    let activeError: { message: string } | undefined;
    const tabsSendSpy = vi.fn(
      (
        _tabId: number,
        _msg: unknown,
        cb?: (resp: unknown) => void,
      ): undefined => {
        activeError = {
          message:
            "Could not establish connection. Receiving end does not exist.",
        };
        cb?.(undefined);
        activeError = undefined;
        return undefined;
      },
    );
    const runtimeSendSpy = vi.fn(
      (_msg: unknown, cb?: (resp: unknown) => void): undefined => {
        activeError = {
          message:
            "Could not establish connection. Receiving end does not exist.",
        };
        cb?.(undefined);
        activeError = undefined;
        return undefined;
      },
    );

    const fakeChrome: Record<string, unknown> = {
      runtime: {
        get lastError() {
          if (activeError) {
            lastErrorChecked = true;
          }
          return activeError;
        },
        sendMessage: runtimeSendSpy,
      },
      tabs: {
        sendMessage: tabsSendSpy,
      },
    };
    (globalThis as Record<string, unknown>).chrome = fakeChrome;

    const { collectActiveTabMedia, fetchBackgroundTabMedia, sendPopupMessage } =
      await import("../../../extension/src/popup");

    // 1) Restricted browser URL (chrome://extensions) should not even invoke tabs.sendMessage
    const chromePageMedia = await collectActiveTabMedia(
      12,
      "chrome://extensions",
    );
    expect(chromePageMedia.items).toEqual([]);
    expect(tabsSendSpy).not.toHaveBeenCalled();

    // 2) HTTP tab without content script yet: must invoke callback AND consume runtime.lastError
    lastErrorChecked = false;
    const uninjectedMedia = await collectActiveTabMedia(
      12,
      "https://www.youtube.com/watch?v=123",
    );
    expect(uninjectedMedia.items).toEqual([]);
    expect(tabsSendSpy).toHaveBeenCalledTimes(1);
    expect(lastErrorChecked).toBe(true);

    // 3) sendPopupMessage & fetchBackgroundTabMedia consume runtime.lastError cleanly
    lastErrorChecked = false;
    const state = await sendPopupMessage({ type: "ping_host" }, 0);
    expect(state).toEqual(DEFAULT_EXTENSION_STATE);
    expect(lastErrorChecked).toBe(true);

    lastErrorChecked = false;
    const bgMedia = await fetchBackgroundTabMedia(12);
    expect(bgMedia).toEqual([]);
    expect(lastErrorChecked).toBe(true);
  });

  it("preserves sparams-signed query keys, rejects WEB SABR 403 chunks, parses video IDs, and skips cookies on googlevideo.com", async () => {
    expect(parseYouTubeVideoId("https://www.youtube.com/")).toBeNull();
    expect(
      parseYouTubeVideoId("https://www.youtube.com/results?search_query=test"),
    ).toBeNull();
    expect(
      parseYouTubeVideoId("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
    ).toBe("dQw4w9WgXcQ");
    expect(
      parseYouTubeVideoId("https://www.youtube.com/shorts/abc123XYZ"),
    ).toBe("abc123XYZ");
    expect(parseYouTubeVideoId("https://youtu.be/dQw4w9WgXcQ")).toBe(
      "dQw4w9WgXcQ",
    );

    expect(extractCleanYouTubeTitle("YouTube")).toBe("");
    expect(extractCleanYouTubeTitle("(3) DropDock Track - YouTube")).toBe(
      "DropDock Track",
    );

    // WEB SABR chunk with c=WEB&ump=1 must be rejected (403-prone)
    const sabrWebChunk =
      "https://rr2---sn-4g5ednsd.googlevideo.com/videoplayback?c=WEB&ump=1&srfvp=1&itag=137&range=0-65535";
    expect(parseGoogleVideoStream(sabrWebChunk)).toBeNull();

    // ANDROID stream with rqh inside sparams MUST preserve rqh while removing range/rn/rbuf
    const signedAndroidStream =
      "https://rr2---sn-4g5ednsd.googlevideo.com/videoplayback?expire=1800000000&id=abc123&itag=137&sparams=expire,id,itag,rqh,clen&rqh=1&clen=80911999&range=0-65535&rn=2&rbuf=0&sig=SIG99";
    const parsedSigned = parseGoogleVideoStream(signedAndroidStream, {
      pageTitle: "YouTube",
    });
    expect(parsedSigned).toBeTruthy();
    expect(parsedSigned?.url).toContain("rqh=1");
    expect(parsedSigned?.url).not.toContain("range=");
    expect(parsedSigned?.filename).toBe("youtube_137.mp4");

    // Verify background.ts handles cache_tab_media and skips cookies for googlevideo.com
    const store = new Map<string, unknown>();
    let messageListener:
      | ((
          msg: Record<string, unknown>,
          sender: unknown,
          sendResponse: (resp: unknown) => void,
        ) => boolean)
      | null = null;
    const sentNative: unknown[] = [];

    (globalThis as Record<string, unknown>).chrome = {
      runtime: {
        lastError: undefined,
        onInstalled: { addListener: vi.fn() },
        onStartup: { addListener: vi.fn() },
        onMessage: {
          addListener: (
            cb: (
              msg: Record<string, unknown>,
              sender: unknown,
              sendResponse: (resp: unknown) => void,
            ) => boolean,
          ) => {
            messageListener = cb;
          },
        },
        sendNativeMessage: (
          _host: string,
          payload: unknown,
          cb?: (resp: unknown) => void,
        ) => {
          sentNative.push(payload);
          cb?.({
            ok: true,
            action: "enqueue",
            accepted: true,
            downloadId: "dl-ok",
          });
        },
      },
      storage: {
        local: {
          get: async (key: string) => ({ [key]: store.get(key) }),
          set: async (obj: Record<string, unknown>) => {
            for (const [k, v] of Object.entries(obj)) store.set(k, v);
          },
        },
      },
      downloads: {
        onCreated: { addListener: vi.fn() },
        cancel: vi.fn(),
        erase: vi.fn(),
      },
      cookies: { getAll: async () => [{ name: "SID", value: "secret" }] },
      contextMenus: {
        removeAll: vi.fn(),
        create: vi.fn(),
        onClicked: { addListener: vi.fn() },
      },
      action: {
        setBadgeText: vi.fn().mockResolvedValue(undefined),
        setBadgeBackgroundColor: vi.fn().mockResolvedValue(undefined),
      },
      alarms: { create: vi.fn(), onAlarm: { addListener: vi.fn() } },
    };

    const { registerExtensionListeners, clearCapturedMediaForTab } =
      await import("../../../extension/src/background");
    clearCapturedMediaForTab(77);
    store.set("dropdock_extension_state_v1", { ...DEFAULT_EXTENSION_STATE });
    registerExtensionListeners();

    await new Promise<void>((resolve) => {
      messageListener?.(
        {
          type: "cache_tab_media",
          tabId: 77,
          pageUrl: "https://www.youtube.com/watch?v=abc123",
          pageTitle: "Real Video Title",
          items: [parsedSigned],
        },
        {},
        () => resolve(),
      );
    });

    const cached = await new Promise<{ items: unknown[] }>((resolve) => {
      messageListener?.({ type: "get_tab_media", tabId: 77 }, {}, (resp) =>
        resolve(resp as { items: unknown[] }),
      );
    });
    expect(cached.items).toHaveLength(1);

    await new Promise<void>((resolve) => {
      messageListener?.(
        {
          type: "enqueue_url",
          url: parsedSigned?.url,
          filename: "Real Video Title [1080p].mp4",
          referer: "https://www.youtube.com/watch?v=abc123",
          mimeType: "video/mp4",
          fileSize: 80911999,
        },
        {},
        () => resolve(),
      );
    });
    expect(sentNative[0]).toMatchObject({
      type: "enqueue_browser_download",
      cookies: null,
      filename: "Real Video Title [1080p].mp4",
    });
  });

  it("supports Media Bridge HLS/DASH parsing, multi-frame popup collection, and webRequest.onCompleted relay", async () => {
    expect(
      detectVideoFormatFromUrl("https://cdn.example.com/hls/master.m3u8?tok=1"),
    ).toBe("hls");
    expect(
      detectVideoFormatFromUrl("https://cdn.example.com/dash/stream.mpd"),
    ).toBe("dash");
    expect(detectVideoFormatFromUrl("https://cdn.example.com/clip.mp4")).toBe(
      "direct",
    );
    expect(
      detectVideoFormatFromUrl("https://cdn.example.com/video/12345"),
    ).toBe("direct");
    expect(detectVideoFormatFromUrl("https://cdn.example.com/page.html")).toBe(
      "unknown",
    );

    expect(
      isAudioOnlyMediaUrl(
        "https://video.twimg.com/amplify_video/aud/128/clip.mp4",
      ),
    ).toBe(true);
    expect(
      isAudioOnlyMediaUrl(
        "https://video.twimg.com/amplify_video/vid/720/clip.mp4",
      ),
    ).toBe(false);

    const hlsMaster = `#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aac",NAME="English",URI="audio/index.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=1800000,RESOLUTION=1280x720,AUDIO="aac"
720p/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=4200000,RESOLUTION=1920x1080,AUDIO="aac"
1080p/index.m3u8
`;
    const levels = parseHlsMasterLevels(
      hlsMaster,
      "https://cdn.example.com/v/master.m3u8",
    );
    expect(levels).toHaveLength(2);
    expect(levels[0]).toMatchObject({
      height: 1080,
      uri: "https://cdn.example.com/v/1080p/index.m3u8",
      audioUri: "https://cdn.example.com/v/audio/index.m3u8",
    });

    const dashXml = `<MPD type="static"><Period><AdaptationSet><Representation width="1920" height="1080" bandwidth="5000000" mimeType="video/mp4" /></AdaptationSet></Period></MPD>`;
    const dash = parseDashMpdSummary(
      dashXml,
      "https://cdn.example.com/stream.mpd",
    );
    expect(dash.isLive).toBe(false);
    expect(dash.hasDrm).toBe(false);
    expect(dash.levels[0]?.height).toBe(1080);

    // Multi-frame query in popup.ts merges frame 0 and embedded iframe 42
    const tabsSendSpy = vi.fn(
      (
        _tabId: number,
        _msg: unknown,
        optionsOrCb?: unknown,
        maybeCb?: (res: unknown) => void,
      ): undefined => {
        const opts =
          typeof optionsOrCb === "object" && optionsOrCb !== null
            ? (optionsOrCb as { frameId?: number })
            : {};
        const cb =
          typeof optionsOrCb === "function"
            ? (optionsOrCb as (res: unknown) => void)
            : maybeCb;
        if (opts.frameId === 42) {
          cb?.({
            videos: [
              {
                url: "https://embed.example.com/hls/master.m3u8",
                label: "Iframe Stream",
                kind: "video",
                ext: "ts",
                format: "hls",
              },
            ],
          });
        } else {
          cb?.({ videos: [] });
        }
        return undefined;
      },
    );

    (globalThis as Record<string, unknown>).chrome = {
      runtime: { lastError: undefined },
      webNavigation: {
        getAllFrames: (
          _details: { tabId: number },
          cb?: (frames: Array<{ frameId: number }>) => void,
        ) => {
          cb?.([{ frameId: 0 }, { frameId: 42 }]);
          return undefined;
        },
      },
      tabs: {
        sendMessage: tabsSendSpy,
      },
    };

    const { collectActiveTabMedia } = await import(
      "../../../extension/src/popup"
    );
    const collected = await collectActiveTabMedia(
      5,
      "https://site.example.org/watch/ep1",
    );
    expect(collected.items).toHaveLength(1);
    expect(collected.items[0]?.url).toBe(
      "https://embed.example.com/hls/master.m3u8",
    );
    expect(tabsSendSpy).toHaveBeenCalledTimes(2);
  });
});
