import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { memoryLocation } from "wouter/memory-location";
import { App } from "../../app/App";
import { initI18n, setAppLocale } from "../../app/i18n";
import type {
  DownloadItem_Serialize,
  SegmentItem_Serialize,
  TorrentLiveStats,
} from "../../lib/bindings";
import { useAppStore } from "../../stores/appStore";

const PREVIEW_STATE_KEY = "dropdock-preview-engine-v1";

function seedPreviewDownloads(
  downloads: DownloadItem_Serialize[],
  segments: Record<string, SegmentItem_Serialize[]> = {},
  torrentStats: Record<string, TorrentLiveStats> = {},
) {
  const now = Date.now();
  const payload = {
    libraries: [
      {
        id: "default",
        name: "Personal Downloads",
        rootDir: "C:\\Users\\DropDock\\Downloads",
        isDefault: true,
        createdAt: now,
        updatedAt: now,
      },
    ],
    settings: {
      activeLibraryId: "default",
      startAtLogin: false,
      runInBackground: true,
      automaticUpdates: true,
      clipboardMonitoring: true,
      defaultDownloadBehavior: "startImmediately",
      askWhereToSave: false,
      desktopNotifications: true,
      playSoundOnComplete: true,
      theme: "system",
      language: "en-US",
      showSpeedInTray: true,
      speedLimitKbps: null,
      adaptiveThrottling: false,
      adaptiveThrottlePercent: 25,
      connectionsPerDownload: 8,
      simultaneousDownloads: 3,
      totalConnections: 24,
      autoRetryFailedSegments: true,
      proxyMode: "system",
      proxyHost: "",
      proxyPort: 8080,
      proxyUsername: null,
      proxyPassword: null,
      scheduleWindowEnabled: true,
      scheduleStartTime: "00:00",
      scheduleStopTime: "06:00",
      scheduleActiveDays: ["mon", "tue", "wed", "thu", "fri", "sat", "sun"],
      onQueueCompletion: "doNothing",
      pauseOnBatteryPower: false,
      interceptBrowserDownloads: true,
      minimumInterceptSizeKb: 1024,
      autoVerifySha256: true,
      tempCachePath: "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\cache",
    },
    downloads,
    segments,
    torrentStats,
    rules: [],
    history: [],
  };
  window.localStorage.setItem(PREVIEW_STATE_KEY, JSON.stringify(payload));
}

function makeDownloadItem(
  overrides: Partial<DownloadItem_Serialize> & { id: string; filename: string },
): DownloadItem_Serialize {
  const now = Date.now();
  return {
    libraryId: "default",
    url: `https://mirror.example.org/files/${overrides.filename}`,
    finalUrl: null,
    savePath: `C:\\Users\\DropDock\\Downloads\\${overrides.filename}`,
    tempPath: null,
    category: "others",
    status: "downloading",
    totalBytes: 100 * 1024 * 1024,
    downloadedBytes: 50 * 1024 * 1024,
    speedBytesPerSec: 10 * 1024 * 1024,
    resumable: true,
    etag: '"v1"',
    lastModified: null,
    mimeType: "application/octet-stream",
    referrer: null,
    userAgent: null,
    headersJson: "{}",
    expectedSha256: null,
    verifiedHash: null,
    integrityStatus: "none",
    errorMessage: null,
    priority: 0,
    maxConnections: 8,
    scheduledFor: null,
    completedAt: null,
    createdAt: now,
    updatedAt: now,
    ...overrides,
  };
}

describe("Downloads, Categories & Detail Pages", () => {
  beforeAll(async () => {
    MotionGlobalConfig.skipAnimations = true;
    await initI18n();
  });

  afterEach(async () => {
    cleanup();
    window.localStorage.clear();
    useAppStore.setState({
      initialized: false,
      searchQuery: "",
      downloads: [],
    });
    await setAppLocale("en-US");
  });

  it("renders active transfers, excludes failed items from active count badge, and supports retry/pause/search", async () => {
    seedPreviewDownloads([
      makeDownloadItem({
        id: "dl-1",
        filename: "ubuntu-desktop-amd64.iso",
        category: "applications",
        status: "downloading",
        downloadedBytes: 1500 * 1024 * 1024,
        totalBytes: 4000 * 1024 * 1024,
        speedBytesPerSec: 25 * 1024 * 1024,
      }),
      makeDownloadItem({
        id: "dl-2",
        filename: "broken-archive.zip",
        category: "compressed",
        status: "failed",
        downloadedBytes: 10 * 1024 * 1024,
        totalBytes: 50 * 1024 * 1024,
        speedBytesPerSec: 0,
        errorMessage: "HTTP 503 Service Unavailable",
      }),
      makeDownloadItem({
        id: "dl-3",
        filename: "architecture-spec.pdf",
        category: "documents",
        status: "completed",
        downloadedBytes: 12 * 1024 * 1024,
        totalBytes: 12 * 1024 * 1024,
        speedBytesPerSec: 0,
        integrityStatus: "sha256Verified",
      }),
    ]);

    const { hook } = memoryLocation({ path: "/active", record: true });
    render(<App locationHook={hook} />);

    await waitFor(() => {
      expect(screen.getByText("ubuntu-desktop-amd64.iso")).toBeTruthy();
    });

    // Active badge counts only active transfers (1), excluding failed (1) and completed (1)
    expect(screen.getByText("1 active")).toBeTruthy();
    expect(screen.getByText("broken-archive.zip")).toBeTruthy();
    expect(screen.getByText(/HTTP 503 Service Unavailable/)).toBeTruthy();

    // Retry failed download promotes it to downloading and increases active count to 2
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => {
      expect(screen.getByText("2 active")).toBeTruthy();
    });

    // Live Fuse.js search in title bar filters visible queue cleanly
    const searchInput = screen.getByRole("searchbox");
    fireEvent.change(searchInput, { target: { value: "ubuntu" } });
    await waitFor(() => {
      expect(screen.getByText("ubuntu-desktop-amd64.iso")).toBeTruthy();
      expect(screen.queryByText("broken-archive.zip")).toBeNull();
    });
  });

  it("filters category pages, completed verification labels, and download detail segments", async () => {
    seedPreviewDownloads(
      [
        makeDownloadItem({
          id: "dl-doc",
          filename: "quarterly-report.pdf",
          category: "documents",
          status: "completed",
          downloadedBytes: 4 * 1024 * 1024,
          totalBytes: 4 * 1024 * 1024,
          speedBytesPerSec: 0,
          integrityStatus: "sha256Verified",
        }),
        makeDownloadItem({
          id: "dl-zip",
          filename: "sdk-bundle.zip",
          category: "compressed",
          status: "downloading",
          downloadedBytes: 40 * 1024 * 1024,
          totalBytes: 80 * 1024 * 1024,
          speedBytesPerSec: 8 * 1024 * 1024,
          maxConnections: 4,
          mimeType: "application/zip",
        }),
      ],
      {
        "dl-zip": [
          {
            id: 1,
            downloadId: "dl-zip",
            segmentIndex: 0,
            startByte: 0,
            endByte: 20 * 1024 * 1024 - 1,
            downloadedBytes: 20 * 1024 * 1024,
            status: "completed",
            speedBytesPerSec: 0,
            errorMessage: null,
          },
          {
            id: 2,
            downloadId: "dl-zip",
            segmentIndex: 1,
            startByte: 20 * 1024 * 1024,
            endByte: 40 * 1024 * 1024 - 1,
            downloadedBytes: 12 * 1024 * 1024,
            status: "active",
            speedBytesPerSec: 4 * 1024 * 1024,
            errorMessage: null,
          },
        ],
      },
    );

    const { hook } = memoryLocation({
      path: "/categories/documents",
      record: true,
    });
    render(<App locationHook={hook} />);

    await waitFor(() => {
      expect(screen.getByText("quarterly-report.pdf")).toBeTruthy();
    });
    expect(screen.queryByText("sdk-bundle.zip")).toBeNull();

    // Navigate directly to Completed page
    fireEvent.click(screen.getByRole("button", { name: /^Completed/i }));
    await waitFor(() => {
      expect(screen.getByText("SHA-256 Verified")).toBeTruthy();
    });

    // Navigate to Detail view for sdk-bundle.zip via Properties action
    fireEvent.click(screen.getByRole("button", { name: /^All Downloads/i }));
    await waitFor(() => {
      expect(screen.getByText("sdk-bundle.zip")).toBeTruthy();
    });
    fireEvent.click(
      screen.getByRole("button", { name: "Properties sdk-bundle.zip" }),
    );

    await waitFor(() => {
      expect(screen.getByText("Segment Connections")).toBeTruthy();
      expect(screen.getByText("#01")).toBeTruthy();
      expect(screen.getByText("#02")).toBeTruthy();
      expect(screen.getByText("Pause Transfer")).toBeTruthy();
    });
  });

  it("renders 5,000 virtualized rows without blocking or dumping all rows to DOM", async () => {
    const bulk: DownloadItem_Serialize[] = Array.from(
      { length: 5000 },
      (_, idx) =>
        makeDownloadItem({
          id: `bulk-${idx}`,
          filename: `dataset-part-${String(idx).padStart(4, "0")}.tar.zst`,
          category: "compressed",
          status: "paused",
          downloadedBytes: 5 * 1024 * 1024,
          totalBytes: 100 * 1024 * 1024,
          speedBytesPerSec: 0,
        }),
    );
    seedPreviewDownloads(bulk);

    const { hook } = memoryLocation({ path: "/all", record: true });
    render(<App locationHook={hook} />);

    await waitFor(() => {
      expect(screen.getByText("5,000 items")).toBeTruthy();
    });
    // Virtualizer should mount at least some rows without mounting all 5,000 rows simultaneously
    const renderedRows = document.querySelectorAll('[role="row"]');
    expect(renderedRows.length).toBeLessThan(150);
  }, 15000);

  it("wires per-download speed limit controls on detail view and global quick speed limiter + adaptive badge in header", async () => {
    seedPreviewDownloads([
      makeDownloadItem({
        id: "dl-zip",
        filename: "sdk-bundle.zip",
        category: "compressed",
        status: "downloading",
      }),
    ]);

    const { hook } = memoryLocation({
      path: "/downloads/dl-zip",
      record: true,
    });
    render(<App locationHook={hook} />);

    await waitFor(() => {
      expect(screen.getByText("Segment Connections")).toBeTruthy();
    });

    // Trigger adaptive voice throttle badge in shell header
    useAppStore.setState({ adaptiveThrottleActive: true });
    await waitFor(() => {
      expect(screen.getByText("Voice throttle")).toBeTruthy();
    });

    // Global Quick Speed Limiter popover in top header
    const quickTrigger = screen.getByRole("button", {
      name: /Quick speed limit/i,
    });
    fireEvent.click(quickTrigger);

    const preset1Mb = await screen.findByRole("button", { name: "1 MB/s" });
    fireEvent.click(preset1Mb);

    await waitFor(() => {
      expect(useAppStore.getState().settings.speedLimitKbps).toBe(1024);
    });

    // Per-download speed limit control in detail card
    const perFileInput = screen.getByLabelText("Transfer Speed Limit (KB/s)");
    fireEvent.change(perFileInput, { target: { value: "512" } });
    fireEvent.click(screen.getByRole("button", { name: "Apply Limit" }));

    await waitFor(() => {
      expect(useAppStore.getState().downloadSpeedLimits["dl-zip"]).toBe(512);
    });
  });

  it("refreshes an expired download URL while preserving existing progress", async () => {
    seedPreviewDownloads([
      makeDownloadItem({
        id: "dl-expired",
        filename: "installer-v2.exe",
        category: "applications",
        status: "failed",
        downloadedBytes: 25 * 1024 * 1024,
        totalBytes: 100 * 1024 * 1024,
        errorMessage: "HTTP 403 Forbidden",
      }),
    ]);

    const { hook } = memoryLocation({
      path: "/downloads/dl-expired",
      record: true,
    });
    render(<App locationHook={hook} />);

    const refreshBtn = await screen.findByRole("button", {
      name: "Refresh Address",
    });
    fireEvent.click(refreshBtn);

    const newUrlInput = await screen.findByLabelText("New Download URL");
    fireEvent.change(newUrlInput, {
      target: {
        value:
          "https://cdn-fresh.example.org/files/installer-v2.exe?token=fresh",
      },
    });
    fireEvent.click(screen.getByRole("button", { name: "Update & Resume" }));

    await waitFor(() => {
      const updated = useAppStore
        .getState()
        .downloads.find((d) => d.id === "dl-expired");
      expect(updated?.url).toBe(
        "https://cdn-fresh.example.org/files/installer-v2.exe?token=fresh",
      );
      expect(updated?.downloadedBytes).toBe(25 * 1024 * 1024);
      expect(updated?.errorMessage).toBeNull();
    });
  });

  it("renders speed history chart, torrent file checklist, and CSV/JSON completed history export", async () => {
    const sampleTorrentFiles = [
      {
        index: 0,
        path: "ubuntu-24.04.iso",
        sizeBytes: 1_572_864_000,
        selected: true,
      },
      { index: 1, path: "README.txt", sizeBytes: 4096, selected: true },
    ];
    seedPreviewDownloads(
      [
        makeDownloadItem({
          id: "dl-torrent-1",
          filename: "ubuntu-24.04",
          category: "applications",
          status: "downloading",
          downloadedBytes: 512 * 1024 * 1024,
          totalBytes: 1_572_864_000,
          speedBytesPerSec: 3_145_728,
          sourceKind: "torrent",
          torrentInfoHash: "cab507494d02ebb1178b38f2e9d7be299c86b862",
          torrentFilesJson: JSON.stringify(sampleTorrentFiles),
        }),
        makeDownloadItem({
          id: "dl-done-export",
          filename: 'report, "q4".pdf',
          category: "documents",
          status: "completed",
          downloadedBytes: 2048,
          totalBytes: 2048,
          speedBytesPerSec: 0,
          integrityStatus: "completed",
          completedAt: Date.now(),
        }),
      ],
      {},
      {
        "dl-torrent-1": {
          infoHash: "cab507494d02ebb1178b38f2e9d7be299c86b862",
          peersConnected: 12,
          seeders: 5,
          uploadSpeedBytesPerSec: 32_768,
          uploadedBytes: 1_048_576,
          seeding: false,
          files: sampleTorrentFiles,
        },
      },
    );
    useAppStore.setState({
      aggregateSpeedHistory: [524_288, 1_048_576, 3_145_728],
      downloadSpeedHistory: {
        "dl-torrent-1": [524_288, 1_572_864, 3_145_728],
      },
    });

    const { hook } = memoryLocation({ path: "/active", record: true });
    render(<App locationHook={hook} />);

    // Speed history chart & Torrent badge on Active view
    await waitFor(() => {
      expect(screen.getByTestId("speed-history-chart")).toBeTruthy();
      expect(screen.getByText("Torrent")).toBeTruthy();
    });

    // Navigate to Completed view & verify Export History menu trigger + CSV/JSON exports
    fireEvent.click(screen.getByRole("button", { name: /^Completed/i }));
    const exportBtn = await screen.findByRole("button", {
      name: "Export History",
    });
    expect((exportBtn as HTMLButtonElement).disabled).toBe(false);
    expect(exportBtn.getAttribute("aria-haspopup")).toBe("true");

    const csvReport = await useAppStore.getState().exportHistoryReport("csv");
    expect(csvReport.content).toContain('"report, ""q4"".pdf"');

    const jsonReport = await useAppStore.getState().exportHistoryReport("json");
    const parsedJson = JSON.parse(jsonReport.content) as Array<{
      filename: string;
    }>;
    expect(parsedJson.some((r) => r.filename === 'report, "q4".pdf')).toBe(
      true,
    );

    // Navigate to Torrent detail view & toggle selective file checklist
    fireEvent.click(screen.getByRole("button", { name: /^Active/i }));
    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: "Active Downloads" }),
      ).toBeTruthy();
    });
    const propsBtn = await screen.findByRole("button", {
      name: "Properties ubuntu-24.04",
    });
    fireEvent.pointerDown(propsBtn);
    fireEvent.pointerUp(propsBtn);
    fireEvent.click(propsBtn);

    await waitFor(
      () => {
        expect(screen.getByText("Torrent Files")).toBeTruthy();
        expect(screen.getByText("12 peers · 5 seeds")).toBeTruthy();
      },
      { timeout: 3000 },
    );
    const readmeCheck = screen.getByRole("checkbox", { name: /README\.txt/i });
    fireEvent.click(readmeCheck);
    fireEvent.click(
      screen.getByRole("button", { name: "Apply File Selection" }),
    );

    await waitFor(() => {
      expect(screen.getByText("Updated torrent file selection")).toBeTruthy();
    });
  });

  it("returns from detail view to originating tab (Completed & Detail Files) and displays Detail Files table cleanly", async () => {
    seedPreviewDownloads([
      makeDownloadItem({
        id: "dl-exe-done",
        filename: "MuMu_6.0.6_14Ki7zIC.exe",
        category: "applications",
        mimeType: "application/x-msdownload",
        status: "completed",
        downloadedBytes: 6 * 1024 * 1024,
        totalBytes: 6 * 1024 * 1024,
        speedBytesPerSec: 0,
        integrityStatus: "sha256Verified",
        verifiedHash:
          "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789",
        completedAt: Date.now(),
      }),
      makeDownloadItem({
        id: "dl-mkv-paused",
        filename: "Kuramanime-720p.mkv",
        category: "media",
        mimeType: "video/x-matroska",
        status: "paused",
        downloadedBytes: 50 * 1024 * 1024,
        totalBytes: 166 * 1024 * 1024,
      }),
    ]);

    const { hook } = memoryLocation({ path: "/completed", record: true });
    render(<App locationHook={hook} />);

    // Completed view shows full file type pill and zero action-column shadow
    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: "Completed Downloads" }),
      ).toBeTruthy();
      expect(screen.getByText("Windows Application (.exe)")).toBeTruthy();
    });
    const completedPropsBtn = screen.getByRole("button", {
      name: "Properties MuMu_6.0.6_14Ki7zIC.exe",
    });
    const actionsCell = completedPropsBtn.closest("td");
    expect(actionsCell?.className).not.toContain("shadow-");

    // Hover on icon-only button shows Tooltip after delay
    fireEvent.pointerMove(document.body, { pointerType: "mouse" });
    fireEvent.pointerOver(completedPropsBtn, { pointerType: "mouse" });
    fireEvent.pointerEnter(completedPropsBtn, { pointerType: "mouse" });
    await waitFor(
      () => {
        expect(screen.getByRole("tooltip").textContent).toContain("Properties");
      },
      { timeout: 1500 },
    );

    // Open Detail view from Completed and verify Back returns to Completed
    fireEvent.pointerDown(completedPropsBtn);
    fireEvent.pointerUp(completedPropsBtn);
    fireEvent.click(completedPropsBtn);

    await waitFor(() => {
      expect(screen.getByText("Source & Integrity Metadata")).toBeTruthy();
    });
    fireEvent.click(screen.getByRole("button", { name: "Back" }));

    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: "Completed Downloads" }),
      ).toBeTruthy();
    });

    // Open Detail Files tab below Scheduled in sidebar (Master-Detail inspector view)
    fireEvent.click(screen.getByRole("button", { name: /^Detail Files/i }));
    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: "Detail Files" }),
      ).toBeTruthy();
      expect(screen.getByText("Segment Connections")).toBeTruthy();
      expect(screen.getByText("Source & Integrity Metadata")).toBeTruthy();
      expect(screen.getByText("application/x-msdownload")).toBeTruthy();
    });

    // Switch selected file in left master list -> right inspector updates immediately
    fireEvent.click(
      screen.getByRole("button", { name: /Kuramanime-720p\.mkv/i }),
    );
    await waitFor(() => {
      expect(screen.getByText("video/x-matroska")).toBeTruthy();
    });

    // Verify pagination keeps scrollbar compact when there are > 15 files
    const manyDownloads = Array.from({ length: 18 }, (_, i) =>
      makeDownloadItem({
        id: `dl-many-${i + 1}`,
        filename: `package-${String(i + 1).padStart(2, "0")}.zip`,
        category: "compressed",
        mimeType: "application/zip",
        status: "completed",
        downloadedBytes: (i + 1) * 1024 * 1024,
        totalBytes: (i + 1) * 1024 * 1024,
        createdAt: Date.now() - i * 1000,
        updatedAt: Date.now() - i * 1000,
      }),
    );
    seedPreviewDownloads(manyDownloads);
    await useAppStore.getState().refreshSnapshot();

    await waitFor(() => {
      expect(screen.getByText("1–15 of 18")).toBeTruthy();
      expect(screen.getByText("Page 1 / 2")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Next page" }));
    await waitFor(() => {
      expect(screen.getByText("16–18 of 18")).toBeTruthy();
      expect(screen.getByText("Page 2 / 2")).toBeTruthy();
      expect(
        screen.getByRole("heading", { name: "package-16.zip" }),
      ).toBeTruthy();
    });
  });
});
