import { useEffect, useMemo, useState } from "react";
import type { SortDescriptor } from "react-aria-components";
import { useTranslation } from "react-i18next";
import { useLocation } from "wouter";
import type {
  DownloadItem_Serialize,
  DownloadQueue,
} from "../../lib/bindings";
import { formatBytes, formatNumber, formatSpeed } from "../../lib/format";
import {
  ipcDeleteQueue,
  ipcListDownloadQueueMap,
  ipcListQueues,
  ipcSaveExportTextFile,
  ipcUpsertQueue,
} from "../../lib/ipc";
import type { AppMetadata } from "../../lib/tauri";
import { useAppSearch, useDownloadsData } from "../../lib/useAppData";
import { useAppStore } from "../../stores/appStore";
import {
  AlertDialog,
  AnimatedBytes,
  AnimatedNumber,
  addToast,
  Badge,
  Button,
  Card,
  Dialog,
  EmptyState,
  IconAdd,
  IconCheckCircleOutline,
  IconCleaningServicesOutline,
  IconDeleteOutline,
  IconDownload,
  IconEditCalendarOutline,
  IconErrorOutline,
  IconFolderOpenOutline,
  IconLink,
  IconModeNightOutline,
  IconPauseCircleOutline,
  IconPlayArrow,
  IconRestartAlt,
  IconScheduleOutline,
  IconSearch,
  IconSpeedOutline,
  IconSwapVert,
  IconUpload,
  Menu,
  type MenuEntry,
  SpeedChart,
  Switch,
  TextField,
} from "../../ui";
import { DownloadQueueTable } from "./DownloadQueueTable";
import {
  computeAggregateRemainingBytes,
  computeEtaSeconds,
  type DownloadSortField,
  filterDownloadsBySearch,
  formatEtaDuration,
  isActiveTransferStatus,
  sortDownloads,
} from "./downloadFormatters";

type DownloadListView = "all" | "active" | "paused" | "completed" | "scheduled";

export interface DownloadsPageProps {
  view: DownloadListView;
  metadata: AppMetadata;
}

const DEFAULT_SORT_FIELD: Record<DownloadListView, DownloadSortField> = {
  all: "added",
  active: "speed",
  paused: "added",
  completed: "completed",
  scheduled: "scheduled",
};

const SORT_OPTIONS_BY_VIEW: Record<DownloadListView, DownloadSortField[]> = {
  all: ["added", "name", "size", "progress"],
  active: ["speed", "progress", "size", "name"],
  paused: ["added", "progress", "size", "name"],
  completed: ["completed", "size", "name"],
  scheduled: ["scheduled", "priority", "size", "name"],
};

function renderDownloadsEmptyIcon(view: DownloadListView, hasSearch: boolean) {
  const iconClass = "w-6 h-6 text-dd-text-muted";
  const inner = hasSearch ? (
    <IconSearch aria-hidden="true" className={iconClass} />
  ) : view === "active" ? (
    <IconSpeedOutline aria-hidden="true" className={iconClass} />
  ) : view === "paused" ? (
    <IconPauseCircleOutline aria-hidden="true" className={iconClass} />
  ) : view === "completed" ? (
    <IconCheckCircleOutline aria-hidden="true" className={iconClass} />
  ) : view === "scheduled" ? (
    <IconScheduleOutline aria-hidden="true" className={iconClass} />
  ) : (
    <IconDownload aria-hidden="true" className={iconClass} />
  );

  return (
    <span className="w-12 h-12 rounded-xl bg-dd-surface-container border border-dd-border flex items-center justify-center">
      {inner}
    </span>
  );
}

export function DownloadsPage({ view, metadata }: DownloadsPageProps) {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const [, navigate] = useLocation();
  const { searchQuery } = useAppSearch();
  const {
    downloads,
    activeCount,
    activeConnections,
    aggregateSpeedBytesPerSec,
    aggregateSpeedHistory,
    settings,
    updateSettings,
    pauseAllDownloads,
    resumeAllDownloads,
    startQueueNow,
    clearPausedDownloads,
    clearCompletedDownloads,
    exportHistoryReport,
    resumeDownload,
    removeDownloads,
    openDownloadFolder,
  } = useDownloadsData();

  const [peakSpeed, setPeakSpeed] = useState(0);
  const [sortDescriptor, setSortDescriptor] = useState<SortDescriptor>({
    column: DEFAULT_SORT_FIELD[view],
    direction: "descending",
  });
  const [confirmClearPaused, setConfirmClearPaused] = useState(false);
  const [confirmClearHistory, setConfirmClearHistory] = useState(false);
  const [queues, setQueues] = useState<DownloadQueue[]>([]);
  const [queueMap, setQueueMap] = useState<Record<string, string>>({});
  const [selectedQueueId, setSelectedQueueId] = useState<string>("all");
  const [queueDialogOpen, setQueueDialogOpen] = useState(false);
  const [newQueueName, setNewQueueName] = useState("");
  const [newQueueConcurrent, setNewQueueConcurrent] = useState("2");
  const [newQueueSpeedKbps, setNewQueueSpeedKbps] = useState("");
  const [newQueueError, setNewQueueError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void Promise.all([ipcListQueues(), ipcListDownloadQueueMap()])
      .then(([qList, qMap]) => {
        if (!active) return;
        setQueues(qList);
        setQueueMap(qMap);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [downloads.length]);

  // Track view switch default sort
  useEffect(() => {
    setSortDescriptor({
      column: DEFAULT_SORT_FIELD[view],
      direction: "descending",
    });
  }, [view]);

  // Track session peak speed safely
  useEffect(() => {
    if (aggregateSpeedBytesPerSec > peakSpeed) {
      setPeakSpeed(aggregateSpeedBytesPerSec);
    } else if (activeCount === 0 && aggregateSpeedBytesPerSec === 0) {
      setPeakSpeed(0);
    }
  }, [activeCount, aggregateSpeedBytesPerSec, peakSpeed]);

  const viewFiltered = useMemo(() => {
    const base = (() => {
      switch (view) {
        case "active":
          return downloads.filter((d) => isActiveTransferStatus(d.status));
        case "paused":
          return downloads.filter((d) => d.status === "paused");
        case "completed":
          return downloads.filter((d) => d.status === "completed");
        case "scheduled":
          return downloads.filter((d) => d.status === "scheduled");
        default:
          return downloads;
      }
    })();
    if (
      (view === "all" || view === "scheduled") &&
      selectedQueueId !== "all"
    ) {
      return base.filter(
        (item) => (queueMap[item.id] ?? "main") === selectedQueueId,
      );
    }
    return base;
  }, [downloads, queueMap, selectedQueueId, view]);

  const handleExportUrlsTxt = () => {
    const seen = new Set<string>();
    const lines: string[] = [];
    for (const item of displayedRows) {
      const trimmed = item.url.trim();
      if (trimmed && !seen.has(trimmed)) {
        seen.add(trimmed);
        lines.push(trimmed);
      }
    }
    if (lines.length === 0) return;
    const content = `${lines.join("\r\n")}\r\n`;
    void ipcSaveExportTextFile(
      `dropdock-${view}-urls.txt`,
      content,
      "txt",
    )
      .then((saved) => {
        if (saved !== null) {
          addToast({
            title: t("toolbar.exportedTxtToast", { count: lines.length }),
            tone: "success",
          });
        }
      })
      .catch((err) =>
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        }),
      );
  };

  const handleCreateQueue = () => {
    const trimmed = newQueueName.trim();
    if (!trimmed) {
      setNewQueueError(t("downloads.queues.nameRequired"));
      return;
    }
    const maxConcurrent = Math.max(
      1,
      Math.min(32, Number.parseInt(newQueueConcurrent, 10) || 2),
    );
    const speedNum = newQueueSpeedKbps.trim()
      ? Number.parseInt(newQueueSpeedKbps, 10)
      : null;
    if (speedNum !== null && (Number.isNaN(speedNum) || speedNum <= 0)) {
      setNewQueueError(t("downloads.queues.speedInvalid"));
      return;
    }
    const now = Date.now();
    const id = `q-${trimmed
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "")}-${now.toString(36).slice(-4)}`;
    const nextQueue: DownloadQueue = {
      id,
      name: trimmed,
      maxConcurrent,
      speedLimitKbps: speedNum,
      position: queues.length,
      isBuiltin: false,
      createdAt: now,
      updatedAt: now,
    };
    void ipcUpsertQueue(nextQueue)
      .then((saved) => {
        setQueues((prev) => [...prev, saved]);
        setQueueDialogOpen(false);
        setNewQueueName("");
        setNewQueueConcurrent("2");
        setNewQueueSpeedKbps("");
        setNewQueueError(null);
        addToast({
          title: t("downloads.queues.createdToast", { name: saved.name }),
          tone: "success",
        });
      })
      .catch((err) =>
        setNewQueueError(err instanceof Error ? err.message : String(err)),
      );
  };

  const handleDeleteCustomQueue = (queue: DownloadQueue) => {
    if (queue.isBuiltin) return;
    void ipcDeleteQueue(queue.id)
      .then(() => {
        setQueues((prev) => prev.filter((q) => q.id !== queue.id));
        if (selectedQueueId === queue.id) {
          setSelectedQueueId("all");
        }
        addToast({
          title: t("downloads.queues.deletedToast", { name: queue.name }),
          tone: "info",
        });
      })
      .catch((err) =>
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        }),
      );
  };

  const failedItems = useMemo(() => {
    if (view !== "active") return [];
    const failed = downloads.filter((d) => d.status === "failed");
    return filterDownloadsBySearch(failed, searchQuery);
  }, [downloads, searchQuery, view]);

  const displayedRows = useMemo(() => {
    const searched = filterDownloadsBySearch(viewFiltered, searchQuery);
    const field = (sortDescriptor.column ??
      DEFAULT_SORT_FIELD[view]) as DownloadSortField;
    const direction = sortDescriptor.direction ?? "descending";
    return sortDownloads(searched, field, direction);
  }, [searchQuery, sortDescriptor, view, viewFiltered]);

  const remainingBytes = useMemo(
    () => computeAggregateRemainingBytes(viewFiltered),
    [viewFiltered],
  );
  const aggregateEtaSeconds = useMemo(
    () => computeEtaSeconds(0, remainingBytes, aggregateSpeedBytesPerSec),
    [aggregateSpeedBytesPerSec, remainingBytes],
  );
  const scheduledTotalBytes = useMemo(
    () =>
      view === "scheduled"
        ? viewFiltered.reduce(
            (sum, item) => sum + (item.totalBytes ?? item.downloadedBytes),
            0,
          )
        : 0,
    [view, viewFiltered],
  );

  const badgeCountValue = view === "active" ? activeCount : viewFiltered.length;
  const countText = formatNumber(badgeCountValue, locale);
  const title = t(`pages.${view}.title`);
  const badgeText = t(`pages.${view}.badge`, { count: countText });

  const currentSortField = (sortDescriptor.column ??
    DEFAULT_SORT_FIELD[view]) as DownloadSortField;
  const sortMenuItems: MenuEntry[] = SORT_OPTIONS_BY_VIEW[view].map(
    (field) => ({
      id: field,
      label: t(`downloads.sortFields.${field}`),
    }),
  );

  const openAddModal = useAppStore((s) => s.openAddModal);

  const handleSortMenuSelect = (id: string) => {
    const nextField = id as DownloadSortField;
    setSortDescriptor((prev) => ({
      column: nextField,
      direction:
        prev.column === nextField && prev.direction === "descending"
          ? "ascending"
          : "descending",
    }));
  };

  const speedLimitLabel =
    settings.speedLimitKbps && settings.speedLimitKbps > 0
      ? `${formatNumber(settings.speedLimitKbps, locale)} KB/s`
      : t("toolbar.uncapped");

  return (
    <div className="flex flex-col gap-gutter-xl flex-1 min-h-0">
      {/* Page Header & Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-gutter-md shrink-0">
        <div className="flex items-center gap-gutter-md">
          <h1 className="font-headline text-headline-lg text-dd-text">
            {title}
          </h1>
          <Badge>{badgeText}</Badge>
        </div>

        <div className="flex flex-wrap items-center gap-gutter-sm">
          {view === "all" || view === "active" ? (
            <>
              <Button variant="primary" onPress={() => openAddModal()}>
                <IconAdd aria-hidden="true" className="w-4 h-4" />
                <span>{t("toolbar.newUrl")}</span>
              </Button>
              <Button variant="secondary" onPress={() => navigate("/grabber")}>
                <IconLink aria-hidden="true" className="w-4 h-4" />
                <span>{t("toolbar.linkGrabber")}</span>
              </Button>
            </>
          ) : null}

          {view === "active" || view === "all" ? (
            <>
              <Button
                variant="secondary"
                isDisabled={activeCount === 0}
                onPress={() =>
                  void pauseAllDownloads().then(() => {
                    addToast({
                      title: t("downloads.toasts.pausedAll"),
                      tone: "info",
                    });
                  })
                }
              >
                <IconPauseCircleOutline
                  aria-hidden="true"
                  className="w-4 h-4"
                />
                <span>{t("toolbar.pauseAll")}</span>
              </Button>
              {view === "active" ? (
                <Button
                  variant="secondary"
                  onPress={() => navigate("/settings")}
                >
                  <IconSpeedOutline aria-hidden="true" className="w-4 h-4" />
                  <span>
                    {t("toolbar.speedLimit", { limit: speedLimitLabel })}
                  </span>
                </Button>
              ) : null}
            </>
          ) : null}

          {view === "paused" ? (
            <>
              <Button
                variant="secondary"
                isDisabled={viewFiltered.length === 0}
                onPress={() =>
                  void resumeAllDownloads().then(() => {
                    addToast({
                      title: t("downloads.toasts.resumedAll"),
                      tone: "info",
                    });
                  })
                }
              >
                <IconPlayArrow aria-hidden="true" className="w-4 h-4" />
                <span>{t("toolbar.resumeAll")}</span>
              </Button>
              <Button
                variant="secondary"
                isDisabled={viewFiltered.length === 0}
                onPress={() => setConfirmClearPaused(true)}
              >
                <IconDeleteOutline aria-hidden="true" className="w-4 h-4" />
                <span>{t("toolbar.clearPaused")}</span>
              </Button>
            </>
          ) : null}

          {view === "completed" ? (
            <>
              <Button
                variant="secondary"
                onPress={() => void openDownloadFolder({})}
              >
                <IconFolderOpenOutline aria-hidden="true" className="w-4 h-4" />
                <span>{t("toolbar.openDownloadsFolder")}</span>
              </Button>
              <Menu
                aria-label={t("toolbar.exportHistory")}
                items={[
                  { id: "csv", label: t("toolbar.exportCsv") },
                  { id: "json", label: t("toolbar.exportJson") },
                  { id: "txt", label: t("toolbar.exportTxt") },
                ]}
                onAction={(fmt) => {
                  if (fmt === "txt") {
                    handleExportUrlsTxt();
                    return;
                  }
                  const chosen = fmt === "json" ? "json" : "csv";
                  void exportHistoryReport(chosen)
                    .then((res) => {
                      if (res.savedPath !== null) {
                        addToast({
                          title:
                            chosen === "csv"
                              ? t("toolbar.exportedCsvToast")
                              : t("toolbar.exportedJsonToast"),
                          tone: "success",
                        });
                      }
                    })
                    .catch((err) =>
                      addToast({
                        title: err instanceof Error ? err.message : String(err),
                        tone: "error",
                      }),
                    );
                }}
                trigger={
                  <Button
                    variant="secondary"
                    isDisabled={viewFiltered.length === 0}
                  >
                    <IconUpload aria-hidden="true" className="w-4 h-4" />
                    <span>{t("toolbar.exportHistory")}</span>
                  </Button>
                }
              />
              <Button
                variant="secondary"
                isDisabled={viewFiltered.length === 0}
                onPress={() => setConfirmClearHistory(true)}
              >
                <IconCleaningServicesOutline
                  aria-hidden="true"
                  className="w-4 h-4"
                />
                <span>{t("toolbar.clearHistory")}</span>
              </Button>
            </>
          ) : null}

          {view === "scheduled" ? (
            <>
              <Button
                variant="secondary"
                onPress={() => openAddModal([], true)}
              >
                <IconAdd aria-hidden="true" className="w-4 h-4" />
                <span>{t("toolbar.scheduleUrl")}</span>
              </Button>
              <Button
                variant="secondary"
                isDisabled={viewFiltered.length === 0}
                onPress={() =>
                  void startQueueNow().then(() => {
                    addToast({
                      title: t("downloads.toasts.queueStarted"),
                      tone: "success",
                    });
                  })
                }
              >
                <IconPlayArrow aria-hidden="true" className="w-4 h-4" />
                <span>{t("toolbar.startQueueNow")}</span>
              </Button>
              <Button variant="secondary" onPress={() => navigate("/settings")}>
                <IconEditCalendarOutline
                  aria-hidden="true"
                  className="w-4 h-4"
                />
                <span>{t("toolbar.editWindow")}</span>
              </Button>
            </>
          ) : null}

          {view === "all" || view === "paused" ? (
            <Button
              variant="secondary"
              isDisabled={displayedRows.length === 0}
              onPress={handleExportUrlsTxt}
            >
              <IconUpload aria-hidden="true" className="w-4 h-4" />
              <span>{t("toolbar.exportTxt")}</span>
            </Button>
          ) : null}

          {view !== "paused" ? (
            <Menu
              aria-label="Sort downloads"
              items={sortMenuItems}
              onAction={handleSortMenuSelect}
              trigger={
                <Button variant="secondary">
                  <IconSwapVert aria-hidden="true" className="w-4 h-4" />
                  <span>
                    {t("toolbar.sortBy", {
                      field: t(`downloads.sortFields.${currentSortField}`),
                    })}
                  </span>
                </Button>
              }
            />
          ) : null}
        </div>
      </div>

      {/* Active Transfer Summary Strip + Live Speed Curve */}
      {view === "active" ? (
        <div className="flex flex-col gap-gutter-md shrink-0">
          <section
            aria-label="Transfer summary"
            className="grid grid-cols-1 md:grid-cols-3 gap-gutter-md lg:gap-gutter-lg items-stretch shrink-0"
          >
            <Card className="h-full flex flex-col justify-between gap-gutter-xs">
              <span className="font-label text-label-md text-dd-text-muted">
                {t("pages.active.aggregateSpeed")}
              </span>
              <div className="flex items-baseline justify-between gap-gutter-sm">
                <AnimatedBytes
                  bytes={aggregateSpeedBytesPerSec}
                  locales={locale}
                  perSecond
                  className="font-headline text-headline-lg text-dd-text"
                />
                <span className="font-body text-body-sm text-dd-text-muted tabular-nums">
                  {t("pages.active.peakSpeed", {
                    speed: formatSpeed(peakSpeed, locale),
                  })}
                </span>
              </div>
            </Card>

            <Card className="h-full flex flex-col justify-between gap-gutter-xs">
              <span className="font-label text-label-md text-dd-text-muted">
                {t("pages.active.activeConnections")}
              </span>
              <div className="flex items-baseline justify-between gap-gutter-sm">
                <span className="font-headline text-headline-lg text-dd-text tabular-nums">
                  <AnimatedNumber value={activeConnections} locales={locale} />{" "}
                  / {formatNumber(settings.totalConnections, locale)}
                </span>
                <span className="font-body text-body-sm text-dd-text-muted tabular-nums">
                  {t("pages.active.threadsMax", {
                    count: settings.connectionsPerDownload,
                  })}
                </span>
              </div>
            </Card>

            <Card className="h-full flex flex-col justify-between gap-gutter-xs">
              <span className="font-label text-label-md text-dd-text-muted">
                {t("pages.active.estimatedCompletion")}
              </span>
              <div className="flex items-baseline justify-between gap-gutter-sm">
                <span className="font-headline text-headline-lg text-dd-text tabular-nums">
                  {formatEtaDuration(aggregateEtaSeconds)}
                </span>
                <span className="font-body text-body-sm text-dd-text-muted tabular-nums">
                  {t("pages.active.remaining", {
                    size: formatBytes(remainingBytes, locale),
                  })}
                </span>
              </div>
            </Card>
          </section>

          {activeCount > 0 || aggregateSpeedHistory.length > 0 ? (
            <SpeedChart
              samples={aggregateSpeedHistory}
              locale={locale}
              height={96}
              title={t("pages.active.speedChartTitle")}
              emptyLabel={t("pages.active.speedChartWaiting")}
              currentLabel={t("pages.active.speedChartCurrent")}
              avgLabel={t("pages.active.speedChartAvg")}
              peakLabel={t("pages.active.speedChartPeak")}
            />
          ) : null}
        </div>
      ) : null}

      {/* Named Queues Strip (All Downloads & Scheduled) */}
      {(view === "all" || view === "scheduled") && queues.length > 0 ? (
        <div
          role="group"
          aria-label={t("downloads.queues.label")}
          className="flex flex-wrap items-center gap-gutter-sm shrink-0"
        >
          <Button
            variant={selectedQueueId === "all" ? "primary" : "secondary"}
            size="sm"
            onPress={() => setSelectedQueueId("all")}
          >
            <span>{t("downloads.queues.all")}</span>
          </Button>
          {queues.map((q) => (
            <div key={q.id} className="inline-flex items-center gap-0.5">
              <Button
                variant={selectedQueueId === q.id ? "primary" : "secondary"}
                size="sm"
                onPress={() => setSelectedQueueId(q.id)}
              >
                <span>{q.name}</span>
              </Button>
              {!q.isBuiltin ? (
                <Button
                  variant="ghost"
                  size="sm"
                  aria-label={t("downloads.queues.deleteAria", { name: q.name })}
                  onPress={() => handleDeleteCustomQueue(q)}
                  className="px-1.5"
                >
                  <IconDeleteOutline aria-hidden="true" className="w-3.5 h-3.5" />
                </Button>
              ) : null}
            </div>
          ))}
          <Button
            variant="ghost"
            size="sm"
            onPress={() => {
              setNewQueueError(null);
              setQueueDialogOpen(true);
            }}
          >
            <IconAdd aria-hidden="true" className="w-3.5 h-3.5" />
            <span>{t("downloads.queues.newQueue")}</span>
          </Button>
        </div>
      ) : null}

      {/* Scheduled Off-Peak Window Card */}
      {view === "scheduled" ? (
        <Card variant="action" className="shrink-0">
          <div className="flex items-center gap-gutter-lg">
            <span className="w-10 h-10 rounded bg-dd-surface-container flex items-center justify-center shrink-0">
              <IconModeNightOutline className="w-4 h-4 text-dd-text" />
            </span>
            <div className="flex flex-col gap-0.5">
              <h2 className="font-title text-title-md text-dd-text">
                {t("pages.scheduled.windowTitle")}
              </h2>
              <p className="font-body text-body-sm text-dd-text-muted tabular-nums">
                {t("pages.scheduled.windowDesc", {
                  total: formatBytes(scheduledTotalBytes, locale),
                })}{" "}
                · {settings.scheduleStartTime}–{settings.scheduleStopTime}
              </p>
            </div>
          </div>

          <div className="flex items-center gap-gutter-md">
            <span className="font-label text-label-md text-dd-text-muted">
              {t("pages.scheduled.autoStartEnabled")}
            </span>
            <Switch
              aria-label={t("pages.scheduled.windowTitle")}
              isSelected={settings.scheduleWindowEnabled}
              onChange={(checked) =>
                void updateSettings({ scheduleWindowEnabled: checked })
              }
            />
          </div>
        </Card>
      ) : null}

      {/* Queue Surface / Empty State */}
      {displayedRows.length === 0 && failedItems.length === 0 ? (
        <div className="w-full flex-1 bg-dd-surface border border-dd-border rounded-lg shadow-[0_1px_2px_rgba(0,0,0,0.03)] dark:shadow-none flex items-center justify-center">
          <EmptyState
            icon={renderDownloadsEmptyIcon(view, searchQuery.trim().length > 0)}
            title={t(`pages.${view}.emptyTitle`)}
            description={t(`pages.${view}.emptyDesc`, {
              name: metadata.name,
              version: metadata.version,
            })}
          />
        </div>
      ) : (
        <div className="flex flex-col gap-gutter-lg flex-1 min-h-0 min-w-0 w-full">
          {displayedRows.length > 0 ? (
            <DownloadQueueTable
              key={view}
              rows={displayedRows}
              variant={view}
              sortDescriptor={sortDescriptor}
              onSortChange={setSortDescriptor}
              emptyState={
                <EmptyState
                  icon={renderDownloadsEmptyIcon(
                    view,
                    searchQuery.trim().length > 0,
                  )}
                  title={t(`pages.${view}.emptyTitle`)}
                  description={t(`pages.${view}.emptyDesc`, {
                    name: metadata.name,
                    version: metadata.version,
                  })}
                />
              }
            />
          ) : null}

          {/* Failed Transfers Bottom Section (Active Downloads view only) */}
          {view === "active" && failedItems.length > 0 ? (
            <section
              aria-label={t("downloads.failedSection.title")}
              className="flex flex-col gap-gutter-sm shrink-0"
            >
              <div className="flex items-center gap-gutter-sm">
                <IconErrorOutline
                  aria-hidden="true"
                  className="w-4 h-4 text-dd-error"
                />
                <h2 className="font-title text-title-md text-dd-text">
                  {t("downloads.failedSection.title")}
                </h2>
                <Badge variant="error">
                  {t("downloads.failedSection.badge", {
                    count: formatNumber(failedItems.length, locale),
                  })}
                </Badge>
              </div>
              <div className="bg-dd-surface border border-dd-border rounded-lg divide-y divide-dd-border overflow-hidden">
                {failedItems.map((item) => (
                  <FailedTransferRow
                    key={item.id}
                    item={item}
                    onInspect={() => navigate(`/downloads/${item.id}`)}
                    onRetry={() => void resumeDownload(item.id)}
                    onRemove={() =>
                      void removeDownloads([item.id], false, false)
                    }
                  />
                ))}
              </div>
            </section>
          ) : null}
        </div>
      )}

      <AlertDialog
        isOpen={confirmClearPaused}
        onOpenChange={setConfirmClearPaused}
        title={t("downloads.dialogs.clearPausedTitle")}
        description={t("downloads.dialogs.clearPausedDesc")}
        confirmLabel={t("downloads.dialogs.clearPausedConfirm")}
        cancelLabel={t("downloads.dialogs.cancel")}
        tone="danger"
        onConfirm={() => {
          void clearPausedDownloads().then((removed) => {
            addToast({
              title: t("downloads.toasts.clearedPaused", { count: removed }),
              tone: "info",
            });
          });
        }}
      />

      <AlertDialog
        isOpen={confirmClearHistory}
        onOpenChange={setConfirmClearHistory}
        title={t("downloads.dialogs.clearHistoryTitle")}
        description={t("downloads.dialogs.clearHistoryDesc")}
        confirmLabel={t("downloads.dialogs.clearHistoryConfirm")}
        cancelLabel={t("downloads.dialogs.cancel")}
        tone="danger"
        onConfirm={() => {
          void clearCompletedDownloads().then(() => {
            addToast({
              title: t("downloads.toasts.clearedHistory"),
              tone: "info",
            });
          });
        }}
      />

      <Dialog
        isOpen={queueDialogOpen}
        onOpenChange={setQueueDialogOpen}
        title={t("downloads.queues.dialogTitle")}
        description={t("downloads.queues.dialogDesc")}
        size="sm"
        footer={
          <>
            <Button variant="ghost" onPress={() => setQueueDialogOpen(false)}>
              {t("downloads.dialogs.cancel")}
            </Button>
            <Button variant="primary" onPress={handleCreateQueue}>
              {t("downloads.queues.saveQueue")}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-gutter-md">
          <TextField
            label={t("downloads.queues.nameLabel")}
            value={newQueueName}
            onChange={(val) => {
              setNewQueueName(val);
              setNewQueueError(null);
            }}
            placeholder={t("downloads.queues.namePlaceholder")}
          />
          <TextField
            label={t("downloads.queues.concurrentLabel")}
            value={newQueueConcurrent}
            onChange={setNewQueueConcurrent}
            mono
          />
          <TextField
            label={t("downloads.queues.speedLimitLabel")}
            value={newQueueSpeedKbps}
            onChange={(val) => {
              setNewQueueSpeedKbps(val);
              setNewQueueError(null);
            }}
            errorMessage={newQueueError ?? undefined}
            mono
          />
        </div>
      </Dialog>
    </div>
  );
}

function FailedTransferRow({
  item,
  onInspect,
  onRetry,
  onRemove,
}: {
  item: DownloadItem_Serialize;
  onInspect: () => void;
  onRetry: () => void;
  onRemove: () => void;
}) {
  const { t, i18n } = useTranslation();
  const reason =
    item.errorMessage?.trim() || t("downloads.failedSection.reasonFallback");

  return (
    <div className="px-gutter-lg py-gutter-md flex items-center justify-between gap-gutter-md hover:bg-dd-surface-low transition-colors duration-100 ease-state-change">
      <div className="flex flex-col min-w-0">
        <div className="flex items-center gap-gutter-sm min-w-0">
          <span className="font-body text-body-md text-dd-text font-medium truncate">
            {item.filename}
          </span>
          <Badge variant="error">
            {t("downloads.status.failed")} · {reason}
          </Badge>
        </div>
        <span className="font-mono text-mono-sm text-dd-text-muted truncate">
          {item.url} · {formatBytes(item.downloadedBytes, i18n.language)}
        </span>
      </div>
      <div className="flex items-center gap-gutter-sm shrink-0">
        <Button variant="secondary" onPress={onRetry}>
          <IconRestartAlt className="w-4 h-4" />
          <span>{t("downloads.failedSection.retry")}</span>
        </Button>
        <Button variant="ghost" onPress={onInspect}>
          <span>{t("downloads.menu.properties")}</span>
        </Button>
        <Button variant="ghost" onPress={onRemove}>
          <IconDeleteOutline className="w-4 h-4" />
          <span>{t("downloads.failedSection.remove")}</span>
        </Button>
      </div>
    </div>
  );
}
