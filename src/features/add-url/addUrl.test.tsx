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
import { useAppStore } from "../../stores/appStore";
import { expandBatchUrlsFromText } from "./urlUtils";

describe("Add New URL Modal, Batch Mode, Drag & Drop, and Mini Window", () => {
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
      addModalOpen: false,
      addModalInitialUrls: [],
      addModalInitialSchedule: false,
    });
    await setAppLocale("en-US");
  });

  it("opens Add New Download dialog from New URL / Ctrl+N, expands More Options, and queues single and batch URLs", async () => {
    const { hook } = memoryLocation({ path: "/active", record: true });
    render(<App locationHook={hook} />);

    // Open Add New Download via Ctrl+N
    fireEvent.keyDown(window, { key: "n", ctrlKey: true });
    await waitFor(() => {
      expect(screen.getByText("Add New Download")).toBeTruthy();
    });

    const urlInput = screen.getByLabelText("Download URL");
    fireEvent.change(urlInput, {
      target: {
        value: "https://releases.ubuntu.com/24.04/ubuntu-24.04.1-amd64.iso",
      },
    });

    await waitFor(() => {
      expect(screen.getByText("ubuntu-24.04.1-amd64.iso")).toBeTruthy();
    });

    // Expand More Options
    fireEvent.click(screen.getByRole("button", { name: "More Options" }));
    expect(screen.getByLabelText("Expected SHA-256 (optional)")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Start Download" }));
    await waitFor(() => {
      expect(screen.getByText("1 active")).toBeTruthy();
      expect(screen.getByText("ubuntu-24.04.1-amd64.iso")).toBeTruthy();
    });

    // Open Batch URLs mode via drag-and-drop multi-URL event
    const dropEvent = new Event("drop", { bubbles: true, cancelable: true });
    Object.defineProperty(dropEvent, "dataTransfer", {
      value: {
        types: ["text/uri-list"],
        getData: (type: string) =>
          type === "text/uri-list"
            ? "https://example.org/doc.pdf\nhttps://example.org/archive.zip"
            : "",
        files: [],
      },
    });
    window.dispatchEvent(dropEvent);

    await waitFor(() => {
      expect(screen.getByText("2 valid download URLs detected")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Add 2 Downloads" }));
    await waitFor(() => {
      expect(screen.getByText("3 active")).toBeTruthy();
    });
  }, 15000);

  it("renders Download Detected mini window, remembers .exe rule, and queues Download Later or Start", async () => {
    await useAppStore
      .getState()
      .openDetectedMiniWindow(
        "https://desktop.figma.com/win/x64/figma-desktop-win-x64-124.5.2.exe",
      );

    const { hook } = memoryLocation({ path: "/mini", record: true });
    render(<App locationHook={hook} />);

    await waitFor(() => {
      expect(
        screen.getByText("figma-desktop-win-x64-124.5.2.exe"),
      ).toBeTruthy();
    });

    // Enable Remember path for .exe files switch and trigger Download Later
    const rememberSwitch = screen.getByRole("switch", {
      name: /Remember path for \.exe files/i,
    });
    fireEvent.click(rememberSwitch);

    fireEvent.click(screen.getByRole("button", { name: "Download Later" }));

    await waitFor(() => {
      expect(
        screen.getByText("Ready to inspect detected downloads."),
      ).toBeTruthy();
    });

    // Verify persistent routing rule & scheduled download were persisted in engine store
    const raw = window.localStorage.getItem("dropdock-preview-engine-v1");
    expect(raw).toBeTruthy();
    const parsed = JSON.parse(raw ?? "{}") as {
      downloads: Array<{ filename: string; status: string }>;
      rules: Array<{ pattern: string; targetCategory: string }>;
    };
    expect(
      parsed.downloads.some(
        (d) =>
          d.filename === "figma-desktop-win-x64-124.5.2.exe" &&
          d.status === "scheduled",
      ),
    ).toBe(true);
    expect(
      parsed.rules.some(
        (r) => r.pattern === ".exe" && r.targetCategory === "applications",
      ),
    ).toBe(true);
  });

  it("expands numeric and alphabetic sequence wildcards cleanly and queues them from Batch tab", async () => {
    expect(
      expandBatchUrlsFromText("https://cdn.example.org/ep-[01..03].mkv"),
    ).toEqual([
      "https://cdn.example.org/ep-01.mkv",
      "https://cdn.example.org/ep-02.mkv",
      "https://cdn.example.org/ep-03.mkv",
    ]);

    expect(
      expandBatchUrlsFromText("https://cdn.example.org/vol-[a..c].zip"),
    ).toEqual([
      "https://cdn.example.org/vol-a.zip",
      "https://cdn.example.org/vol-b.zip",
      "https://cdn.example.org/vol-c.zip",
    ]);

    expect(
      expandBatchUrlsFromText("https://cdn.example.org/n-[1..5:2].tar.gz"),
    ).toEqual([
      "https://cdn.example.org/n-1.tar.gz",
      "https://cdn.example.org/n-3.tar.gz",
      "https://cdn.example.org/n-5.tar.gz",
    ]);

    const { hook } = memoryLocation({ path: "/active", record: true });
    render(<App locationHook={hook} />);

    fireEvent.keyDown(window, { key: "n", ctrlKey: true });
    await waitFor(() => {
      expect(screen.getByText("Add New Download")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("radio", { name: "Batch URLs" }));
    const batchBox = await screen.findByLabelText("URLs (one per line)");
    fireEvent.change(batchBox, {
      target: {
        value: "https://cdn.example.org/part-[01..03].zip",
      },
    });

    await waitFor(() => {
      expect(screen.getByText("3 valid download URLs detected")).toBeTruthy();
      expect(screen.getByText("part-01.zip")).toBeTruthy();
      expect(screen.getByText("part-03.zip")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Add 3 Downloads" }));
    await waitFor(() => {
      expect(screen.getByText("3 active")).toBeTruthy();
    });
  });

  it("detects magnet links and .torrent uploads with selective file checklist", async () => {
    const { hook } = memoryLocation({ path: "/active", record: true });
    render(<App locationHook={hook} />);

    fireEvent.keyDown(window, { key: "n", ctrlKey: true });
    await waitFor(() => {
      expect(screen.getByText("Add New Download")).toBeTruthy();
    });

    // Test magnet detection
    const urlInput = screen.getByLabelText("Download URL");
    fireEvent.change(urlInput, {
      target: {
        value:
          "magnet:?xt=urn:btih:cab507494d02ebb1178b38f2e9d7be299c86b862&dn=ubuntu-24.04",
      },
    });
    await waitFor(() => {
      expect(screen.getByText("Torrent / Magnet")).toBeTruthy();
    });

    // Simulate uploading a .torrent file via hidden file input inside FileTrigger
    const fileInput = document.querySelector(
      'input[type="file"]',
    ) as HTMLInputElement | null;
    expect(fileInput).toBeTruthy();
    const torrentFile = new File(
      ["d8:announce10:http://a/bee"],
      "distro.torrent",
      {
        type: "application/x-bittorrent",
      },
    );
    Object.defineProperty(torrentFile, "arrayBuffer", {
      value: async () =>
        new TextEncoder().encode("d8:announce10:http://a/bee").buffer,
    });
    if (fileInput) {
      fireEvent.change(fileInput, { target: { files: [torrentFile] } });
    }

    await waitFor(() => {
      expect(screen.getByText("distro.iso")).toBeTruthy();
      expect(screen.getByText("SHA256SUMS")).toBeTruthy();
      expect(screen.getByText("Deselect All")).toBeTruthy();
    });

    // Toggle off SHA256SUMS via Checkbox and start torrent
    const shaCheckbox = screen.getByRole("checkbox", { name: /SHA256SUMS/i });
    fireEvent.click(shaCheckbox);

    fireEvent.click(screen.getByRole("button", { name: "Start Download" }));
    await waitFor(() => {
      const created = useAppStore
        .getState()
        .downloads.find((d) => d.filename === "distro");
      expect(created?.sourceKind).toBe("torrent");
      const files = JSON.parse(created?.torrentFilesJson ?? "[]") as Array<{
        path: string;
        selected: boolean;
      }>;
      expect(files.find((f) => f.path === "distro.iso")?.selected).toBe(true);
      expect(files.find((f) => f.path === "SHA256SUMS")?.selected).toBe(false);
    });
  });

  it("renders scrollable 6-row Segment Connections card and active connection count in MiniProgressView", async () => {
    const segs = Array.from({ length: 32 }, (_, idx) => ({
      id: idx + 1,
      downloadId: "dl-mini-32",
      segmentIndex: idx,
      startByte: idx * 1024 * 1024,
      endByte: (idx + 1) * 1024 * 1024 - 1,
      downloadedBytes: 512 * 1024,
      status: "active" as const,
      speedBytesPerSec: 95_000,
      errorMessage: null,
    }));

    window.localStorage.setItem(
      "dropdock-preview-engine-v1",
      JSON.stringify({
        libraries: [
          {
            id: "default",
            name: "Personal Downloads",
            rootDir: "C:\\Users\\DropDock\\Downloads",
            createdAt: 1,
          },
        ],
        settings: {
          activeLibraryId: "default",
          connectionsPerDownload: 32,
          totalConnections: 32,
        },
        downloads: [
          {
            id: "dl-mini-32",
            libraryId: "default",
            url: "https://cdn.example.org/release-pack.rar",
            finalUrl: null,
            filename: "release-pack.rar",
            savePath:
              "C:\\Users\\DropDock\\Downloads\\Compressed\\release-pack.rar",
            tempPath: null,
            category: "compressed",
            status: "downloading",
            totalBytes: 32 * 1024 * 1024,
            downloadedBytes: 16 * 1024 * 1024,
            speedBytesPerSec: 3_040_000,
            resumable: true,
            etag: null,
            lastModified: null,
            mimeType: "application/vnd.rar",
            referrer: null,
            userAgent: null,
            headersJson: "{}",
            expectedSha256: null,
            verifiedHash: null,
            integrityStatus: "none",
            errorMessage: null,
            priority: 0,
            maxConnections: 32,
            scheduledFor: null,
            completedAt: null,
            createdAt: 1,
            updatedAt: 2,
            sourceKind: "http",
            torrentInfoHash: null,
            torrentFilesJson: null,
          },
        ],
        segments: {
          "dl-mini-32": segs,
        },
        miniState: {
          mode: "progress",
          detected: null,
          downloadId: "dl-mini-32",
          download: null,
          segments: segs,
        },
        rules: [],
        history: [],
      }),
    );

    await useAppStore.getState().initialize();
    const { hook } = memoryLocation({ path: "/mini", record: true });
    render(<App locationHook={hook} />);

    await waitFor(() => {
      expect(screen.getByText("release-pack.rar")).toBeTruthy();
      expect(screen.getByText("32 / 32")).toBeTruthy();
      expect(screen.getByText("32 segments")).toBeTruthy();
    });

    const scrollBox = screen.getByTestId("mini-segments-scroll");
    expect(scrollBox.className).toContain("max-h-[156px]");
    expect(scrollBox.className).toContain("overflow-y-auto");
    expect(screen.getByTestId("mini-segment-row-0")).toBeTruthy();
    expect(screen.getByTestId("mini-segment-row-31")).toBeTruthy();
  });
});
