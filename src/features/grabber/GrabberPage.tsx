import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocation } from "wouter";
import type {
  Category,
  GrabbedLinkItem_Serialize,
  GrabPageResult_Serialize,
} from "../../lib/bindings";
import { formatNumber } from "../../lib/format";
import { useAppStore } from "../../stores/appStore";
import {
  addToast,
  Badge,
  Button,
  Checkbox,
  EmptyState,
  IconDownload,
  IconFolder,
  IconLink,
  IconScheduleOutline,
  IconSearch,
  Select,
  type SelectOption,
  TextField,
} from "../../ui";
import { CategoryIcon } from "../downloads/CategoryIcon";

type GrabberCategoryFilter = "all" | Category;

export function GrabberPage() {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const [, navigate] = useLocation();

  const activeLibraryId = useAppStore((s) => s.activeLibraryId);
  const libraries = useAppStore((s) => s.libraries);
  const grabPageLinks = useAppStore((s) => s.grabPageLinks);
  const startDownload = useAppStore((s) => s.startDownload);
  const pickFolder = useAppStore((s) => s.pickFolder);

  const activeLibrary = useMemo(
    () => libraries.find((l) => l.id === activeLibraryId) ?? libraries[0],
    [activeLibraryId, libraries],
  );

  const [urlInput, setUrlInput] = useState("");
  const [depth, setDepth] = useState<"1" | "2">("1");
  const [scanning, setScanning] = useState(false);
  const [queuing, setQueuing] = useState(false);
  const [scanError, setScanError] = useState<string | null>(null);
  const [result, setResult] = useState<GrabPageResult_Serialize | null>(null);
  const [categoryFilter, setCategoryFilter] =
    useState<GrabberCategoryFilter>("all");
  const [filesOnly, setFilesOnly] = useState(false);
  const [searchFilter, setSearchFilter] = useState("");
  const [selectedUrls, setSelectedUrls] = useState<Set<string>>(
    () => new Set(),
  );
  const [saveDir, setSaveDir] = useState(
    () => activeLibrary?.rootDir || "C:\\Users\\DropDock\\Downloads",
  );
  const customSaveDirRef = useRef(false);

  useEffect(() => {
    if (!customSaveDirRef.current && activeLibrary?.rootDir) {
      setSaveDir(activeLibrary.rootDir);
    }
  }, [activeLibrary?.rootDir]);

  const depthOptions: SelectOption<"1" | "2">[] = useMemo(
    () => [
      { id: "1", label: t("grabber.depthOne") },
      { id: "2", label: t("grabber.depthTwo") },
    ],
    [t],
  );

  const categoryTabs: { id: GrabberCategoryFilter; label: string }[] = useMemo(
    () => [
      { id: "all", label: t("grabber.filterAll") },
      { id: "applications", label: t("sidebar.applications") },
      { id: "compressed", label: t("sidebar.compressed") },
      { id: "media", label: t("sidebar.media") },
      { id: "documents", label: t("sidebar.documents") },
      { id: "others", label: t("sidebar.others") },
    ],
    [t],
  );

  const links = result?.links ?? [];

  const categoryCounts = useMemo(() => {
    const counts: Record<GrabberCategoryFilter, number> = {
      all: 0,
      documents: 0,
      media: 0,
      applications: 0,
      compressed: 0,
      others: 0,
    };
    for (const item of links) {
      if (filesOnly && !item.isDirectFile) continue;
      counts.all += 1;
      counts[item.category] += 1;
    }
    return counts;
  }, [filesOnly, links]);

  const filteredLinks = useMemo(() => {
    const query = searchFilter.trim().toLowerCase();
    return links.filter((item) => {
      if (filesOnly && !item.isDirectFile) return false;
      if (categoryFilter !== "all" && item.category !== categoryFilter) {
        return false;
      }
      if (!query) return true;
      return (
        item.filename.toLowerCase().includes(query) ||
        item.url.toLowerCase().includes(query) ||
        (item.label?.toLowerCase().includes(query) ?? false)
      );
    });
  }, [categoryFilter, filesOnly, links, searchFilter]);

  const filteredSelectedCount = useMemo(
    () => filteredLinks.filter((item) => selectedUrls.has(item.url)).length,
    [filteredLinks, selectedUrls],
  );

  const allFilteredSelected =
    filteredLinks.length > 0 && filteredSelectedCount === filteredLinks.length;
  const someFilteredSelected =
    filteredSelectedCount > 0 && filteredSelectedCount < filteredLinks.length;

  const selectedItems = useMemo(
    () => links.filter((item) => selectedUrls.has(item.url)),
    [links, selectedUrls],
  );

  const handleScan = async () => {
    const trimmed = urlInput.trim();
    if (!trimmed) {
      setScanError(t("grabber.emptyUrlError"));
      return;
    }
    setScanning(true);
    setScanError(null);
    try {
      const crawled = await grabPageLinks(
        trimmed,
        Number(depth),
        depth === "2" ? 12 : 1,
      );
      setResult(crawled);
      setCategoryFilter("all");
      setSelectedUrls(new Set(crawled.links.map((item) => item.url)));
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setScanError(msg);
      addToast({ title: msg, tone: "error" });
    } finally {
      setScanning(false);
    }
  };

  const handleBrowseSaveDir = async () => {
    try {
      const picked = await pickFolder(saveDir);
      if (picked) {
        customSaveDirRef.current = true;
        setSaveDir(picked);
      }
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    }
  };

  const handleToggleSelectAll = (checked: boolean) => {
    setSelectedUrls((prev) => {
      const next = new Set(prev);
      for (const item of filteredLinks) {
        if (checked) {
          next.add(item.url);
        } else {
          next.delete(item.url);
        }
      }
      return next;
    });
  };

  const handleToggleItem = (url: string, checked: boolean) => {
    setSelectedUrls((prev) => {
      const next = new Set(prev);
      if (checked) {
        next.add(url);
      } else {
        next.delete(url);
      }
      return next;
    });
  };

  const handleQueueSelected = async (scheduleForNextWindow: boolean) => {
    if (selectedItems.length === 0 || queuing) return;
    setQueuing(true);
    try {
      const libraryId = activeLibrary?.id ?? "default";
      const targetDir =
        saveDir.trim() ||
        activeLibrary?.rootDir ||
        "C:\\Users\\DropDock\\Downloads";
      await Promise.all(
        selectedItems.map((item: GrabbedLinkItem_Serialize) =>
          startDownload({
            url: item.url,
            libraryId,
            category: item.category,
            saveDir: targetDir,
            filenameOverride: item.filename,
            startPaused: false,
            scheduleForNextWindow,
          }),
        ),
      );
      addToast({
        title: scheduleForNextWindow
          ? t("grabber.scheduledToast", { count: selectedItems.length })
          : t("grabber.queuedToast", { count: selectedItems.length }),
        tone: "success",
      });
      navigate(scheduleForNextWindow ? "/scheduled" : "/active");
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    } finally {
      setQueuing(false);
    }
  };

  return (
    <div className="flex-1 min-h-0 flex flex-col gap-gutter-md p-gutter-lg overflow-hidden">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-gutter-md shrink-0">
        <div className="flex items-center gap-gutter-sm min-w-0">
          <h1 className="font-display text-display-sm text-dd-text truncate">
            {t("grabber.title")}
          </h1>
          {result ? (
            <Badge
              variant="neutral"
              className="font-mono text-mono-xs tabular-nums"
            >
              {t("grabber.summaryBadge", {
                count: formatNumber(links.length, locale),
                linkLabel:
                  locale === "id-ID"
                    ? "tautan"
                    : links.length === 1
                      ? "link"
                      : "links",
                pages: formatNumber(result.pagesScanned, locale),
                pageLabel:
                  locale === "id-ID"
                    ? "halaman"
                    : result.pagesScanned === 1
                      ? "page"
                      : "pages",
              })}
            </Badge>
          ) : null}
        </div>
        {result?.pageTitle ? (
          <span className="font-body text-body-sm text-dd-text-muted truncate max-w-md">
            {result.pageTitle}
          </span>
        ) : null}
      </div>

      {/* URL & Depth Scan Form */}
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void handleScan();
        }}
        className="shrink-0 p-gutter-md rounded-lg bg-dd-surface-low border border-dd-border flex flex-col gap-gutter-sm"
      >
        <div className="flex flex-col sm:flex-row sm:items-end gap-gutter-sm">
          <div className="flex-1 min-w-0">
            <TextField
              label={t("grabber.urlLabel")}
              type="text"
              mono
              placeholder={t("grabber.urlPlaceholder")}
              value={urlInput}
              onChange={(val) => {
                setUrlInput(val);
                if (scanError) setScanError(null);
              }}
            />
          </div>
          <div className="w-full sm:w-44 shrink-0">
            <Select
              label={t("grabber.depthLabel")}
              options={depthOptions}
              selectedKey={depth}
              onSelectionChange={setDepth}
            />
          </div>
          <Button
            type="button"
            variant="primary"
            isDisabled={scanning}
            onPress={() => void handleScan()}
            className="shrink-0"
          >
            <IconLink aria-hidden="true" className="w-4 h-4" />
            <span>
              {scanning ? t("grabber.scanningAction") : t("grabber.scanAction")}
            </span>
          </Button>
        </div>
        {scanError ? (
          <p className="font-body text-body-sm text-dd-error">{scanError}</p>
        ) : null}
        {result?.warnings.length ? (
          <p className="font-body text-body-sm text-dd-warning truncate">
            {result.warnings[0]}
          </p>
        ) : null}
      </form>

      {/* Filter & Search Bar */}
      <div className="shrink-0 flex flex-wrap items-center justify-between gap-gutter-sm">
        <div className="flex flex-wrap items-center gap-gutter-xs">
          {categoryTabs.map((tab) => (
            <Button
              key={tab.id}
              size="sm"
              variant={categoryFilter === tab.id ? "primary" : "secondary"}
              onPress={() => setCategoryFilter(tab.id)}
            >
              <span>{tab.label}</span>
              {result ? (
                <span className="font-mono text-mono-xs tabular-nums opacity-75">
                  {formatNumber(categoryCounts[tab.id], locale)}
                </span>
              ) : null}
            </Button>
          ))}
        </div>

        <div className="flex flex-wrap items-center gap-gutter-sm">
          <Checkbox
            label={t("grabber.filesOnly")}
            isSelected={filesOnly}
            onChange={setFilesOnly}
          />
          <div className="w-56">
            <TextField
              aria-label={t("grabber.searchPlaceholder")}
              placeholder={t("grabber.searchPlaceholder")}
              type="search"
              leadingIcon={
                <IconSearch aria-hidden="true" className="w-4 h-4" />
              }
              value={searchFilter}
              onChange={setSearchFilter}
              inputClassName="h-8 py-1"
            />
          </div>
        </div>
      </div>

      {/* Grabbed Links Table */}
      <div className="flex-1 min-h-0 flex flex-col rounded-lg bg-dd-surface border border-dd-border shadow-[0_1px_2px_rgba(0,0,0,0.03)] dark:shadow-none overflow-hidden">
        <div className="shrink-0 px-gutter-md py-gutter-sm bg-dd-surface-container border-b border-dd-border flex items-center justify-between gap-gutter-sm">
          <Checkbox
            aria-label={t("grabber.selectAll")}
            label={t("grabber.selectAll")}
            isSelected={allFilteredSelected}
            isIndeterminate={someFilteredSelected}
            isDisabled={filteredLinks.length === 0}
            onChange={handleToggleSelectAll}
          />
          <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums">
            {t("grabber.selectedCount", {
              selected: formatNumber(selectedItems.length, locale),
              total: formatNumber(links.length, locale),
            })}
          </span>
        </div>

        {!result ? (
          <div className="flex-1 min-h-0 bg-dd-surface flex items-center justify-center p-gutter-lg">
            <EmptyState
              icon={<IconLink className="w-8 h-8 text-dd-text-muted" />}
              title={t("grabber.emptyTitle")}
              description={t("grabber.emptyDesc")}
            />
          </div>
        ) : filteredLinks.length === 0 ? (
          <div className="flex-1 min-h-0 bg-dd-surface flex items-center justify-center p-gutter-lg">
            <EmptyState
              icon={<IconSearch className="w-8 h-8 text-dd-text-muted" />}
              title={t("grabber.noMatchesTitle")}
              description={t("grabber.noMatchesDesc")}
            />
          </div>
        ) : (
          <ul className="flex-1 min-h-0 overflow-y-auto dd-scroll-region divide-y divide-dd-border">
            {filteredLinks.map((item) => {
              const checked = selectedUrls.has(item.url);
              return (
                <li
                  key={item.url}
                  className="px-gutter-md py-gutter-sm flex items-center justify-between gap-gutter-md hover:bg-dd-surface-high/40 transition-colors duration-100"
                >
                  <div className="flex items-center gap-gutter-sm min-w-0 flex-1">
                    <Checkbox
                      aria-label={item.filename}
                      isSelected={checked}
                      onChange={(nextChecked) =>
                        handleToggleItem(item.url, nextChecked)
                      }
                    />
                    <CategoryIcon
                      category={item.category}
                      filename={item.filename}
                    />
                    <div className="flex flex-col min-w-0 flex-1">
                      <div className="flex items-center gap-gutter-xs min-w-0">
                        <span className="font-title text-title-sm text-dd-text truncate">
                          {item.filename}
                        </span>
                        {item.extension ? (
                          <Badge
                            variant="neutral"
                            className="font-mono text-mono-xs tabular-nums"
                          >
                            .{item.extension}
                          </Badge>
                        ) : null}
                        <Badge variant="neutral">
                          {t(`sidebar.${item.category}`)}
                        </Badge>
                      </div>
                      <span className="font-mono text-mono-xs text-dd-text-muted truncate">
                        {item.url}
                      </span>
                    </div>
                  </div>

                  {item.label ? (
                    <span className="hidden md:inline-block font-body text-body-sm text-dd-text-muted truncate max-w-48 shrink-0">
                      {item.label}
                    </span>
                  ) : null}
                </li>
              );
            })}
          </ul>
        )}
      </div>

      {/* Bottom Save & Queue Footer */}
      <footer className="shrink-0 pt-gutter-xs flex flex-wrap items-center justify-between gap-gutter-md">
        <div className="flex items-center gap-gutter-xs min-w-0 flex-1">
          <div className="flex items-center gap-gutter-xs px-gutter-md py-1.5 rounded bg-dd-surface-low border border-dd-border min-w-0 max-w-md flex-1">
            <IconFolder
              aria-hidden="true"
              className="w-4 h-4 text-folder-blue shrink-0"
            />
            <span className="font-mono text-mono-xs text-dd-text truncate">
              {saveDir}
            </span>
          </div>
          <Button
            variant="secondary"
            size="sm"
            onPress={() => void handleBrowseSaveDir()}
          >
            <span>{t("mini.browse")}</span>
          </Button>
        </div>

        <div className="flex items-center gap-gutter-sm shrink-0">
          <Button
            variant="secondary"
            isDisabled={selectedItems.length === 0 || queuing}
            onPress={() => void handleQueueSelected(true)}
          >
            <IconScheduleOutline aria-hidden="true" className="w-4 h-4" />
            <span>{t("grabber.scheduleSelected")}</span>
          </Button>
          <Button
            variant="primary"
            isDisabled={selectedItems.length === 0 || queuing}
            onPress={() => void handleQueueSelected(false)}
          >
            <IconDownload aria-hidden="true" className="w-4 h-4" />
            <span>{t("grabber.downloadSelected")}</span>
          </Button>
        </div>
      </footer>
    </div>
  );
}
