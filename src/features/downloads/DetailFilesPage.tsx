import { useEffect, useMemo, useState } from "react";
import type { SortDescriptor } from "react-aria-components";
import { useTranslation } from "react-i18next";
import { resolveFileTypeMeta } from "../../lib/fileExtensions";
import { formatBytes, formatNumber } from "../../lib/format";
import { useAppSearch, useDownloadsData } from "../../lib/useAppData";
import { useAppStore } from "../../stores/appStore";
import {
  addToast,
  Badge,
  Button,
  EmptyState,
  IconAdd,
  IconButton,
  IconChevronLeft,
  IconChevronRight,
  IconHubOutline,
  IconSearch,
  IconSwapVert,
  IconTableChartOutline,
  IconUpload,
  Menu,
  type MenuEntry,
  ScrollArea,
  SegmentedControl,
} from "../../ui";
import { CategoryIcon } from "./CategoryIcon";
import { DownloadDetailView } from "./DownloadDetailPage";
import {
  type DownloadSortField,
  filterDownloadsBySearch,
  isActiveTransferStatus,
  sortDownloads,
} from "./downloadFormatters";

type DetailFilter = "all" | "completed" | "active" | "paused";

const PAGE_SIZE = 15;

const DETAIL_SORT_FIELDS: DownloadSortField[] = [
  "added",
  "name",
  "size",
  "progress",
  "completed",
];

export function DetailFilesPage() {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const { searchQuery } = useAppSearch();
  const { downloads, exportHistoryReport } = useDownloadsData();
  const openAddModal = useAppStore((s) => s.openAddModal);
  const [filter, setFilter] = useState<DetailFilter>("all");
  const [sortDescriptor, setSortDescriptor] = useState<SortDescriptor>({
    column: "added",
    direction: "descending",
  });
  const [page, setPage] = useState(1);
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const statusFiltered = useMemo(() => {
    switch (filter) {
      case "completed":
        return downloads.filter((d) => d.status === "completed");
      case "active":
        return downloads.filter((d) => isActiveTransferStatus(d.status));
      case "paused":
        return downloads.filter((d) => d.status === "paused");
      default:
        return downloads;
    }
  }, [downloads, filter]);

  const displayedRows = useMemo(() => {
    const searched = filterDownloadsBySearch(statusFiltered, searchQuery);
    const field = (sortDescriptor.column ?? "added") as DownloadSortField;
    const direction = sortDescriptor.direction ?? "descending";
    return sortDownloads(searched, field, direction);
  }, [searchQuery, sortDescriptor, statusFiltered]);

  const totalPages = Math.max(1, Math.ceil(displayedRows.length / PAGE_SIZE));
  const safePage = Math.min(page, totalPages);

  useEffect(() => {
    if (page !== safePage) {
      setPage(safePage);
    }
  }, [page, safePage]);

  const pageStartIndex = (safePage - 1) * PAGE_SIZE;
  const pageRows = useMemo(
    () => displayedRows.slice(pageStartIndex, pageStartIndex + PAGE_SIZE),
    [displayedRows, pageStartIndex],
  );

  // Keep selectedId valid and synced with active page when selection disappears
  useEffect(() => {
    if (displayedRows.length === 0) {
      if (selectedId !== null) setSelectedId(null);
      return;
    }
    const foundIdx = selectedId
      ? displayedRows.findIndex((item) => item.id === selectedId)
      : -1;
    if (foundIdx === -1) {
      const fallback = pageRows[0] ?? displayedRows[0];
      if (fallback) {
        setSelectedId(fallback.id);
      }
    }
  }, [displayedRows, pageRows, selectedId]);

  const activeSelectedIndex = selectedId
    ? displayedRows.findIndex((item) => item.id === selectedId)
    : -1;
  const activeItemId =
    activeSelectedIndex >= 0
      ? displayedRows[activeSelectedIndex]?.id
      : (pageRows[0]?.id ?? null);

  const selectByGlobalIndex = (targetIdx: number) => {
    const target = displayedRows[targetIdx];
    if (!target) return;
    setSelectedId(target.id);
    const targetPage = Math.floor(targetIdx / PAGE_SIZE) + 1;
    if (targetPage !== safePage) {
      setPage(targetPage);
    }
  };

  const handleFilterChange = (next: DetailFilter) => {
    setFilter(next);
    setPage(1);
  };

  const handleSortMenuSelect = (id: string) => {
    const nextField = id as DownloadSortField;
    setSortDescriptor((prev) => ({
      column: nextField,
      direction:
        prev.column === nextField && prev.direction === "descending"
          ? "ascending"
          : "descending",
    }));
    setPage(1);
  };

  const completedCount = useMemo(
    () => downloads.filter((d) => d.status === "completed").length,
    [downloads],
  );

  const countText = formatNumber(displayedRows.length, locale);
  const currentSortField = (sortDescriptor.column ??
    "added") as DownloadSortField;
  const sortMenuItems: MenuEntry[] = DETAIL_SORT_FIELDS.map((field) => ({
    id: field,
    label: t(`downloads.sortFields.${field}`),
  }));

  const rangeStart = displayedRows.length === 0 ? 0 : pageStartIndex + 1;
  const rangeEnd = Math.min(
    pageStartIndex + pageRows.length,
    displayedRows.length,
  );

  const hasSearch = searchQuery.trim().length > 0;
  const emptyIcon = (
    <span className="w-12 h-12 rounded-xl bg-dd-surface-container border border-dd-border flex items-center justify-center">
      {hasSearch ? (
        <IconSearch aria-hidden="true" className="w-6 h-6 text-dd-text-muted" />
      ) : (
        <IconTableChartOutline
          aria-hidden="true"
          className="w-6 h-6 text-dd-text-muted"
        />
      )}
    </span>
  );

  return (
    <div className="flex flex-col gap-gutter-lg flex-1 min-h-0 min-w-0 w-full">
      <div className="flex flex-wrap items-center justify-between gap-gutter-md shrink-0">
        <div className="flex items-center gap-gutter-md">
          <h1 className="font-headline text-headline-lg text-dd-text">
            {t("pages.details.title")}
          </h1>
          <Badge>{t("pages.details.badge", { count: countText })}</Badge>
        </div>

        <div className="flex flex-wrap items-center gap-gutter-sm">
          <SegmentedControl<DetailFilter>
            aria-label={t("pages.details.filterLabel")}
            value={filter}
            onChange={handleFilterChange}
            options={[
              { value: "all", label: t("pages.details.filterAll") },
              { value: "completed", label: t("pages.details.filterCompleted") },
              { value: "active", label: t("pages.details.filterActive") },
              { value: "paused", label: t("pages.details.filterPaused") },
            ]}
          />
          <Button variant="primary" onPress={() => openAddModal()}>
            <IconAdd aria-hidden="true" className="w-4 h-4" />
            <span>{t("toolbar.newUrl")}</span>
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
              <Button variant="secondary" isDisabled={completedCount === 0}>
                <IconUpload aria-hidden="true" className="w-4 h-4" />
                <span>{t("toolbar.exportHistory")}</span>
              </Button>
            }
          />
          <Menu
            aria-label="Sort detail files"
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
        </div>
      </div>

      {displayedRows.length === 0 ? (
        <div className="w-full flex-1 bg-dd-surface border border-dd-border rounded-lg shadow-[0_1px_2px_rgba(0,0,0,0.03)] dark:shadow-none flex items-center justify-center">
          <EmptyState
            icon={emptyIcon}
            title={
              hasSearch
                ? t("pages.searchEmptyTitle")
                : t("pages.details.emptyTitle")
            }
            description={
              hasSearch
                ? t("pages.searchEmptyDesc")
                : t("pages.details.emptyDesc")
            }
            action={
              !hasSearch ? (
                <Button variant="primary" onPress={() => openAddModal()}>
                  <IconAdd aria-hidden="true" className="w-4 h-4" />
                  <span>{t("toolbar.newUrl")}</span>
                </Button>
              ) : undefined
            }
          />
        </div>
      ) : (
        <div className="flex flex-col lg:flex-row gap-gutter-lg flex-1 min-h-0 lg:h-[calc(100vh-168px)]">
          {/* Paginated File Selector Pane (prevents tiny scrollbars even with thousands of files) */}
          <section
            aria-label={t("pages.details.fileListLabel")}
            className="w-full lg:w-72 xl:w-80 shrink-0 max-h-72 lg:max-h-none bg-dd-surface border border-dd-border rounded-lg flex flex-col overflow-hidden"
          >
            <div className="px-gutter-md py-gutter-sm border-b border-dd-border flex items-center justify-between gap-2 shrink-0">
              <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums">
                {t("pages.details.rangeSummary", {
                  start: formatNumber(rangeStart, locale),
                  end: formatNumber(rangeEnd, locale),
                  total: formatNumber(displayedRows.length, locale),
                })}
              </span>
              <div className="flex items-center gap-0.5">
                <IconButton
                  aria-label={t("pages.details.prevFile")}
                  tooltip={t("pages.details.prevFile")}
                  className="w-7 h-7"
                  isDisabled={activeSelectedIndex <= 0}
                  onPress={() => selectByGlobalIndex(activeSelectedIndex - 1)}
                >
                  <IconChevronLeft className="w-4 h-4" />
                </IconButton>
                <IconButton
                  aria-label={t("pages.details.nextFile")}
                  tooltip={t("pages.details.nextFile")}
                  className="w-7 h-7"
                  isDisabled={
                    activeSelectedIndex < 0 ||
                    activeSelectedIndex >= displayedRows.length - 1
                  }
                  onPress={() => selectByGlobalIndex(activeSelectedIndex + 1)}
                >
                  <IconChevronRight className="w-4 h-4" />
                </IconButton>
              </div>
            </div>

            <ScrollArea className="flex-1 min-h-0">
              <div className="flex flex-col divide-y divide-dd-border">
                {pageRows.map((item) => {
                  const isSelected = item.id === activeItemId;
                  const typeMeta = resolveFileTypeMeta(
                    item.filename,
                    item.mimeType,
                    item.category,
                  );
                  const sizeLabel = item.totalBytes
                    ? formatBytes(item.totalBytes, locale)
                    : item.downloadedBytes > 0
                      ? formatBytes(item.downloadedBytes, locale)
                      : t("downloads.row.unknownSize");
                  const statusDotClass =
                    item.status === "completed"
                      ? "bg-dd-success"
                      : item.status === "failed"
                        ? "bg-dd-error"
                        : item.status === "paused" ||
                            item.status === "scheduled"
                          ? "bg-dd-warning"
                          : "bg-dd-primary";

                  return (
                    <Button
                      key={item.id}
                      variant="ghost"
                      aria-current={isSelected ? "true" : undefined}
                      onPress={() => setSelectedId(item.id)}
                      className={`w-full justify-start text-left rounded-none px-gutter-md py-gutter-sm gap-gutter-sm ${
                        isSelected
                          ? "bg-dd-primary/10 border-l-2 border-dd-primary text-dd-text"
                          : "bg-transparent border-l-2 border-transparent hover:bg-dd-surface-low"
                      }`}
                    >
                      <CategoryIcon
                        category={item.category}
                        filename={item.filename}
                        mimeType={item.mimeType}
                      />
                      <div className="flex flex-col gap-0.5 min-w-0 flex-1">
                        <div className="flex items-center justify-between gap-1.5 min-w-0">
                          <span className="font-body text-body-sm font-medium text-dd-text truncate">
                            {item.filename}
                          </span>
                          <span className="flex items-center gap-1 shrink-0">
                            {item.sourceKind === "torrent" ? (
                              <IconHubOutline
                                aria-hidden="true"
                                className="w-3.5 h-3.5 text-dd-text-muted"
                              />
                            ) : null}
                            <span
                              aria-hidden="true"
                              className={`w-1.5 h-1.5 rounded-full ${statusDotClass}`}
                            />
                          </span>
                        </div>
                        <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums truncate">
                          {typeMeta.typeLabel} · {sizeLabel}
                        </span>
                      </div>
                    </Button>
                  );
                })}
              </div>
            </ScrollArea>

            {totalPages > 1 ? (
              <div className="px-gutter-sm py-gutter-xs border-t border-dd-border flex items-center justify-between gap-2 shrink-0">
                <IconButton
                  aria-label={t("pages.details.prevPage")}
                  tooltip={t("pages.details.prevPage")}
                  className="w-7 h-7"
                  isDisabled={safePage <= 1}
                  onPress={() => {
                    const nextPage = Math.max(1, safePage - 1);
                    setPage(nextPage);
                    const firstOfNext =
                      displayedRows[(nextPage - 1) * PAGE_SIZE];
                    if (firstOfNext) setSelectedId(firstOfNext.id);
                  }}
                >
                  <IconChevronLeft className="w-4 h-4" />
                </IconButton>
                <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums">
                  {t("pages.details.pageIndicator", {
                    page: formatNumber(safePage, locale),
                    totalPages: formatNumber(totalPages, locale),
                  })}
                </span>
                <IconButton
                  aria-label={t("pages.details.nextPage")}
                  tooltip={t("pages.details.nextPage")}
                  className="w-7 h-7"
                  isDisabled={safePage >= totalPages}
                  onPress={() => {
                    const nextPage = Math.min(totalPages, safePage + 1);
                    setPage(nextPage);
                    const firstOfNext =
                      displayedRows[(nextPage - 1) * PAGE_SIZE];
                    if (firstOfNext) setSelectedId(firstOfNext.id);
                  }}
                >
                  <IconChevronRight className="w-4 h-4" />
                </IconButton>
              </div>
            ) : null}
          </section>

          {/* Full Rich Detail Inspector (exact DownloadDetailView layout) */}
          <ScrollArea className="flex-1 min-w-0 min-h-0 pr-1">
            {activeItemId ? (
              <DownloadDetailView
                id={activeItemId}
                embedded
                onNavigateToItem={(newId) => {
                  setSelectedId(newId);
                }}
                onDeleted={() => {
                  const nextTarget =
                    displayedRows[activeSelectedIndex + 1] ??
                    displayedRows[activeSelectedIndex - 1] ??
                    null;
                  setSelectedId(nextTarget?.id ?? null);
                }}
              />
            ) : null}
          </ScrollArea>
        </div>
      )}
    </div>
  );
}
