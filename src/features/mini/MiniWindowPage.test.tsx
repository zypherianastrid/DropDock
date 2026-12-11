import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { I18nextProvider } from "react-i18next";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { i18n, initI18n, setAppLocale } from "../../app/i18n";
import type { DownloadItem_Serialize } from "../../lib/bindings";
import * as tauriWindow from "../../lib/tauri";
import { useAppStore } from "../../stores/appStore";
import { ToastRegion } from "../../ui";
import { MiniWindowPage } from "./MiniWindowPage";

function makeCompletedDownload(
  overrides: Partial<DownloadItem_Serialize> = {},
): DownloadItem_Serialize {
  return {
    id: "dl-completed-1",
    libraryId: "default",
    url: "https://cdn.example.org/releases/dropdock-setup.exe",
    finalUrl: null,
    filename: "dropdock-setup.exe",
    savePath:
      "C:\\Users\\DropDock\\Downloads\\Applications\\dropdock-setup.exe",
    tempPath: null,
    category: "applications",
    status: "completed",
    totalBytes: 24_500_000,
    downloadedBytes: 24_500_000,
    speedBytesPerSec: 0,
    resumable: true,
    etag: null,
    lastModified: null,
    mimeType: "application/vnd.microsoft.portable-executable",
    referrer: null,
    userAgent: null,
    headersJson: "{}",
    expectedSha256: null,
    verifiedHash: null,
    integrityStatus: "sha256Verified",
    errorMessage: null,
    priority: 0,
    maxConnections: 8,
    scheduledFor: null,
    completedAt: Date.now(),
    createdAt: Date.now() - 4000,
    updatedAt: Date.now(),
    sourceKind: "http",
    torrentInfoHash: null,
    torrentFilesJson: null,
    ...overrides,
  };
}

describe("MiniWindowPage transitions & Explorer auto-close", () => {
  beforeAll(async () => {
    MotionGlobalConfig.skipAnimations = true;
    await initI18n();
  });

  afterEach(async () => {
    cleanup();
    vi.restoreAllMocks();
    window.location.hash = "";
    useAppStore.setState({ downloads: [] });
    await setAppLocale("en-US");
  });

  function renderCompletedMiniWindow(overrides?: {
    openDownloadFile?: (id: string) => Promise<void>;
    openDownloadFolder?: (opts: { id?: string | null }) => Promise<void>;
    dismissMiniWindow?: () => Promise<void>;
  }) {
    const item = makeCompletedDownload();
    const openDownloadFile =
      overrides?.openDownloadFile ?? vi.fn().mockResolvedValue(undefined);
    const openDownloadFolder =
      overrides?.openDownloadFolder ?? vi.fn().mockResolvedValue(undefined);
    const dismissMiniWindow =
      overrides?.dismissMiniWindow ?? vi.fn().mockResolvedValue(undefined);

    useAppStore.setState({
      downloads: [item],
      openDownloadFile,
      openDownloadFolder,
      dismissMiniWindow,
    });
    window.location.hash = `#/mini?mode=completed&downloadId=${item.id}`;

    const view = render(
      <I18nextProvider i18n={i18n}>
        <MiniWindowPage />
        <ToastRegion />
      </I18nextProvider>,
    );

    return {
      ...view,
      item,
      openDownloadFile,
      openDownloadFolder,
      dismissMiniWindow,
    };
  }

  it("renders smooth mini-window shell with open transition phase", async () => {
    renderCompletedMiniWindow();

    await waitFor(() => {
      expect(screen.getByText("dropdock-setup.exe")).toBeTruthy();
    });

    const shell = screen.getByTestId("mini-window-shell");
    expect(shell.getAttribute("data-mini-phase")).toBe("open");
    expect(shell.className).toContain("dd-mini-shell");
    expect(shell.className).not.toContain("transition-all");
  });

  it("automatically closes the mini window after opening the file in File Explorer (Open Folder)", async () => {
    const { item, openDownloadFolder, dismissMiniWindow } =
      renderCompletedMiniWindow();

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Open Folder" })).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Open Folder" }));

    await waitFor(() => {
      expect(openDownloadFolder).toHaveBeenCalledWith({ id: item.id });
      expect(dismissMiniWindow).toHaveBeenCalledTimes(1);
    });
  });

  it("automatically closes the mini window after clicking Open File", async () => {
    const { item, openDownloadFile, dismissMiniWindow } =
      renderCompletedMiniWindow();

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Open File" })).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Open File" }));

    await waitFor(() => {
      expect(openDownloadFile).toHaveBeenCalledWith(item.id);
      expect(dismissMiniWindow).toHaveBeenCalledTimes(1);
    });
  });

  it("keeps the mini window open and shows error toast if opening folder fails", async () => {
    const openDownloadFolder = vi
      .fn()
      .mockRejectedValue(new Error("File no longer exists"));
    const dismissMiniWindow = vi.fn().mockResolvedValue(undefined);

    renderCompletedMiniWindow({ openDownloadFolder, dismissMiniWindow });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Open Folder" })).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Open Folder" }));

    await waitFor(() => {
      expect(screen.getByText("File no longer exists")).toBeTruthy();
    });
    expect(dismissMiniWindow).not.toHaveBeenCalled();
  });

  it("minimizes to the taskbar without dismissing when clicking the minimize button", async () => {
    const minimizeSpy = vi
      .spyOn(tauriWindow, "minimizeWindow")
      .mockResolvedValue(undefined);
    const { dismissMiniWindow } = renderCompletedMiniWindow();

    await waitFor(() => {
      expect(screen.getByLabelText("Minimize window")).toBeTruthy();
    });

    fireEvent.click(screen.getByLabelText("Minimize window"));

    await waitFor(() => {
      expect(minimizeSpy).toHaveBeenCalledTimes(1);
    });
    expect(dismissMiniWindow).not.toHaveBeenCalled();
    expect(
      screen.getByTestId("mini-window-shell").getAttribute("data-mini-phase"),
    ).toBe("open");
  });

  it("hides outer progress scrollbar, keeps inner segment scrollbar, and includes bottom padding", async () => {
    const activeItem = makeCompletedDownload({
      id: "dl-progress-1",
      filename: "Otakudesu.io_KNMT.S2--10_1080p.mp4",
      status: "failed",
      downloadedBytes: 123_000,
      totalBytes: 230_659_305,
      errorMessage: "io error: HTTP error status 403: Forbidden",
      integrityStatus: "none",
      completedAt: null,
    });
    useAppStore.setState({
      downloads: [activeItem],
      dismissMiniWindow: vi.fn().mockResolvedValue(undefined),
    });
    window.location.hash = `#/mini?mode=progress&downloadId=${activeItem.id}`;

    render(
      <I18nextProvider i18n={i18n}>
        <MiniWindowPage />
        <ToastRegion />
      </I18nextProvider>,
    );

    await waitFor(() => {
      expect(screen.getByTestId("mini-progress-body")).toBeTruthy();
    });

    const body = screen.getByTestId("mini-progress-body");
    expect(body.className).toContain("overflow-hidden");
    expect(body.className).not.toContain("overflow-auto");
    expect(body.className).toContain("pb-gutter-xl");

    const segSection = screen.getByLabelText("Segment Connections");
    expect(segSection.className).not.toContain("flex-1");
    expect(segSection.className).toContain("flex-initial");
    expect(segSection.className).toContain("pb-2");

    const brandCluster = screen.getByTestId("mini-header-brand");
    expect(brandCluster.className).toContain("pointer-events-none");
  });

  it("resets closing phase back to open immediately when window becomes visible again", async () => {
    const dismissMiniWindow = vi
      .fn()
      .mockImplementation(() => new Promise<void>(() => {}));
    renderCompletedMiniWindow({ dismissMiniWindow });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Done" })).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    const shell = screen.getByTestId("mini-window-shell");
    expect(shell.getAttribute("data-mini-phase")).toBe("closing");

    // Simulate OS window becoming visible/focused again while dismissMiniWindow is still pending
    Object.defineProperty(document, "hidden", {
      configurable: true,
      get: () => false,
    });
    document.dispatchEvent(new Event("visibilitychange"));

    await waitFor(
      () => {
        expect(shell.getAttribute("data-mini-phase")).toBe("open");
      },
      { timeout: 250 },
    );
  });

  it("renders Save To, Browse, and Category below Speed Monitor and Enter button left of Pause/Resume in Progress view", async () => {
    const activeItem = makeCompletedDownload({
      id: "dl-progress-controls",
      filename: "Forza_Horizon_4.rar",
      savePath:
        "C:\\Users\\DropDock\\Downloads\\Compressed\\Forza_Horizon_4.rar",
      category: "compressed",
      status: "downloading",
      downloadedBytes: 18_300_000,
      totalBytes: 500_000_000,
      integrityStatus: "none",
      completedAt: null,
    });
    const openDownloadFolder = vi.fn().mockResolvedValue(undefined);
    const pickFolder = vi.fn().mockResolvedValue("D:\\Games\\Repacks");
    const updateDownloadDestination = vi.fn().mockResolvedValue({
      ...activeItem,
      category: "media",
      savePath: "D:\\Games\\Repacks\\Forza_Horizon_4.rar",
    });

    useAppStore.setState({
      downloads: [activeItem],
      openDownloadFolder,
      pickFolder,
      updateDownloadDestination,
      dismissMiniWindow: vi.fn().mockResolvedValue(undefined),
    } as Partial<ReturnType<typeof useAppStore.getState>>);
    window.location.hash = `#/mini?mode=progress&downloadId=${activeItem.id}`;

    render(
      <I18nextProvider i18n={i18n}>
        <MiniWindowPage />
        <ToastRegion />
      </I18nextProvider>,
    );

    await waitFor(() => {
      expect(screen.getByTestId("mini-speed-monitor")).toBeTruthy();
    });

    const speedMonitor = screen.getByTestId("mini-speed-monitor");
    const destBar = screen.getByTestId("mini-destination-bar");
    expect(
      Boolean(
        speedMonitor.compareDocumentPosition(destBar) &
          Node.DOCUMENT_POSITION_FOLLOWING,
      ),
    ).toBe(true);

    const saveToBtn = screen.getByTestId("mini-save-to-btn");
    const browseBtn = screen.getByTestId("mini-browse-btn");
    const categoryTrigger = screen.getByLabelText("Category");

    expect(
      Boolean(
        saveToBtn.compareDocumentPosition(browseBtn) &
          Node.DOCUMENT_POSITION_FOLLOWING,
      ),
    ).toBe(true);
    expect(
      Boolean(
        browseBtn.compareDocumentPosition(categoryTrigger) &
          Node.DOCUMENT_POSITION_FOLLOWING,
      ),
    ).toBe(true);

    // Enter button sits directly to the left of Pause/Resume button
    const enterBtn = screen.getByTestId("mini-enter-main-btn");
    const pauseBtn = screen.getByRole("button", { name: "Pause" });
    const speedBtn = screen.getByRole("button", { name: "Speed limit" });
    expect(
      Boolean(
        enterBtn.compareDocumentPosition(pauseBtn) &
          Node.DOCUMENT_POSITION_FOLLOWING,
      ),
    ).toBe(true);

    // Ensure Save To folder, Browse, Enter, and Speed Limit icons are 20px (w-5 h-5) inside uniform w-9 h-8 icon controls
    expect(saveToBtn.querySelector("svg")?.getAttribute("class")).toContain(
      "w-5 h-5",
    );
    expect(browseBtn.className).toContain("w-9");
    expect(browseBtn.querySelector("svg")?.getAttribute("class")).toContain(
      "w-5 h-5",
    );
    expect(enterBtn.className).toContain("w-9");
    expect(enterBtn.querySelector("svg")?.getAttribute("class")).toContain(
      "w-5 h-5",
    );
    expect(speedBtn.className).toContain("w-9");
    expect(speedBtn.querySelector("svg")?.getAttribute("class")).toContain(
      "w-5 h-5",
    );

    // Save To click reveals current destination folder without closing mini window
    fireEvent.click(saveToBtn);
    await waitFor(() => {
      expect(openDownloadFolder).toHaveBeenCalledWith({ id: activeItem.id });
    });

    // Browse icon picks folder and updates download destination
    fireEvent.click(browseBtn);
    await waitFor(() => {
      expect(pickFolder).toHaveBeenCalled();
      expect(updateDownloadDestination).toHaveBeenCalledWith(
        activeItem.id,
        "compressed",
        "D:\\Games\\Repacks",
      );
    });
  });

  it("renders Enter button left of Open Folder / Open File in Completed view and opens main view", async () => {
    const dismissMiniWindow = vi.fn().mockResolvedValue(undefined);
    renderCompletedMiniWindow({ dismissMiniWindow });

    await waitFor(() => {
      expect(screen.getByTestId("mini-enter-main-btn")).toBeTruthy();
    });

    const enterBtn = screen.getByTestId("mini-enter-main-btn");
    const doneBtn = screen.getByRole("button", { name: "Done" });
    const openFolderBtn = screen.getByRole("button", { name: "Open Folder" });
    const openFileBtn = screen.getByRole("button", { name: "Open File" });
    const integrityBadge = screen
      .getByText("SHA-256 Verified")
      .closest("span.inline-flex");
    expect(integrityBadge?.className).toContain("whitespace-nowrap");
    expect(integrityBadge?.className).toContain("py-1.5");
    expect(doneBtn.className).toContain("h-8");
    expect(enterBtn.className).toContain("h-8");
    expect(enterBtn.className).toContain("w-9");
    expect(openFolderBtn.className).toContain("h-8");
    expect(openFileBtn.className).toContain("h-8");
    expect(enterBtn.querySelector("svg")?.getAttribute("class")).toContain(
      "w-5 h-5",
    );
    expect(
      Boolean(
        enterBtn.compareDocumentPosition(openFolderBtn) &
          Node.DOCUMENT_POSITION_FOLLOWING,
      ),
    ).toBe(true);

    fireEvent.click(enterBtn);
    await waitFor(() => {
      expect(window.location.hash).toBe("#/downloads/dl-completed-1");
    });
  });
});
