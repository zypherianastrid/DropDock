import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocation } from "wouter";
import type {
  Category,
  GalleryImageItem,
  GalleryProbeResult,
  GalleryToolsStatus,
  GrabbedLinkItem_Serialize,
  GrabPageResult_Serialize,
} from "../../lib/bindings";
import { formatBytes, formatNumber } from "../../lib/format";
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
  SegmentedControl,
  Select,
  type SelectOption,
  Switch,
  TextField,
} from "../../ui";
import { CategoryIcon } from "../downloads/CategoryIcon";

type GrabberCategoryFilter = "all" | Category;
type GrabberMode = "links" | "gallery";
type GalleryTypeFilter = "all" | "jpg" | "png" | "webp" | "gif" | "svg" | "avif";
type GallerySizeFilter = "any" | "100kb" | "500kb" | "1mb" | "800px" | "1920px";

const GRABBER_PAGE_SIZE = 12;

export function GrabberPage() {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const [, navigate] = useLocation();

  const activeLibraryId = useAppStore((s) => s.activeLibraryId);
  const libraries = useAppStore((s) => s.libraries);
  const grabPageLinks = useAppStore((s) => s.grabPageLinks);
  const detectGalleryDl = useAppStore((s) => s.detectGalleryDl);
  const probeImageGalleryUrl = useAppStore((s) => s.probeImageGalleryUrl);
  const startDownload = useAppStore((s) => s.startDownload);
  const pickFolder = useAppStore((s) => s.pickFolder);

  const activeLibrary = useMemo(
    () => libraries.find((l) => l.id === activeLibraryId) ?? libraries[0],
    [activeLibraryId, libraries],
  );

  const [urlInput, setUrlInput] = useState("");
  const [grabberMode, setGrabberMode] = useState<GrabberMode>("links");
  const [depth, setDepth] = useState<"1" | "2">("1");
  const [scanning, setScanning] = useState(false);
  const [queuing, setQueuing] = useState(false);
  const [scanError, setScanError] = useState<string | null>(null);
  const [result, setResult] = useState<GrabPageResult_Serialize | null>(null);
  const [galleryResult, setGalleryResult] = useState<GalleryProbeResult | null>(null);
  const [galleryTools, setGalleryTools] = useState<GalleryToolsStatus | null>(null);
  const [useGalleryDl, setUseGalleryDl] = useState(true);
  const [galleryTypeFilter, setGalleryTypeFilter] =
    useState<GalleryTypeFilter>("all");
  const [gallerySizeFilter, setGallerySizeFilter] =
    useState<GallerySizeFilter>("any");
  const [selectedGalleryUrls, setSelectedGalleryUrls] = useState<Set<string>>(
    () => new Set(),
  );
  const [categoryFilter, setCategoryFilter] =
    useState<GrabberCategoryFilter>("all");
  const [filesOnly, setFilesOnly] = useState(false);
  const [preserveStructure, setPreserveStructure] = useState(true);
  const [groupByPackage, setGroupByPackage] = useState(true);
  const [searchFilter, setSearchFilter] = useState("");
  const [currentPage, setCurrentPage] = useState(1);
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

  useEffect(() => {
    if (grabberMode === "gallery") {
      void detectGalleryDl().then(setGalleryTools).catch(() => {});
    }
  }, [detectGalleryDl, grabberMode]);

  useEffect(() => {
    setCurrentPage(1);
  }, [
    grabberMode,
    categoryFilter,
    filesOnly,
    searchFilter,
    galleryTypeFilter,
    gallerySizeFilter,
    result,
    galleryResult,
  ]);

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

  const galleryImages = galleryResult?.images ?? [];

  const filteredGalleryImages = useMemo(() => {
    const query = searchFilter.trim().toLowerCase();
    return galleryImages.filter((img: GalleryImageItem) => {
      if (galleryTypeFilter !== "all" && img.imageType !== galleryTypeFilter) {
        return false;
      }
      if (gallerySizeFilter === "100kb" && (img.sizeBytes ?? 0) < 100 * 1024) {
        return false;
      }
      if (gallerySizeFilter === "500kb" && (img.sizeBytes ?? 0) < 500 * 1024) {
        return false;
      }
      if (gallerySizeFilter === "1mb" && (img.sizeBytes ?? 0) < 1024 * 1024) {
        return false;
      }
      if (gallerySizeFilter === "800px" && (img.width ?? 0) < 800) {
        return false;
      }
      if (gallerySizeFilter === "1920px" && (img.width ?? 0) < 1920) {
        return false;
      }
      if (!query) return true;
      return (
        img.filename.toLowerCase().includes(query) ||
        img.url.toLowerCase().includes(query) ||
        (img.title?.toLowerCase().includes(query) ?? false)
      );
    });
  }, [galleryImages, gallerySizeFilter, galleryTypeFilter, searchFilter]);

  const selectedGalleryItems = useMemo(
    () =>
      filteredGalleryImages.filter((img) => selectedGalleryUrls.has(img.url)),
    [filteredGalleryImages, selectedGalleryUrls],
  );

  const allGallerySelected =
    filteredGalleryImages.length > 0 &&
    selectedGalleryItems.length === filteredGalleryImages.length;
  const someGallerySelected =
    selectedGalleryItems.length > 0 &&
    selectedGalleryItems.length < filteredGalleryImages.length;

  const handleScan = async () => {
    const trimmed = urlInput.trim();
    if (!trimmed) {
      setScanError(t("grabber.emptyUrlError"));
      return;
    }
    setScanning(true);
    setScanError(null);
    try {
      if (grabberMode === "gallery") {
        const probed = await probeImageGalleryUrl(trimmed, useGalleryDl, null);
        setGalleryResult(probed);
        setSelectedGalleryUrls(new Set(probed.images.map((img) => img.url)));
        void detectGalleryDl().then(setGalleryTools).catch(() => {});
      } else {
        const crawled = await grabPageLinks(
          trimmed,
          Number(depth),
          depth === "2" ? 12 : 1,
        );
        setResult(crawled);
        setCategoryFilter("all");
        setSelectedUrls(new Set(crawled.links.map((item) => item.url)));
      }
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
    if (grabberMode === "gallery") {
      if (selectedGalleryItems.length === 0 || queuing) return;
      setQueuing(true);
      try {
        const libraryId = activeLibrary?.id ?? "default";
        const targetDir =
          saveDir.trim() ||
          activeLibrary?.rootDir ||
          "C:\\Users\\DropDock\\Downloads";
        await Promise.all(
          selectedGalleryItems.map((img) =>
            startDownload({
              url: img.url,
              libraryId,
              category: "others",
              saveDir: targetDir,
              filenameOverride: img.filename,
              startPaused: false,
              scheduleForNextWindow,
            }),
          ),
        );
        addToast({
          title: scheduleForNextWindow
            ? t("grabber.scheduledToast", { count: selectedGalleryItems.length })
            : t("grabber.queuedToast", { count: selectedGalleryItems.length }),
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
      return;
    }
    if (selectedItems.length === 0 || queuing) return;
    setQueuing(true);
    try {
      const libraryId = activeLibrary?.id ?? "default";
      const targetDir =
        saveDir.trim() ||
        activeLibrary?.rootDir ||
        "C:\\Users\\DropDock\\Downloads";
      const sep = targetDir.includes("\\") ? "\\" : "/";
      const resolveItemSaveDir = (relativePath?: string | null) => {
        if (!preserveStructure || !relativePath) return targetDir;
        const segments = relativePath
          .split(/[\\/]/)
          .map((s) => s.trim())
          .filter((s) => s && s !== "." && s !== "..");
        if (segments.length <= 1) return targetDir;
        const folderParts = segments.slice(0, -1);
        const trimmedBase = targetDir.replace(/[\\/]+$/, "");
        return `${trimmedBase}${sep}${folderParts.join(sep)}`;
      };
      await Promise.all(
        selectedItems.map((item: GrabbedLinkItem_Serialize) =>
          startDownload({
            url: item.url,
            libraryId,
            category: item.category,
            saveDir: resolveItemSaveDir(item.relativePath),
            filenameOverride: item.filename,
            expectedSha256: item.expectedSha256 ?? null,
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
    <div className="flex-1 min-h-0 flex flex-col gap-gutter-md p-gutter-lg overflow-clip">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-gutter-md shrink-0">
        <div className="flex items-center gap-gutter-sm min-w-0">
          <h1 className="font-display text-display-sm text-dd-text truncate">
            {t("grabber.title")}
          </h1>
          {grabberMode === "links" && result ? (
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
          {grabberMode === "gallery" && galleryResult ? (
            <Badge
              variant="neutral"
              className="font-mono text-mono-xs tabular-nums"
            >
              {`${formatNumber(galleryImages.length, locale)} · ${galleryResult.provider.toUpperCase()}`}
            </Badge>
          ) : null}
        </div>
        <div className="flex items-center gap-gutter-sm">
          <SegmentedControl<GrabberMode>
            aria-label={t("grabber.title")}
            value={grabberMode}
            onChange={(nextMode) => {
              setGrabberMode(nextMode);
              setScanError(null);
            }}
            options={[
              { value: "links", label: t("grabber.modeLinks") },
              { value: "gallery", label: t("grabber.modeGallery") },
            ]}
          />
          {grabberMode === "links" && result?.pageTitle ? (
            <span className="font-body text-body-sm text-dd-text-muted truncate max-w-md">
              {result.pageTitle}
            </span>
          ) : null}
        </div>
      </div>

      {/* URL & Depth / Gallery Scan Form */}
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
              placeholder={
                grabberMode === "gallery"
                  ? "https://www.flickr.com/photos/... | imgur.com/a/... | deviantart.com/..."
                  : t("grabber.urlPlaceholder")
              }
              value={urlInput}
              onChange={(val) => {
                setUrlInput(val);
                if (scanError) setScanError(null);
              }}
            />
          </div>
          {grabberMode === "links" ? (
            <div className="w-full sm:w-44 shrink-0">
              <Select
                label={t("grabber.depthLabel")}
                options={depthOptions}
                selectedKey={depth}
                onSelectionChange={setDepth}
              />
            </div>
          ) : null}
          <Button
            type="button"
            variant="primary"
            isDisabled={scanning}
            onPress={() => void handleScan()}
            className="shrink-0"
          >
            <IconLink aria-hidden="true" className="w-4 h-4" />
            <span>
              {scanning
                ? t("grabber.scanningAction")
                : grabberMode === "gallery"
                  ? t("grabber.scanGalleryAction")
                  : t("grabber.scanAction")}
            </span>
          </Button>
        </div>
        {grabberMode === "gallery" ? (
          <div className="flex flex-wrap items-center justify-between gap-gutter-sm pt-1">
            <div className="flex items-center gap-gutter-sm">
              <Badge
                variant={galleryTools?.galleryDlAvailable ? "success" : "neutral"}
              >
                {galleryTools?.galleryDlAvailable
                  ? t("grabber.galleryDlReady")
                  : t("grabber.galleryDlFallback")}
              </Badge>
              <span className="font-body text-body-sm text-dd-text-muted">
                {t("grabber.galleryHighResHint")}
              </span>
            </div>
            <Switch
              label={t("grabber.useGalleryDl")}
              isSelected={useGalleryDl}
              onChange={setUseGalleryDl}
            />
          </div>
        ) : null}
        {scanError ? (
          <p className="font-body text-body-sm text-dd-error">{scanError}</p>
        ) : null}
        {grabberMode === "links" && result?.warnings.length ? (
          <p className="font-body text-body-sm text-dd-warning truncate">
            {result.warnings[0]}
          </p>
        ) : null}
        {grabberMode === "gallery" && galleryResult?.warnings.length ? (
          <p className="font-body text-body-sm text-dd-warning truncate">
            {galleryResult.warnings[0]}
          </p>
        ) : null}
      </form>

      {/* Filter & Search Bar */}
      <div className="shrink-0 flex flex-wrap items-center justify-between gap-gutter-sm">
        {grabberMode === "links" ? (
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
        ) : (
          <div className="flex flex-wrap items-center gap-gutter-sm">
            <div className="w-36">
              <Select<GalleryTypeFilter>
                aria-label={t("grabber.imageTypeFilter")}
                selectedKey={galleryTypeFilter}
                onSelectionChange={setGalleryTypeFilter}
                options={[
                  { id: "all", label: t("grabber.allImageTypes") },
                  { id: "jpg", label: "JPG" },
                  { id: "png", label: "PNG" },
                  { id: "webp", label: "WEBP" },
                  { id: "gif", label: "GIF" },
                  { id: "svg", label: "SVG" },
                  { id: "avif", label: "AVIF" },
                ]}
              />
            </div>
            <div className="w-44">
              <Select<GallerySizeFilter>
                aria-label={t("grabber.imageSizeFilter")}
                selectedKey={gallerySizeFilter}
                onSelectionChange={setGallerySizeFilter}
                options={[
                  { id: "any", label: t("grabber.anyImageSize") },
                  { id: "100kb", label: "≥ 100 KB" },
                  { id: "500kb", label: "≥ 500 KB" },
                  { id: "1mb", label: "≥ 1 MB" },
                  { id: "800px", label: "≥ 800px wide" },
                  { id: "1920px", label: "≥ 1920px (Full HD)" },
                ]}
              />
            </div>
          </div>
        )}

        <div className="flex flex-wrap items-center gap-gutter-sm">
          {grabberMode === "links" ? (
            <>
              <Checkbox
                label={t("grabber.filesOnly")}
                isSelected={filesOnly}
                onChange={setFilesOnly}
              />
              <Checkbox
                label={t("grabber.preserveStructure")}
                isSelected={preserveStructure}
                onChange={setPreserveStructure}
              />
              <Checkbox
                label={t("grabber.groupByPackage")}
                isSelected={groupByPackage}
                onChange={setGroupByPackage}
              />
            </>
          ) : null}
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

      {/* Grabbed Links / Image Gallery Table */}
      <div className="flex-1 min-h-0 flex flex-col rounded-lg bg-dd-surface border border-dd-border shadow-[0_1px_2px_rgba(0,0,0,0.03)] dark:shadow-none overflow-clip">
        <div className="shrink-0 px-gutter-md py-gutter-sm bg-dd-surface-container border-b border-dd-border flex items-center justify-between gap-gutter-sm">
          {grabberMode === "gallery" ? (
            <>
              <Checkbox
                aria-label={t("grabber.selectAll")}
                label={t("grabber.selectAll")}
                isSelected={allGallerySelected}
                isIndeterminate={someGallerySelected}
                isDisabled={filteredGalleryImages.length === 0}
                onChange={(checked) => {
                  setSelectedGalleryUrls((prev) => {
                    const next = new Set(prev);
                    for (const img of filteredGalleryImages) {
                      if (checked) next.add(img.url);
                      else next.delete(img.url);
                    }
                    return next;
                  });
                }}
              />
              <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums">
                {t("grabber.selectedCount", {
                  selected: formatNumber(selectedGalleryItems.length, locale),
                  total: formatNumber(galleryImages.length, locale),
                })}
              </span>
            </>
          ) : (
            <>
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
            </>
          )}
        </div>

        {grabberMode === "gallery" ? (
          !galleryResult ? (
            <div className="flex-1 min-h-0 bg-dd-surface flex items-center justify-center p-gutter-lg">
              <EmptyState
                icon={<IconLink className="w-8 h-8 text-dd-text-muted" />}
                title={t("grabber.galleryEmptyTitle")}
                description={t("grabber.galleryEmptyDesc")}
              />
            </div>
          ) : filteredGalleryImages.length === 0 ? (
            <div className="flex-1 min-h-0 bg-dd-surface flex items-center justify-center p-gutter-lg">
              <EmptyState
                icon={<IconSearch className="w-8 h-8 text-dd-text-muted" />}
                title={t("grabber.noMatchesTitle")}
                description={t("grabber.noMatchesDesc")}
              />
            </div>
          ) : (
            <ul className="flex-1 min-h-0 overflow-y-auto dd-scroll-region divide-y divide-dd-border">
              {filteredGalleryImages
                .slice(
                  (Math.min(currentPage, Math.max(1, Math.ceil(filteredGalleryImages.length / GRABBER_PAGE_SIZE))) - 1) * GRABBER_PAGE_SIZE,
                  Math.min(currentPage, Math.max(1, Math.ceil(filteredGalleryImages.length / GRABBER_PAGE_SIZE))) * GRABBER_PAGE_SIZE,
                )
                .map((img) => {
                const checked = selectedGalleryUrls.has(img.url);
                return (
                  <li
                    key={img.url}
                    className="px-gutter-md py-gutter-sm flex items-center justify-between gap-gutter-md hover:bg-dd-surface-high/40 transition-colors duration-100"
                  >
                    <div className="flex items-center gap-gutter-sm min-w-0 flex-1">
                      <Checkbox
                        aria-label={img.filename}
                        isSelected={checked}
                        onChange={(nextChecked) => {
                          setSelectedGalleryUrls((prev) => {
                            const next = new Set(prev);
                            if (nextChecked) next.add(img.url);
                            else next.delete(img.url);
                            return next;
                          });
                        }}
                      />
                      <div className="flex flex-col min-w-0 flex-1">
                        <div className="flex items-center gap-gutter-xs min-w-0">
                          <span className="font-title text-title-sm text-dd-text truncate">
                            {img.filename}
                          </span>
                          <Badge
                            variant="neutral"
                            className="font-mono text-mono-xs tabular-nums"
                          >
                            {img.imageType.toUpperCase()}
                          </Badge>
                          {img.width && img.height ? (
                            <Badge variant="neutral" className="font-mono text-mono-xs tabular-nums">
                              {img.width}×{img.height}
                            </Badge>
                          ) : null}
                          {img.sizeBytes ? (
                            <Badge variant="neutral" className="font-mono text-mono-xs tabular-nums">
                              {formatBytes(img.sizeBytes, locale)}
                            </Badge>
                          ) : null}
                        </div>
                        <span className="font-mono text-mono-xs text-dd-text-muted truncate">
                          {img.url}
                        </span>
                      </div>
                    </div>
                    <Badge variant="neutral">{img.source}</Badge>
                  </li>
                );
              })}
            </ul>
          )
        ) : !result ? (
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
            {(() => {
              const totalPages = Math.max(
                1,
                Math.ceil(filteredLinks.length / GRABBER_PAGE_SIZE),
              );
              const safePage = Math.min(currentPage, totalPages);
              const pagedLinks = filteredLinks.slice(
                (safePage - 1) * GRABBER_PAGE_SIZE,
                safePage * GRABBER_PAGE_SIZE,
              );
              const hasPackages =
                groupByPackage && pagedLinks.some((l) => Boolean(l.packageName));
              const renderItemRow = (item: GrabbedLinkItem_Serialize) => {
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
                        <div className="flex items-center gap-gutter-xs min-w-0 flex-wrap">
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
                          {item.expectedSha256 ? (
                            <Badge variant="success">SHA-256</Badge>
                          ) : null}
                        </div>
                        <span className="font-mono text-mono-xs text-dd-text-muted truncate">
                          {preserveStructure && item.relativePath
                            ? item.relativePath
                            : item.url}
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
              };

              if (!hasPackages) {
                return pagedLinks.map(renderItemRow);
              }

              const groups = new Map<string, GrabbedLinkItem_Serialize[]>();
              const fallbackPkg = t("grabber.ungroupedPackage");
              for (const item of pagedLinks) {
                const key = item.packageName?.trim() || fallbackPkg;
                const list = groups.get(key) ?? [];
                list.push(item);
                groups.set(key, list);
              }

              return Array.from(groups.entries()).flatMap(([pkgName, pkgItems]) => {
                const allPkgSelected = pkgItems.every((i) => selectedUrls.has(i.url));
                const somePkgSelected =
                  !allPkgSelected && pkgItems.some((i) => selectedUrls.has(i.url));
                const header = (
                  <li
                    key={`pkg:${pkgName}`}
                    className="px-gutter-md py-gutter-xs bg-dd-surface-high/60 flex items-center justify-between gap-gutter-sm"
                  >
                    <div className="flex items-center gap-gutter-sm min-w-0">
                      <Checkbox
                        aria-label={pkgName}
                        isSelected={allPkgSelected}
                        isIndeterminate={somePkgSelected}
                        onChange={(nextChecked) => {
                          setSelectedUrls((prev) => {
                            const next = new Set(prev);
                            for (const it of pkgItems) {
                              if (nextChecked) next.add(it.url);
                              else next.delete(it.url);
                            }
                            return next;
                          });
                        }}
                      />
                      <span className="font-title text-title-sm text-dd-text truncate">
                        {pkgName}
                      </span>
                    </div>
                    <Badge variant="neutral" className="font-mono text-mono-xs tabular-nums">
                      {pkgItems.length}
                    </Badge>
                  </li>
                );
                return [header, ...pkgItems.map(renderItemRow)];
              });
            })()}
          </ul>
        )}
        {(() => {
          const totalItems =
            grabberMode === "gallery"
              ? filteredGalleryImages.length
              : filteredLinks.length;
          if (totalItems <= GRABBER_PAGE_SIZE) return null;
          const totalPages = Math.ceil(totalItems / GRABBER_PAGE_SIZE);
          const safePage = Math.min(currentPage, totalPages);
          const start = (safePage - 1) * GRABBER_PAGE_SIZE + 1;
          const end = Math.min(safePage * GRABBER_PAGE_SIZE, totalItems);
          return (
            <div className="px-gutter-md py-gutter-sm border-t border-dd-border bg-dd-surface-low flex flex-wrap items-center justify-between gap-gutter-sm shrink-0">
              <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums">
                {t("grabber.pageRange", { start, end, total: totalItems })}
              </span>
              <div className="flex items-center gap-gutter-xs">
                <Button
                  size="sm"
                  variant="secondary"
                  isDisabled={safePage <= 1}
                  onPress={() => setCurrentPage((p) => Math.max(1, p - 1))}
                >
                  {t("grabber.prevPage")}
                </Button>
                {Array.from({ length: totalPages }, (_, idx) => idx + 1).map(
                  (pageNum) => (
                    <Button
                      key={pageNum}
                      size="sm"
                      variant={pageNum === safePage ? "primary" : "secondary"}
                      onPress={() => setCurrentPage(pageNum)}
                    >
                      <span className="font-mono text-mono-xs tabular-nums">
                        {pageNum}
                      </span>
                    </Button>
                  ),
                )}
                <Button
                  size="sm"
                  variant="secondary"
                  isDisabled={safePage >= totalPages}
                  onPress={() =>
                    setCurrentPage((p) => Math.min(totalPages, p + 1))
                  }
                >
                  {t("grabber.nextPage")}
                </Button>
              </div>
            </div>
          );
        })()}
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
            isDisabled={
              (grabberMode === "gallery"
                ? selectedGalleryItems.length === 0
                : selectedItems.length === 0) || queuing
            }
            onPress={() => void handleQueueSelected(true)}
          >
            <IconScheduleOutline aria-hidden="true" className="w-4 h-4" />
            <span>{t("grabber.scheduleSelected")}</span>
          </Button>
          <Button
            variant="primary"
            isDisabled={
              (grabberMode === "gallery"
                ? selectedGalleryItems.length === 0
                : selectedItems.length === 0) || queuing
            }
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
