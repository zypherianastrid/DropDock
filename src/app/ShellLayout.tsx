import { listen } from "@tauri-apps/api/event";
import { LayoutGroup } from "motion/react";
import * as m from "motion/react-m";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { Group } from "react-aria-components";
import { useTranslation } from "react-i18next";
import { useLocation } from "wouter";
import { AddNewDownloadDialog } from "../features/add-url/AddNewDownloadDialog";
import { extractUrlsFromText } from "../features/add-url/urlUtils";
import { ManageLibrariesDialog } from "../features/libraries/ManageLibrariesDialog";
import { formatBytes, formatNumber, formatSpeed } from "../lib/format";
import { ipcConsumePendingCliUrls, isTauriRuntime } from "../lib/ipc";
import {
  type AppMetadata,
  closeWindow,
  minimizeWindow,
  subscribeWindowMaximized,
  toggleMaximizeWindow,
} from "../lib/tauri";
import {
  useAppLibraries,
  useAppSearch,
  useAppStorage,
  useDownloadCounts,
} from "../lib/useAppData";
import { useGlobalShortcuts } from "../lib/useGlobalShortcuts";
import { useAppStore } from "../stores/appStore";
import {
  addToast,
  Badge,
  Button,
  DropDockMark,
  IconAdd,
  IconCheck,
  IconClose,
  IconCropSquareOutline,
  IconDescriptionOutline,
  IconDownload,
  IconFiberManualRecord,
  IconFilterNoneOutline,
  IconFolderZipOutline,
  IconGraphicEq,
  IconInstallDesktopOutline,
  IconInventory2Outline,
  IconLink,
  IconMoreHoriz,
  IconMovieOutline,
  IconPauseOutline,
  IconRemove,
  IconScheduleOutline,
  IconSettingsOutline,
  IconSpeedOutline,
  IconTableChartOutline,
  IconUnfoldMore,
  Menu,
  type MenuEntry,
  MiniSpeedChart,
  Popover,
  PopoverTrigger,
  ScrollArea,
  SearchField,
  SidebarItem,
  SpeedIndicator,
  TextField,
  Tooltip,
} from "../ui";
import { ErrorBoundary } from "./ErrorBoundary";
import { PowerCountdownDialog } from "./PowerCountdownDialog";

const MANAGE_LIBRARIES_MENU_ID = "__manage_libraries__";

export interface ShellLayoutProps {
  metadata: AppMetadata;
  children: ReactNode;
}

export function ShellLayout({ metadata, children }: ShellLayoutProps) {
  const { t, i18n } = useTranslation();
  const [location, navigate] = useLocation();
  const { searchQuery, setSearchQuery } = useAppSearch();
  const openAddModal = useAppStore((s) => s.openAddModal);
  const setLastBrowseRoute = useAppStore((s) => s.setLastBrowseRoute);
  const [maximized, setMaximized] = useState(false);
  const [manageLibrariesOpen, setManageLibrariesOpen] = useState(false);
  const [dragActive, setDragActive] = useState(false);
  const dragDepthRef = useRef(0);
  const searchRef = useRef<HTMLInputElement>(null);

  const { libraries, activeLibrary, activeLibraryId, selectLibrary } =
    useAppLibraries();
  const {
    storageInfo,
    storageChecked,
    aggregateSpeedBytesPerSec,
    aggregateSpeedHistory,
    adaptiveThrottleActive,
    settings,
    updateSettings,
  } = useAppStorage();
  const [quickLimitOpen, setQuickLimitOpen] = useState(false);
  const [quickLimitDraft, setQuickLimitDraft] = useState(
    String(settings.speedLimitKbps ?? ""),
  );
  const counts = useDownloadCounts();

  useEffect(() => {
    setQuickLimitDraft(
      settings.speedLimitKbps !== null ? String(settings.speedLimitKbps) : "",
    );
  }, [settings.speedLimitKbps]);

  const applyGlobalSpeedLimit = async (kbps: number | null) => {
    await updateSettings({ speedLimitKbps: kbps });
    setQuickLimitOpen(false);
  };

  useEffect(() => {
    let cleanup: (() => void) | undefined;
    void subscribeWindowMaximized(setMaximized).then((unlisten) => {
      cleanup = unlisten;
    });
    return () => {
      cleanup?.();
    };
  }, []);

  // Forward startup / single-instance CLI URLs directly into Add New Download modal
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    void ipcConsumePendingCliUrls().then((urls) => {
      if (active && urls.length > 0) {
        openAddModal(urls);
      }
    });
    let unlisten: (() => void) | undefined;
    void listen<string[]>("dropdock://cli-urls", (event) => {
      if (active && Array.isArray(event.payload) && event.payload.length > 0) {
        openAddModal(event.payload);
      }
    }).then((fn) => {
      if (active) unlisten = fn;
      else fn();
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, [openAddModal]);

  useGlobalShortcuts({
    searchRef,
    searchValue: searchQuery,
    onClearSearch: () => setSearchQuery(""),
    onNavigate: navigate,
    onNewUrl: () => openAddModal(),
  });

  const normalizedPath = location === "/" ? "/active" : location;

  useEffect(() => {
    if (
      normalizedPath === "/all" ||
      normalizedPath === "/active" ||
      normalizedPath === "/paused" ||
      normalizedPath === "/completed" ||
      normalizedPath === "/scheduled" ||
      normalizedPath === "/details" ||
      normalizedPath === "/grabber" ||
      normalizedPath.startsWith("/categories/")
    ) {
      setLastBrowseRoute(normalizedPath);
    }
  }, [normalizedPath, setLastBrowseRoute]);

  const libraryNavItems = [
    {
      path: "/all",
      label: t("sidebar.allDownloads"),
      icon: IconDownload,
      badge:
        counts.all > 0 ? formatNumber(counts.all, i18n.language) : undefined,
    },
    {
      path: "/active",
      label: t("sidebar.active"),
      icon: IconFiberManualRecord,
      badge: formatNumber(counts.active, i18n.language),
    },
    {
      path: "/paused",
      label: t("sidebar.paused"),
      icon: IconPauseOutline,
      badge:
        counts.paused > 0
          ? formatNumber(counts.paused, i18n.language)
          : undefined,
    },
    {
      path: "/completed",
      label: t("sidebar.completed"),
      icon: IconCheck,
      badge:
        counts.completed > 0
          ? formatNumber(counts.completed, i18n.language)
          : undefined,
    },
    {
      path: "/scheduled",
      label: t("sidebar.scheduled"),
      icon: IconScheduleOutline,
      badge:
        counts.scheduled > 0
          ? formatNumber(counts.scheduled, i18n.language)
          : undefined,
    },
    {
      path: "/details",
      label: t("sidebar.detailFiles"),
      icon: IconTableChartOutline,
      badge:
        counts.all > 0 ? formatNumber(counts.all, i18n.language) : undefined,
    },
    {
      path: "/grabber",
      label: t("sidebar.linkGrabber"),
      icon: IconLink,
    },
  ];

  const categoryNavItems = [
    {
      path: "/categories/documents",
      label: t("sidebar.documents"),
      icon: IconDescriptionOutline,
    },
    {
      path: "/categories/media",
      label: t("sidebar.media"),
      icon: IconMovieOutline,
    },
    {
      path: "/categories/applications",
      label: t("sidebar.applications"),
      icon: IconInstallDesktopOutline,
    },
    {
      path: "/categories/compressed",
      label: t("sidebar.compressed"),
      icon: IconFolderZipOutline,
    },
    {
      path: "/categories/others",
      label: t("sidebar.others"),
      icon: IconMoreHoriz,
    },
  ];

  const libraryMenuItems: MenuEntry[] = [
    ...libraries.map((lib, idx) => ({
      id: lib.id,
      label:
        lib.id === "default" && lib.name === "Personal Downloads"
          ? t("sidebar.personalDownloads")
          : lib.name,
      icon:
        lib.id === activeLibraryId ? (
          <IconCheck className="w-4 h-4" />
        ) : (
          <IconInventory2Outline className="w-4 h-4" />
        ),
      separatorAfter: idx === libraries.length - 1,
    })),
    {
      id: MANAGE_LIBRARIES_MENU_ID,
      label: t("sidebar.manageLibraries"),
      icon: <IconAdd className="w-4 h-4" />,
    },
  ];

  const searchPlaceholder = normalizedPath.startsWith("/settings")
    ? t("search.placeholderSettings")
    : normalizedPath.startsWith("/categories/")
      ? t("search.placeholderCategory", {
          category:
            categoryNavItems.find((item) => item.path === normalizedPath)
              ?.label ?? t("sidebar.allDownloads"),
        })
      : t("search.placeholderDownloads");

  const storageLabel = !storageChecked
    ? t("sidebar.storageChecking")
    : storageInfo
      ? t("sidebar.storageAvailable", {
          available: formatBytes(storageInfo.availableBytes, i18n.language),
        })
      : t("sidebar.storageUnavailable");

  const handleToggleMaximize = () => {
    void toggleMaximizeWindow().then(setMaximized);
  };

  useEffect(() => {
    const hasDroppableTypes = (event: globalThis.DragEvent) => {
      const types = Array.from(event.dataTransfer?.types ?? []);
      return (
        types.includes("text/uri-list") ||
        types.includes("text/html") ||
        types.includes("text/plain") ||
        types.includes("Files")
      );
    };

    const onDragEnter = (event: globalThis.DragEvent) => {
      if (hasDroppableTypes(event)) {
        event.preventDefault();
        dragDepthRef.current += 1;
        setDragActive(true);
      }
    };

    const onDragLeave = () => {
      dragDepthRef.current = Math.max(0, dragDepthRef.current - 1);
      if (dragDepthRef.current === 0) {
        setDragActive(false);
      }
    };

    const onDragOver = (event: globalThis.DragEvent) => {
      if (hasDroppableTypes(event)) {
        event.preventDefault();
      }
    };

    const onDrop = (event: globalThis.DragEvent) => {
      event.preventDefault();
      dragDepthRef.current = 0;
      setDragActive(false);

      const uriList = event.dataTransfer?.getData("text/uri-list") ?? "";
      const plain = event.dataTransfer?.getData("text/plain") ?? "";
      const html = event.dataTransfer?.getData("text/html") ?? "";
      const htmlLinks: string[] = [];
      if (html && typeof DOMParser !== "undefined") {
        try {
          const doc = new DOMParser().parseFromString(html, "text/html");
          for (const anchor of Array.from(doc.querySelectorAll("a[href]"))) {
            const href = anchor.getAttribute("href");
            if (href) htmlLinks.push(href);
          }
        } catch {
          // Ignore malformed dragged HTML fragments
        }
      }
      const directUrls = extractUrlsFromText(
        `${uriList}\n${htmlLinks.join("\n")}\n${plain}`,
      );
      if (directUrls.length > 0) {
        openAddModal(directUrls);
        return;
      }

      const files = Array.from(event.dataTransfer?.files ?? []);
      const urlFiles = files.filter(
        (f) => f.name.endsWith(".url") || f.name.endsWith(".txt"),
      );
      if (urlFiles.length > 0) {
        void Promise.all(urlFiles.map((file) => file.text())).then((chunks) => {
          const parsed = extractUrlsFromText(chunks.join("\n"));
          if (parsed.length > 0) {
            openAddModal(parsed);
          }
        });
      }
    };

    window.addEventListener("dragenter", onDragEnter);
    window.addEventListener("dragleave", onDragLeave);
    window.addEventListener("dragover", onDragOver);
    window.addEventListener("drop", onDrop);
    return () => {
      window.removeEventListener("dragenter", onDragEnter);
      window.removeEventListener("dragleave", onDragLeave);
      window.removeEventListener("dragover", onDragOver);
      window.removeEventListener("drop", onDrop);
    };
  }, [openAddModal]);

  return (
    <div className="relative h-screen w-screen bg-dd-shell text-dd-text flex flex-col overflow-clip">
      {/* Top Window Chrome (Windows) */}
      <header
        data-tauri-drag-region
        className="h-12 pl-gutter-md lg:pl-gutter-lg pr-0 bg-transparent grid grid-cols-[minmax(120px,1fr)_minmax(180px,360px)_minmax(180px,1fr)] items-center gap-gutter-sm shrink-0"
      >
        <div data-tauri-drag-region className="flex items-center gap-gutter-sm">
          <DropDockMark className="w-4 h-4 shrink-0" />
          <span className="font-title text-title-sm text-dd-text">
            {metadata.name}
          </span>
        </div>

        <div className="flex justify-center">
          <SearchField
            inputRef={searchRef}
            aria-label={t("search.ariaLabel")}
            value={searchQuery}
            onChange={setSearchQuery}
            placeholder={searchPlaceholder}
          />
        </div>

        <div
          data-tauri-drag-region
          className="flex justify-end items-center h-full"
        >
          <div className="mr-gutter-md flex items-center gap-gutter-sm">
            {adaptiveThrottleActive ? (
              <Badge variant="warning">
                <IconGraphicEq aria-hidden="true" className="w-3.5 h-3.5" />
                <span>{t("toolbar.adaptiveThrottleActive")}</span>
              </Badge>
            ) : null}
            <PopoverTrigger
              isOpen={quickLimitOpen}
              onOpenChange={setQuickLimitOpen}
            >
              <Button
                variant="ghost"
                size="sm"
                aria-label={t("toolbar.quickSpeedTrigger")}
                className="px-0 py-0 rounded-sm hover:bg-transparent"
              >
                <SpeedIndicator
                  speedText={
                    settings.speedLimitKbps !== null
                      ? `${formatSpeed(aggregateSpeedBytesPerSec, i18n.language)} · ${formatNumber(settings.speedLimitKbps, i18n.language)} KB/s`
                      : formatSpeed(aggregateSpeedBytesPerSec, i18n.language)
                  }
                  active={aggregateSpeedBytesPerSec > 0}
                />
              </Button>
              <Popover
                placement="bottom end"
                className="w-72 flex flex-col gap-gutter-md"
              >
                <div className="flex items-center justify-between gap-gutter-sm">
                  <span className="font-title text-title-sm text-dd-text">
                    {t("toolbar.quickSpeedTitle")}
                  </span>
                  <Badge
                    variant={
                      settings.speedLimitKbps === null ? "neutral" : "warning"
                    }
                  >
                    {settings.speedLimitKbps === null
                      ? t("toolbar.uncapped")
                      : `${formatNumber(settings.speedLimitKbps, i18n.language)} KB/s`}
                  </Badge>
                </div>

                <div className="grid grid-cols-2 gap-gutter-xs">
                  {(
                    [
                      { label: t("toolbar.uncapped"), value: null },
                      { label: "512 KB/s", value: 512 },
                      { label: "1 MB/s", value: 1024 },
                      { label: "5 MB/s", value: 5120 },
                    ] as const
                  ).map((preset) => (
                    <Button
                      key={preset.label}
                      size="sm"
                      variant={
                        settings.speedLimitKbps === preset.value
                          ? "primary"
                          : "secondary"
                      }
                      onPress={() => void applyGlobalSpeedLimit(preset.value)}
                    >
                      {preset.label}
                    </Button>
                  ))}
                </div>

                <div className="flex items-end gap-gutter-xs pt-gutter-xs border-t border-dd-border">
                  <TextField
                    type="number"
                    mono
                    aria-label={t("settings.bandwidth.speedLimitValue")}
                    placeholder="2048"
                    value={quickLimitDraft}
                    onChange={setQuickLimitDraft}
                  />
                  <Button
                    size="sm"
                    variant="primary"
                    onPress={() => {
                      const parsed = Number.parseInt(
                        quickLimitDraft.trim(),
                        10,
                      );
                      if (!Number.isFinite(parsed) || parsed <= 0) {
                        addToast({
                          title: t("settings.bandwidth.speedLimitError"),
                          tone: "error",
                        });
                        return;
                      }
                      void applyGlobalSpeedLimit(parsed);
                    }}
                  >
                    {t("settings.applyAction")}
                  </Button>
                </div>
              </Popover>
            </PopoverTrigger>
          </div>
          <Group
            className="flex items-stretch h-full"
            aria-label={t("app.windowControls")}
          >
            <Tooltip content={t("app.minimize")} placement="bottom">
              <Button
                variant="caption"
                aria-label={t("app.minimize")}
                onPress={() => void minimizeWindow()}
              >
                <IconRemove className="w-4 h-4" />
              </Button>
            </Tooltip>
            <Tooltip
              content={maximized ? t("app.restore") : t("app.maximize")}
              placement="bottom"
            >
              <Button
                variant="caption"
                aria-label={maximized ? t("app.restore") : t("app.maximize")}
                onPress={handleToggleMaximize}
              >
                {maximized ? (
                  <IconFilterNoneOutline className="w-3.5 h-3.5" />
                ) : (
                  <IconCropSquareOutline className="w-3.5 h-3.5" />
                )}
              </Button>
            </Tooltip>
            <Tooltip content={t("app.close")} placement="bottom">
              <Button
                variant="captionClose"
                aria-label={t("app.close")}
                onPress={() => void closeWindow()}
              >
                <IconClose className="w-4 h-4" />
              </Button>
            </Tooltip>
          </Group>
        </div>
      </header>

      {/* Workspace Body */}
      <div className="flex flex-1 min-h-0">
        {/* Left Sidebar */}
        <aside className="w-52 lg:w-60 shrink-0 bg-transparent flex flex-col justify-between p-gutter-sm lg:p-gutter-md pt-0 pb-gutter-md">
          <LayoutGroup id="sidebar-nav">
            <ScrollArea className="flex flex-col gap-gutter-xl pr-0.5">
              <Menu
                aria-label={t("sidebar.switchLibrary")}
                trigger={
                  <Button
                    variant="sidebar"
                    aria-label={t("sidebar.switchLibrary")}
                  >
                    <span className="flex items-center gap-gutter-sm min-w-0">
                      <IconInventory2Outline className="w-4 h-4 text-dd-text-secondary shrink-0" />
                      <span className="font-label text-label-lg truncate">
                        {activeLibrary?.id === "default" &&
                        activeLibrary.name === "Personal Downloads"
                          ? t("sidebar.personalDownloads")
                          : (activeLibrary?.name ??
                            t("sidebar.personalDownloads"))}
                      </span>
                    </span>
                    <IconUnfoldMore className="w-4 h-4 text-dd-text-muted shrink-0" />
                  </Button>
                }
                items={libraryMenuItems}
                onAction={(id) => {
                  if (id === MANAGE_LIBRARIES_MENU_ID) {
                    setManageLibrariesOpen(true);
                    return;
                  }
                  void selectLibrary(id).catch((err) => {
                    addToast({
                      title: err instanceof Error ? err.message : String(err),
                      tone: "error",
                    });
                  });
                }}
              />

              <nav
                aria-label={t("sidebar.librarySection")}
                className="flex flex-col gap-gutter-xs"
              >
                <span className="font-label text-label-sm text-dd-text-muted px-gutter-sm mb-gutter-xs">
                  {t("sidebar.librarySection")}
                </span>
                {libraryNavItems.map((item) => {
                  const Icon = item.icon;
                  return (
                    <SidebarItem
                      key={item.path}
                      label={item.label}
                      icon={<Icon className="w-4 h-4" />}
                      badge={item.badge}
                      layoutId="sidebar-active-pill"
                      active={normalizedPath === item.path}
                      onPress={() => navigate(item.path)}
                    />
                  );
                })}
              </nav>

              <nav
                aria-label={t("sidebar.categoriesSection")}
                className="flex flex-col gap-gutter-xs"
              >
                <span className="font-label text-label-sm text-dd-text-muted px-gutter-sm mb-gutter-xs">
                  {t("sidebar.categoriesSection")}
                </span>
                {categoryNavItems.map((item) => {
                  const Icon = item.icon;
                  return (
                    <SidebarItem
                      key={item.path}
                      label={item.label}
                      icon={<Icon className="w-4 h-4" />}
                      layoutId="sidebar-active-pill"
                      active={normalizedPath === item.path}
                      onPress={() => navigate(item.path)}
                    />
                  );
                })}
              </nav>
            </ScrollArea>

            {/* Sidebar Footer */}
            <div className="flex flex-col gap-gutter-sm pt-gutter-md">
              <div className="flex flex-col gap-1.5 p-3 rounded-xl bg-dd-surface border border-dd-border shadow-[0_1px_2px_rgba(24,28,50,0.04)] dark:shadow-none">
                <div className="flex items-center justify-between gap-gutter-xs">
                  <span className="flex items-center gap-1.5">
                    <IconSpeedOutline
                      aria-hidden="true"
                      className="w-3.5 h-3.5 text-dd-text-muted"
                    />
                    <span className="font-label text-label-sm text-dd-text-muted">
                      {t("sidebar.speedAndStorage")}
                    </span>
                  </span>
                </div>
                <span className="font-headline text-[18px] leading-6 font-medium text-dd-text tabular-nums tracking-[-0.01em]">
                  {formatSpeed(aggregateSpeedBytesPerSec, i18n.language)}
                </span>
                <MiniSpeedChart
                  samples={aggregateSpeedHistory}
                  height={36}
                  ariaLabel={t("pages.active.speedChartTitle")}
                  className="my-0.5"
                />
                <span className="font-body text-[11px] leading-4 text-dd-text-muted tabular-nums pt-1 border-t border-dd-border">
                  {storageLabel}
                </span>
              </div>
              <SidebarItem
                label={t("sidebar.settingsAndRules")}
                icon={<IconSettingsOutline className="w-4 h-4" />}
                layoutId="sidebar-active-pill"
                active={normalizedPath === "/settings"}
                onPress={() => navigate("/settings")}
              />
            </div>
          </LayoutGroup>
        </aside>

        {/* Main Content Floating Pure-White Sheet */}
        <ScrollArea className="flex-1 mr-2 mb-2 rounded-xl bg-dd-bg border border-dd-border shadow-[0_1px_4px_rgba(24,28,50,0.05)] dark:shadow-none min-w-0 overflow-x-hidden">
          <div className="p-gutter-md lg:p-gutter-xl min-h-full min-w-0 w-full flex flex-col">
            <ErrorBoundary onReset={() => navigate("/active")}>
              <m.main
                key={normalizedPath}
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
                className="flex flex-col flex-1 min-h-0 min-w-0 w-full"
              >
                {children}
              </m.main>
            </ErrorBoundary>
          </div>
        </ScrollArea>
      </div>

      <AddNewDownloadDialog />

      <PowerCountdownDialog />

      <ManageLibrariesDialog
        isOpen={manageLibrariesOpen}
        onOpenChange={setManageLibrariesOpen}
      />

      {dragActive ? (
        <div
          aria-hidden="true"
          className="fixed inset-4 z-40 rounded-xl border-2 border-dashed border-dd-primary bg-dd-surface/90 flex flex-col items-center justify-center gap-gutter-xs pointer-events-none"
        >
          <span className="font-title text-title-md text-dd-text">
            {t("addUrl.dropTitle")}
          </span>
          <span className="font-body text-body-sm text-dd-text-muted">
            {t("addUrl.dropDesc")}
          </span>
        </div>
      ) : null}
    </div>
  );
}
