import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { memoryLocation } from "wouter/memory-location";
import { App } from "../../app/App";
import { initI18n, setAppLocale } from "../../app/i18n";
import { useAppStore } from "../../stores/appStore";

describe("IDM-style Link Grabber workspace", () => {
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

  it("navigates from main UI to Link Grabber, scans page URL, filters, and queues selected downloads", async () => {
    const startDownload = vi.fn().mockImplementation(async (input) => ({
      id: `dl-${Math.random().toString(36).slice(2, 7)}`,
      libraryId: input.libraryId,
      url: input.url,
      finalUrl: null,
      filename: input.filenameOverride ?? "file.bin",
      savePath: `${input.saveDir}\\${input.filenameOverride ?? "file.bin"}`,
      tempPath: null,
      category: input.category ?? "others",
      status: input.scheduleForNextWindow ? "scheduled" : "downloading",
      totalBytes: null,
      downloadedBytes: 0,
      speedBytesPerSec: 0,
      resumable: true,
      etag: null,
      lastModified: null,
      mimeType: null,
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
      createdAt: Date.now(),
      updatedAt: Date.now(),
      sourceKind: "http",
      torrentInfoHash: null,
      torrentFilesJson: null,
    }));

    useAppStore.setState({ startDownload });
    const { hook } = memoryLocation({ path: "/active", record: true });
    render(<App locationHook={hook} />);

    const grabberButtons = await screen.findAllByRole("button", {
      name: "Link Grabber",
    });
    const toolbarGrabberBtn = grabberButtons.at(-1);
    if (!toolbarGrabberBtn) {
      throw new Error("Expected Link Grabber button in toolbar");
    }
    fireEvent.click(toolbarGrabberBtn);

    await screen.findByLabelText("Webpage URL");
    await waitFor(() => {
      const input = screen.getByLabelText("Webpage URL") as HTMLInputElement;
      fireEvent.change(input, {
        target: { value: "https://releases.example.org/v1/" },
      });
      expect(
        (screen.getByLabelText("Webpage URL") as HTMLInputElement).value,
      ).toBe("https://releases.example.org/v1/");
    });
    fireEvent.click(screen.getByRole("button", { name: "Scan Links" }));

    await waitFor(() => {
      expect(screen.getByText("dropdock-installer-win64.exe")).toBeTruthy();
      expect(screen.getByText("release-assets-bundle.zip")).toBeTruthy();
      expect(screen.getByText("walkthrough-demo-1080p.mp4")).toBeTruthy();
    });

    // Filter to Compressed category -> only zip shows
    fireEvent.click(
      within(screen.getByRole("main")).getByRole("button", {
        name: /^Compressed/,
      }),
    );
    expect(screen.getByText("release-assets-bundle.zip")).toBeTruthy();
    expect(screen.queryByText("dropdock-installer-win64.exe")).toBeNull();

    // Switch back to All, toggle Select All off then select one item via checkbox
    fireEvent.click(
      within(screen.getByRole("main")).getByRole("button", { name: /^All/ }),
    );
    const selectAll = screen.getByRole("checkbox", { name: /Select all/i });
    fireEvent.click(selectAll);
    fireEvent.click(
      screen.getByRole("checkbox", { name: /release-assets-bundle\.zip/i }),
    );

    fireEvent.click(screen.getByRole("button", { name: /Schedule Selected/i }));

    await waitFor(() => {
      expect(startDownload).toHaveBeenCalledTimes(1);
      expect(startDownload).toHaveBeenCalledWith(
        expect.objectContaining({
          url: "https://releases.example.org/v1/downloads/release-assets-bundle.zip",
          scheduleForNextWindow: true,
        }),
      );
    });
  });

  it("paginates grabbed links at 12 items per page", async () => {
    const manyLinks = Array.from({ length: 15 }, (_, idx) => ({
      url: `https://cdn.example.org/files/asset-${idx + 1}.zip`,
      filename: `asset-${idx + 1}.zip`,
      extension: "zip",
      category: "compressed" as const,
      sourceKind: "link" as const,
      label: `Asset ${idx + 1}`,
      pageUrl: "https://cdn.example.org/files/",
      isDirectFile: true,
      relativePath: null,
      packageName: null,
      expectedSha256: null,
    }));

    const grabPageLinks = vi.fn().mockResolvedValue({
      rootUrl: "https://cdn.example.org/files/",
      pageTitle: "Index of /files/",
      pagesScanned: 1,
      links: manyLinks,
      warnings: [],
    });

    await useAppStore.getState().initialize();
    useAppStore.setState({ grabPageLinks });

    const loc = memoryLocation({ path: "/grabber", record: true });
    render(<App locationHook={loc.hook} />);

    const urlBox = await screen.findByLabelText(/Webpage URL/i);
    fireEvent.change(urlBox, { target: { value: "https://cdn.example.org/files/" } });
    fireEvent.click(screen.getByRole("button", { name: "Scan Links" }));

    await waitFor(() => {
      expect(screen.getByText("Showing 1–12 of 15")).toBeTruthy();
      expect(screen.getByText("asset-1.zip")).toBeTruthy();
      expect(screen.getByText("asset-12.zip")).toBeTruthy();
      expect(screen.queryByText("asset-13.zip")).toBeNull();
    });

    fireEvent.click(screen.getByRole("button", { name: "Next" }));

    await waitFor(() => {
      expect(screen.getByText("Showing 13–15 of 15")).toBeTruthy();
      expect(screen.getByText("asset-13.zip")).toBeTruthy();
      expect(screen.getByText("asset-15.zip")).toBeTruthy();
      expect(screen.queryByText("asset-1.zip")).toBeNull();
    });
  });
});
