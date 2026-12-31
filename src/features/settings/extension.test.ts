import { afterEach, describe, expect, it, vi } from "vitest";
import {
  DEFAULT_EXTENSION_STATE,
  isDomainExcluded,
  isHttpDownloadUrl,
  NATIVE_HOST_NAME,
  normalizeDomain,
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
      setTimeout(resolve, 350);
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
      setTimeout(resolve, 350);
    });
    expect(suggested).toBe(true);
    expect(cancelSpy).not.toHaveBeenCalled();
  });

  it("matches excluded domains cleanly across subdomains and referer URLs", () => {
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
      setTimeout(resolve, 350);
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
      setTimeout(resolve, 350);
    });
    expect(suggestedBypassed).toBe(true);
    expect(cancelSpy).not.toHaveBeenCalled();
  });

  it("consumes runtime.lastError cleanly in popup message helper", async () => {
    let lastErrorChecked = false;
    let activeError: { message: string } | undefined;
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
    };
    (globalThis as Record<string, unknown>).chrome = fakeChrome;

    const { sendPopupMessage } = await import("../../../extension/src/popup");

    lastErrorChecked = false;
    const state = await sendPopupMessage({ type: "ping_host" }, 0);
    expect(state).toEqual(DEFAULT_EXTENSION_STATE);
    expect(lastErrorChecked).toBe(true);
    expect(runtimeSendSpy).toHaveBeenCalledTimes(1);
  });

  it("handles enqueue_video_url with force=true and reports errors cleanly", async () => {
    const store = new Map<string, unknown>();
    let messageListener:
      | ((
          msg: Record<string, unknown>,
          sender: unknown,
          sendResponse: (resp: unknown) => void,
        ) => boolean)
      | null = null;
    const sentNative: unknown[] = [];
    let hostOnline = true;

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
          const rt = (
            (globalThis as Record<string, unknown>).chrome as {
              runtime: { lastError?: { message: string } };
            }
          ).runtime;
          if (!hostOnline) {
            rt.lastError = { message: "Native host offline" };
            cb?.(undefined);
            return;
          }
          rt.lastError = undefined;
          cb?.({
            ok: true,
            action: "enqueue",
            accepted: true,
            downloadId: "vid-1",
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
    };

    const { registerExtensionListeners } = await import(
      "../../../extension/src/background"
    );
    store.set("dropdock_extension_state_v1", {
      ...DEFAULT_EXTENSION_STATE,
      enabled: false,
      excludedDomains: ["youtube.com"],
    });
    registerExtensionListeners();

    const okResp = await new Promise<{ ok: boolean; error?: string }>(
      (resolve) => {
        messageListener?.(
          {
            type: "enqueue_video_url",
            url: "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            title: "Me at the zoo",
          },
          {},
          (resp) => resolve(resp as { ok: boolean; error?: string }),
        );
      },
    );
    expect(okResp).toEqual({ ok: true });
    expect(sentNative[0]).toMatchObject({
      type: "enqueue_browser_download",
      url: "https://www.youtube.com/watch?v=jNQXAC9IVRw",
      filename: "Me at the zoo",
      force: true,
      source: "floating-video-button",
    });

    const invalidResp = await new Promise<{ ok: boolean; error?: string }>(
      (resolve) => {
        messageListener?.(
          {
            type: "enqueue_video_url",
            url: "blob:https://www.youtube.com/abc",
            title: "Bad URL",
          },
          {},
          (resp) => resolve(resp as { ok: boolean; error?: string }),
        );
      },
    );
    expect(invalidResp.ok).toBe(false);
    expect(invalidResp.error).toBeTruthy();

    hostOnline = false;
    const offlineResp = await new Promise<{ ok: boolean; error?: string }>(
      (resolve) => {
        messageListener?.(
          {
            type: "enqueue_video_url",
            url: "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            title: "Me at the zoo",
          },
          {},
          (resp) => resolve(resp as { ok: boolean; error?: string }),
        );
      },
    );
    expect(offlineResp.ok).toBe(false);
    expect(offlineResp.error).toContain("Native host offline");

    // Post-accept UI badge errors must never report Failed back to the YouTube button
    hostOnline = true;
    const chromeApi = (globalThis as Record<string, unknown>).chrome as {
      action: { setBadgeText: ReturnType<typeof vi.fn> };
    };
    chromeApi.action.setBadgeText = vi
      .fn()
      .mockRejectedValue(new Error("badge unavailable"));
    const resilientOkResp = await new Promise<{ ok: boolean; error?: string }>(
      (resolve) => {
        messageListener?.(
          {
            type: "enqueue_video_url",
            url: "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            title: "Me at the zoo",
          },
          { url: "https://www.youtube.com/watch?v=jNQXAC9IVRw" },
          (resp) => resolve(resp as { ok: boolean; error?: string }),
        );
      },
    );
    expect(resilientOkResp).toEqual({ ok: true });
  });
});
