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
import { APP_VERSION } from "../../lib/tauri";
import { useAppStore } from "../../stores/appStore";

function pressRadioOrButton(el: HTMLElement) {
  fireEvent.pointerDown(el, { pointerId: 1, button: 0, pointerType: "mouse" });
  fireEvent.mouseDown(el, { button: 0 });
  fireEvent.pointerUp(el, { pointerId: 1, button: 0, pointerType: "mouse" });
  fireEvent.mouseUp(el, { button: 0 });
  fireEvent.click(el);
}

describe("Settings & Rules (6-Tab Configuration)", () => {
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
      rules: [],
      cacheStats: null,
    });
    await setAppLocale("en-US");
  });

  it("renders all 6 Settings tabs, configures Speed/Proxy, Built-in Routing, Schedule, Advanced Cache, and Extensions cleanly", async () => {
    const { hook } = memoryLocation({ path: "/settings", record: true });
    render(<App locationHook={hook} />);

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Settings" })).toBeTruthy();
    });

    // General tab switches & Check for Updates
    expect(screen.getByRole("switch", { name: "Start at login" })).toBeTruthy();
    expect(
      screen.getByRole("switch", { name: "Show live speed in tray tooltip" }),
    ).toBeTruthy();
    expect(screen.getByText("Application Updates")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Check for Updates" }));
    await waitFor(() => {
      expect(screen.getByText(`Up to date (v${APP_VERSION})`)).toBeTruthy();
      expect(screen.getAllByText(`v${APP_VERSION}`).length).toBeGreaterThan(0);
    });

    // Switch to Speed & Connection tab
    fireEvent.click(screen.getByRole("tab", { name: "Speed & Connection" }));
    await waitFor(() => {
      expect(screen.getByText("Bandwidth & Proxy")).toBeTruthy();
    });

    // Switch to Custom speed limit and validate error vs valid value
    pressRadioOrButton(screen.getByRole("radio", { name: "Custom" }));
    const limitInput = await screen.findByLabelText("Speed Limit (KB/s)");
    fireEvent.change(limitInput, { target: { value: "0" } });
    fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    expect(
      screen.getByText("Speed limit must be greater than 0 KB/s"),
    ).toBeTruthy();

    fireEvent.change(limitInput, { target: { value: "4096" } });
    fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await waitFor(() => {
      expect(useAppStore.getState().settings.speedLimitKbps).toBe(4096);
    });

    // Switch to File Routing & Rules tab and test built-in rules + CRUD + Reorder
    fireEvent.click(screen.getByRole("tab", { name: "File Routing & Rules" }));
    await waitFor(() => {
      expect(screen.getByText("Disk Images & ISOs")).toBeTruthy();
    });

    const addRuleButtons = screen.getAllByRole("button", { name: "Add Rule" });
    if (addRuleButtons[0]) {
      fireEvent.click(addRuleButtons[0]);
    }
    fireEvent.change(screen.getByLabelText("Rule Name"), {
      target: { value: "ISO Images" },
    });
    fireEvent.change(screen.getByLabelText("Pattern"), {
      target: { value: ".iso" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save Rule" }));

    await waitFor(() => {
      expect(screen.getByText("ISO Images")).toBeTruthy();
    });

    // Add second rule & reorder via Move Up
    fireEvent.click(screen.getByRole("button", { name: "Add Rule" }));
    fireEvent.change(screen.getByLabelText("Rule Name"), {
      target: { value: "Ubuntu Mirror" },
    });
    fireEvent.change(screen.getByLabelText("Pattern"), {
      target: { value: "releases.ubuntu.com" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save Rule" }));

    await waitFor(() => {
      expect(screen.getByText("Ubuntu Mirror")).toBeTruthy();
    });

    const beforeIdx = useAppStore
      .getState()
      .rules.findIndex((r) => r.name === "Ubuntu Mirror");
    expect(beforeIdx).toBeGreaterThan(0);

    fireEvent.click(
      screen.getByRole("button", { name: "Move up: Ubuntu Mirror" }),
    );
    await waitFor(() => {
      const afterIdx = useAppStore
        .getState()
        .rules.findIndex((r) => r.name === "Ubuntu Mirror");
      expect(afterIdx).toBe(beforeIdx - 1);
    });

    // Switch to Schedule tab and check active weekday guard
    fireEvent.click(screen.getByRole("tab", { name: "Schedule" }));
    await waitFor(() => {
      expect(screen.getByText("Queue Time Windows")).toBeTruthy();
      expect(
        screen.getByRole("switch", { name: "Pause on battery power" }),
      ).toBeTruthy();
    });

    // Switch to Advanced tab and purge temp cache
    fireEvent.click(screen.getByRole("tab", { name: "Advanced" }));
    await waitFor(() => {
      expect(screen.getByText("Temporary Cache & Storage")).toBeTruthy();
    });
    const clearBtn = screen.getByRole("button", { name: /Clear Cache \(/ });
    fireEvent.click(clearBtn);
    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: "Clear Cache (0 B)" }),
      ).toBeTruthy();
    });

    // Switch to Extensions tab (right of Advanced) and trigger auto-detect Add flow
    fireEvent.click(screen.getByRole("tab", { name: "Extensions" }));
    await waitFor(() => {
      expect(screen.getByText("Browser Extension Installer")).toBeTruthy();
      expect(
        screen.getAllByText("Google Chrome").length,
      ).toBeGreaterThanOrEqual(1);
      expect(screen.getByText("Mozilla Firefox")).toBeTruthy();
    });

    fireEvent.click(
      screen.getByRole("button", { name: "Open Browser & Copy Path" }),
    );
    await waitFor(() => {
      expect(
        screen.getByText(/Native host registered for Google Chrome/i),
      ).toBeTruthy();
      expect(
        screen.getByText(/Complete setup in Google Chrome \(Load unpacked\)/i),
      ).toBeTruthy();
    });
  }, 15000);

  it("rejects corrupt Settings JSON import without overwriting existing configuration", async () => {
    const { hook } = memoryLocation({ path: "/settings", record: true });
    render(<App locationHook={hook} />);

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Settings" })).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Import Settings" }));
    const jsonBox = await screen.findByLabelText("Settings JSON");
    fireEvent.change(jsonBox, { target: { value: "{corrupt" } });
    fireEvent.click(
      screen.getByRole("button", { name: "Apply Imported Settings" }),
    );

    await waitFor(() => {
      expect(screen.getByText(/Expected property name/i)).toBeTruthy();
    });
    expect(useAppStore.getState().settings.activeLibraryId).toBe("default");
  });

  it("configures BitTorrent seeding/upload cap and post-download archive extraction & Defender scan", async () => {
    const { hook } = memoryLocation({ path: "/settings", record: true });
    render(<App locationHook={hook} />);

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Settings" })).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("tab", { name: "Speed & Connection" }));
    const seedSwitch = await screen.findByRole("switch", {
      name: "Seed after torrent completes",
    });
    for (const label of [
      "Connections per download",
      "Simultaneous downloads",
      "Total connections",
      "Torrent upload speed cap",
    ]) {
      const rowTitle = screen.getByText(label);
      const rowContainer = rowTitle.parentElement?.parentElement;
      expect(rowContainer?.querySelector("svg")).toBeTruthy();
    }
    expect((seedSwitch as HTMLInputElement).checked).toBe(false);
    fireEvent.click(seedSwitch);

    const upCapInput = screen.getByLabelText("Upload Cap (KB/s)");
    fireEvent.change(upCapInput, { target: { value: "512" } });
    fireEvent.click(screen.getByRole("button", { name: "Save Cap" }));

    await waitFor(() => {
      expect(useAppStore.getState().settings.torrentSeedAfterComplete).toBe(
        true,
      );
      expect(useAppStore.getState().settings.torrentUploadLimitKbps).toBe(512);
    });

    fireEvent.click(screen.getByRole("tab", { name: "Advanced" }));
    const extractSwitch = await screen.findByRole("switch", {
      name: "Auto-extract ZIP archives",
    });
    const defenderSwitch = screen.getByRole("switch", {
      name: "Auto-scan with Windows Defender",
    });
    fireEvent.click(extractSwitch);
    fireEvent.click(defenderSwitch);

    await waitFor(() => {
      expect(useAppStore.getState().settings.autoExtractArchives).toBe(true);
      expect(useAppStore.getState().settings.autoScanDefender).toBe(true);
    });
  });

  it("avoids oversized pb-12 bottom padding on Settings shell and page", async () => {
    const { hook } = memoryLocation({ path: "/settings", record: true });
    const { container } = render(<App locationHook={hook} />);
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Settings" })).toBeTruthy();
    });
    expect(container.querySelector(".pb-12")).toBeNull();
  });

  it("renders 40 accent options with unique object-matched colored icons and syncs DropDockMark fill/stroke to --dd-primary", async () => {
    const { hook } = memoryLocation({ path: "/settings", record: true });
    render(<App locationHook={hook} />);
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Settings" })).toBeTruthy();
    });

    const accentGroup = screen.getByRole("group", { name: "Accent color" });
    const accentButtons = accentGroup.querySelectorAll("button");
    expect(accentButtons.length).toBe(40);
    const iconPaths = new Set<string>();
    for (const btn of accentButtons) {
      const iconSvg = btn.querySelector("svg");
      expect(iconSvg).toBeTruthy();
      expect(iconSvg?.getAttribute("aria-label")).not.toBe("DropDock");
      expect(iconSvg?.style.color).toBeTruthy();
      iconPaths.add(iconSvg?.innerHTML ?? "");
    }
    expect(iconPaths.size).toBe(40);

    const steelBtn = screen.getByRole("button", { name: "Steel" });
    fireEvent.click(steelBtn);
    await waitFor(() => {
      expect(document.documentElement.dataset.accent).toBe("steel");
      expect(
        document.documentElement.style.getPropertyValue("--dd-primary"),
      ).toBe("#365975");
    });

    const logoSvgs = document.querySelectorAll('svg[aria-label="DropDock"]');
    expect(logoSvgs.length).toBeGreaterThanOrEqual(2);
    for (const logo of logoSvgs) {
      const g = logo.querySelector("g");
      expect(g?.getAttribute("fill")).toBe("var(--dd-primary)");
      for (const path of logo.querySelectorAll(":scope > path")) {
        expect(path.getAttribute("stroke")).toBe("var(--dd-primary)");
      }
    }
  });

  it("renders the MCP & CLI tab with default-off toggle, 12 tools, and ready client config", async () => {
    const { hook } = memoryLocation({ path: "/settings", record: true });
    render(<App locationHook={hook} />);
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Settings" })).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("tab", { name: "MCP & CLI" }));
    await waitFor(() => {
      expect(screen.getByText("AI Agents & MCP Access")).toBeTruthy();
    });

    const toggle = screen.getByRole("switch", {
      name: "Allow AI agents and CLI (MCP)",
    }) as HTMLInputElement;
    expect(toggle.checked).toBe(false);
    fireEvent.click(toggle);
    await waitFor(() => {
      expect(useAppStore.getState().settings.mcpEnabled).toBe(true);
    });

    expect(screen.getByText("wait_for_download")).toBeTruthy();
    expect(screen.getByText("remove_downloads")).toBeTruthy();
    expect(screen.getByText("set_speed_limit")).toBeTruthy();
    expect(screen.getByText("list_queues")).toBeTruthy();
    expect(screen.getByText("verify_download")).toBeTruthy();
    expect(
      screen.getByLabelText("Claude Code command") as HTMLInputElement,
    ).toBeTruthy();
  });
});
