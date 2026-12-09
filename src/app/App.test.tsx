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
import { formatBytes, formatDateTime, formatSpeed } from "../lib/format";
import { useAppStore } from "../stores/appStore";
import { DropDockMarkMono } from "../ui";
import { App } from "./App";
import { initI18n, setAppLocale } from "./i18n";

describe("DropDock Shell, Routing & i18n", () => {
  beforeAll(async () => {
    MotionGlobalConfig.skipAnimations = true;
    await initI18n();
  });

  afterEach(async () => {
    cleanup();
    window.localStorage.clear();
    useAppStore.setState({ initialized: false });
    await setAppLocale("en-US");
  });

  it("renders DropDock title bar, sidebar navigation, and active transfers shell", () => {
    const { hook } = memoryLocation({ path: "/active", record: true });
    render(<App locationHook={hook} />);

    expect(screen.getByText("DropDock")).toBeTruthy();
    expect(screen.getByText("Personal Downloads")).toBeTruthy();
    expect(screen.getByText("Active Downloads")).toBeTruthy();
    expect(screen.getByText("0 active")).toBeTruthy();
    expect(screen.getByText("No active transfers")).toBeTruthy();
    expect(screen.getByLabelText("Minimize window")).toBeTruthy();
    expect(screen.getByLabelText("Maximize window")).toBeTruthy();
    expect(screen.getByLabelText("Close window")).toBeTruthy();
  });

  it("navigates across library, category, detail, and settings routes", async () => {
    const { hook } = memoryLocation({ path: "/active", record: true });
    render(<App locationHook={hook} />);

    fireEvent.click(screen.getByRole("button", { name: "Paused" }));
    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: "Paused Downloads" }),
      ).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Documents" }));
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Documents" })).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Scheduled" }));
    await waitFor(() => {
      expect(
        screen.getByRole("heading", { name: "Scheduled Downloads" }),
      ).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Settings" })).toBeTruthy();
      expect(
        screen.getByRole("heading", { name: "About Application" }),
      ).toBeTruthy();
      expect(
        screen.getByText(/Local-first multi-segment HTTP & BitTorrent/i),
      ).toBeTruthy();
    });
  });

  it("switches language lazily between en-US and id-ID and persists choice", async () => {
    const { hook } = memoryLocation({ path: "/settings", record: true });
    render(<App locationHook={hook} />);

    await setAppLocale("id-ID");
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Pengaturan" })).toBeTruthy();
      expect(
        screen.getByRole("heading", { name: "Tentang Aplikasi" }),
      ).toBeTruthy();
    });
    expect(document.documentElement.lang).toBe("id-ID");
    expect(window.localStorage.getItem("dropdock-locale")).toBe("id-ID");
  });

  it("formats bytes, dates, and speeds using Intl and uppercase units", () => {
    expect(formatBytes(0, "en-US")).toBe("0 B");
    expect(formatBytes(2_600_000_000, "en-US")).toContain("GB");
    expect(formatSpeed(1024 * 1024, "en-US")).toBe("1 MB/s");
    expect(formatDateTime(new Date(2026, 0, 15, 14, 30), "en-US")).toContain(
      "2026",
    );
  });

  it("handles global keyboard shortcuts Ctrl+K and Ctrl+,", async () => {
    const { hook } = memoryLocation({ path: "/active", record: true });
    render(<App locationHook={hook} />);

    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(document.activeElement?.getAttribute("type")).toBe("search");

    fireEvent.keyDown(window, { key: ",", ctrlKey: true });
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Settings" })).toBeTruthy();
    });
  });

  it("renders monochrome DropDock logo mark", () => {
    const { container } = render(<DropDockMarkMono className="w-6 h-6" />);
    expect(container.querySelector("svg")).toBeTruthy();
  });

  it("supports Library CRUD and persisted settings export/import/reset via appStore", async () => {
    await useAppStore.getState().initialize();
    const initialLibs = useAppStore.getState().libraries;
    const defaultLib = initialLibs[0];
    if (!defaultLib) throw new Error("Expected default library");
    expect(initialLibs.length).toBe(1);

    await expect(
      useAppStore.getState().deleteLibrary(defaultLib.id),
    ).rejects.toThrow(/last remaining/i);

    const work = await useAppStore.getState().createLibrary({
      name: "ISO Vault",
      rootDir: "D:\\Downloads\\ISO",
    });
    await useAppStore.getState().selectLibrary(work.id);
    expect(useAppStore.getState().activeLibraryId).toBe(work.id);

    const renamed = await useAppStore.getState().updateLibrary({
      id: work.id,
      name: "ISO Mirrors",
      rootDir: "D:\\Downloads\\Mirrors",
    });
    expect(renamed.name).toBe("ISO Mirrors");

    await useAppStore.getState().updateSettings({ connectionsPerDownload: 16 });
    const exported = await useAppStore.getState().exportSettingsJson();
    expect(exported).toContain('"connectionsPerDownload": 16');

    const reset = await useAppStore.getState().resetSettings();
    expect(reset.connectionsPerDownload).toBe(8);

    const reimported = await useAppStore
      .getState()
      .importSettingsJson(exported);
    expect(reimported.connectionsPerDownload).toBe(16);

    await useAppStore.getState().deleteLibrary(work.id);
    expect(useAppStore.getState().libraries.length).toBe(1);
    expect(useAppStore.getState().activeLibraryId).toBe(defaultLib.id);
  });
});
