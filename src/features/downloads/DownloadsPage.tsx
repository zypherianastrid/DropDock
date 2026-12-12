import { useEffect, useMemo, useState } from "react";
import type { SortDescriptor } from "react-aria-components";
import { useTranslation } from "react-i18next";
import { useLocation } from "wouter";
import type { DownloadItem_Serialize } from "../../lib/bindings";
import { formatBytes, formatNumber, formatSpeed } from "../../lib/format";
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
  }, [downloads, view]);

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
              <Button variant="secondary" onPress={() => openAddModal()}>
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
                ]}
                onAction={(fmt) => {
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
