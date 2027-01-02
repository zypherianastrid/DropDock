import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocation } from "wouter";
import type {
  ChecksumAlgorithm,
  DownloadDetail_Serialize,
  DownloadPreviewInfo,
  ProxyMode,
  ProxyOverride,
  SegmentItem_Serialize,
} from "../../lib/bindings";
import { isTauriRuntime } from "../../lib/ipc";
import { resolveFileTypeMeta } from "../../lib/fileExtensions";
import {
  formatBytes,
  formatDateTime,
  formatNumber,
  formatSpeed,
} from "../../lib/format";
import { useDownloadsData } from "../../lib/useAppData";
import { useAppStore } from "../../stores/appStore";
import {
  AnimatedNumber,
  addToast,
  Badge,
  Button,
  Card,
  Checkbox,
  DataTable,
  EmptyState,
  IconArrowBack,
  IconButton,
  IconCheckCircleOutline,
  IconContentPaste,
  IconDeleteOutline,
  IconErrorOutline,
  IconFolderOpenOutline,
  IconHubOutline,
  IconLink,
  IconMovieOutline,
  IconPauseCircleOutline,
  IconPlayArrow,
  IconRestartAlt,
  IconSpeedOutline,
  IconVerifiedUserOutline,
  ProgressBar,
  SegmentBar,
  Select,
  Skeleton,
  SpeedChart,
  Switch,
  type TableColumnDef,
  TextField,
} from "../../ui";
import {
  DeleteDownloadsDialog,
  MediaToolDialog,
  RefreshUrlDialog,
  VerifyChecksumDialog,
} from "./DownloadDialogs";
import {
  buildSegmentSlicesFromItem,
  computeEtaSeconds,
  computeProgressPercent,
  formatEtaDuration,
  formatTransferDuration,
  isActiveTransferStatus,
  isMediaFileItem,
  isZipArchiveItem,
  mapIntegrityDisplay,
} from "./downloadFormatters";

type SegmentRow = Omit<SegmentItem_Serialize, "id"> & { id: string };

export interface DownloadDetailViewProps {
  id: string;
  embedded?: boolean;
  onNavigateToItem?: (newId: string) => void;
  onDeleted?: () => void;
}

export function DownloadDetailPage({ id }: { id: string }) {
  return <DownloadDetailView id={id} />;
}

export function DownloadDetailView({
  id,
  embedded = false,
  onNavigateToItem,
  onDeleted,
}: DownloadDetailViewProps) {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const [, navigate] = useLocation();
  const lastBrowseRoute = useAppStore((s) => s.lastBrowseRoute);
  const {
    downloads,
    getDownloadDetail,
    pauseDownload,
    resumeDownload,
    removeDownloads,
    redownloadItem,
    refreshDownloadUrl,
    verifyChecksum,
    verifyArchive,
    setDownloadSpeedLimit,
    downloadSpeedLimits,
    downloadSpeedHistory,
    torrentStats,
    updateTorrentFiles,
    openDownloadFile,
    openDownloadFolder,
  } = useDownloadsData();

  const [detail, setDetail] = useState<DownloadDetail_Serialize | null>(null);
  const [torrentSelectedIndices, setTorrentSelectedIndices] = useState<
    number[]
  >([]);
  const [updatingTorrentFiles, setUpdatingTorrentFiles] = useState(false);
  const [loading, setLoading] = useState(true);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [deleteBusy, setDeleteBusy] = useState(false);
  const [verifyOpen, setVerifyOpen] = useState(false);
  const [mediaToolMode, setMediaToolMode] = useState<
    "convert" | "shrink" | null
  >(null);
  const [refreshUrlOpen, setRefreshUrlOpen] = useState(false);
  const updateDownloadProxy = useAppStore((s) => s.updateDownloadProxy);
  const updateDownloadMirrors = useAppStore((s) => s.updateDownloadMirrors);
  const updateDownloadBrowserMode = useAppStore((s) => s.updateDownloadBrowserMode);
  const getDownloadPreviewInfo = useAppStore((s) => s.getDownloadPreviewInfo);
  const [mirrorsDraft, setMirrorsDraft] = useState("");
  const [proxyModeDraft, setProxyModeDraft] = useState<"global" | ProxyMode>("global");
  const [proxyHostDraft, setProxyHostDraft] = useState("");
  const [proxyPortDraft, setProxyPortDraft] = useState("8080");
  const [savingNetOpts, setSavingNetOpts] = useState(false);
  const [previewInfo, setPreviewInfo] = useState<DownloadPreviewInfo | null>(null);
  const [previewSrc, setPreviewSrc] = useState<string | null>(null);
  const [previewOpen, setPreviewOpen] = useState(false);
  const currentPerDownloadLimit = downloadSpeedLimits[id] ?? null;
  const [speedLimitDraft, setSpeedLimitDraft] = useState(
    currentPerDownloadLimit !== null ? String(currentPerDownloadLimit) : "",
  );

  const storeItem = useMemo(
    () => downloads.find((d) => d.id === id) ?? null,
    [downloads, id],
  );

  const liveTorrentStats = detail?.torrentStats ?? torrentStats[id] ?? null;
  useEffect(() => {
    const src = detail?.item ?? storeItem;
    if (!src) return;
    setMirrorsDraft((src.mirrorUrls ?? []).join(", "));
    if (src.proxyOverride) {
      setProxyModeDraft(src.proxyOverride.mode);
      setProxyHostDraft(src.proxyOverride.host);
      setProxyPortDraft(String(src.proxyOverride.port));
    } else {
      setProxyModeDraft("global");
      setProxyHostDraft("");
      setProxyPortDraft("8080");
    }
  }, [detail?.item, storeItem]);
  const torrentFiles = useMemo(() => {
    if (liveTorrentStats?.files?.length) return liveTorrentStats.files;
    if (detail?.torrentFiles?.length) return detail.torrentFiles;
    if (storeItem?.torrentFilesJson) {
      try {
        const parsed = JSON.parse(storeItem.torrentFilesJson) as unknown;
        if (Array.isArray(parsed)) {
          return parsed as NonNullable<
            DownloadDetail_Serialize["torrentFiles"]
          >;
        }
      } catch {
        return [];
      }
    }
    return [];
  }, [
    detail?.torrentFiles,
    liveTorrentStats?.files,
    storeItem?.torrentFilesJson,
  ]);

  const torrentFilesKey = useMemo(
    () =>
      `${id ?? ""}:${torrentFiles
        .filter((f) => f.selected)
        .map((f) => f.index)
        .join(",")}`,
    [id, torrentFiles],
  );

  useEffect(() => {
    const colonIdx = torrentFilesKey.indexOf(":");
    const rawIndices = colonIdx >= 0 ? torrentFilesKey.slice(colonIdx + 1) : "";
    setTorrentSelectedIndices(
      rawIndices
        ? rawIndices
            .split(",")
            .map((value) => Number.parseInt(value, 10))
            .filter((value) => !Number.isNaN(value))
        : [],
    );
  }, [torrentFilesKey]);

  const detailSpeedSamples = downloadSpeedHistory[id] ?? [];

  useEffect(() => {
    setSpeedLimitDraft(
      currentPerDownloadLimit !== null ? String(currentPerDownloadLimit) : "",
    );
  }, [currentPerDownloadLimit]);

  const loadDetail = useCallback(async () => {
    try {
      const res = await getDownloadDetail(id);
      setDetail(res);
    } catch {
      setDetail(null);
    } finally {
      setLoading(false);
    }
  }, [getDownloadDetail, id]);

  useEffect(() => {
    setLoading(true);
    void loadDetail();
  }, [loadDetail]);

  const item = detail?.item ?? storeItem;
  const segments = detail?.segments ?? [];
  const isActive = item ? isActiveTransferStatus(item.status) : false;

  // Live refresh of segments while transfer is active (visibility & in-flight guarded)
  useEffect(() => {
    if (!isActive) return;
    let inFlight = false;
    const timer = window.setInterval(() => {
      if (document.hidden || inFlight) return;
      inFlight = true;
      void loadDetail().finally(() => {
        inFlight = false;
      });
    }, 450);
    return () => window.clearInterval(timer);
  }, [isActive, loadDetail]);

  const segmentRows: SegmentRow[] = useMemo(
    () =>
      segments.map((seg) => ({
        ...seg,
        id: `${seg.downloadId}-${seg.segmentIndex}-${seg.id}`,
      })),
    [segments],
  );

  const segmentColumns: TableColumnDef<SegmentRow>[] = useMemo(
    () => [
      {
        id: "segmentIndex",
        label: t("downloads.detail.segmentCol"),
        render: (row) => (
          <span className="font-mono text-mono-sm text-dd-text tabular-nums">
            #{String(row.segmentIndex + 1).padStart(2, "0")}
          </span>
        ),
      },
      {
        id: "progress",
        label: t("downloads.detail.progressCol"),
        render: (row) => {
          const span =
            row.endByte >= row.startByte ? row.endByte - row.startByte + 1 : 0;
          const pct =
            row.status === "completed"
              ? 100
              : span > 0
                ? Math.min(100, Math.round((row.downloadedBytes / span) * 100))
                : 0;
          return (
            <div className="flex items-center gap-gutter-sm w-36">
              <ProgressBar
                value={pct}
                aria-label={`Segment ${row.segmentIndex + 1} ${pct}%`}
                tone={
                  row.status === "completed"
                    ? "success"
                    : row.status === "failed"
                      ? "error"
                      : row.status === "paused"
                        ? "muted"
                        : "primary"
                }
              />
              <span className="font-mono text-mono-sm text-dd-text-muted tabular-nums w-9 text-right">
                {pct}%
              </span>
            </div>
          );
        },
      },
      {
        id: "downloaded",
        label: t("downloads.detail.downloadedCol"),
        render: (row) => {
          const span =
            row.endByte >= row.startByte ? row.endByte - row.startByte + 1 : 0;
          return (
            <span className="font-mono text-mono-sm text-dd-text tabular-nums">
              {formatBytes(row.downloadedBytes, locale)}
              {span > 0 ? ` / ${formatBytes(span, locale)}` : ""}
            </span>
          );
        },
      },
      {
        id: "speed",
        label: t("downloads.detail.speedCol"),
        render: (row) => (
          <span className="font-mono text-mono-sm text-dd-text tabular-nums">
            {formatSpeed(row.speedBytesPerSec, locale)}
          </span>
        ),
      },
      {
        id: "status",
        label: t("downloads.detail.statusCol"),
        align: "right",
        render: (row) => {
          const key =
            row.status === "active"
              ? "segmentReceiving"
              : row.status === "completed"
                ? "segmentCompleted"
                : row.status === "paused"
                  ? "segmentPaused"
                  : row.status === "failed"
                    ? "segmentFailed"
                    : "segmentPending";
          const tone =
            row.status === "completed"
              ? "success"
              : row.status === "failed"
                ? "error"
                : row.status === "paused"
                  ? "warning"
                  : row.status === "active"
                    ? "accent"
                    : "neutral";
          return <Badge variant={tone}>{t(`downloads.detail.${key}`)}</Badge>;
        },
      },
    ],
    [locale, t],
  );

  if (loading && !item) {
    return (
      <div className="flex flex-col gap-gutter-xl flex-1">
        <div className="flex items-center gap-gutter-md">
          {!embedded ? (
            <IconButton
              aria-label={t("pages.detail.back")}
              onPress={() => navigate(lastBrowseRoute)}
            >
              <IconArrowBack className="w-4 h-4" />
            </IconButton>
          ) : null}
          <div className="flex flex-col gap-2 flex-1">
            <Skeleton className="h-6 w-64" />
            <Skeleton className="h-4 w-96" />
          </div>
        </div>
        <Skeleton className="h-36 w-full rounded-lg" />
        <Skeleton className="h-64 w-full rounded-lg" />
      </div>
    );
  }

  if (!item) {
    return (
      <div className="flex flex-col gap-gutter-xl flex-1">
        <div className="flex items-center gap-gutter-md">
          {!embedded ? (
            <IconButton
              aria-label={t("pages.detail.back")}
              onPress={() => navigate(lastBrowseRoute)}
            >
              <IconArrowBack className="w-4 h-4" />
            </IconButton>
          ) : null}
          <div className="flex flex-col">
            <h1 className="font-headline text-headline-lg text-dd-text">
              {t("pages.detail.notFoundTitle")}
            </h1>
            <span className="font-mono text-mono-sm text-dd-text-muted">
              ID: {id}
            </span>
          </div>
        </div>

        <div className="w-full flex-1 bg-dd-surface border border-dd-border rounded-lg flex items-center justify-center">
          <EmptyState
            icon={
              <span className="w-12 h-12 rounded-xl bg-dd-surface-container border border-dd-border flex items-center justify-center">
                <IconErrorOutline
                  aria-hidden="true"
                  className="w-6 h-6 text-dd-text-muted"
                />
              </span>
            }
            title={t("pages.detail.notFoundTitle")}
            description={t("pages.detail.notFoundDesc")}
            action={
              !embedded ? (
                <Button
                  variant="secondary"
                  onPress={() => navigate(lastBrowseRoute)}
                >
                  {t("pages.detail.back")}
                </Button>
              ) : undefined
            }
          />
        </div>
      </div>
    );
  }

  const pct = computeProgressPercent(item);
  const eta = computeEtaSeconds(
    item.downloadedBytes,
    item.totalBytes,
    item.speedBytesPerSec,
  );
  const segmentSlices = buildSegmentSlicesFromItem(item, segments);
  const integrityDisplay = mapIntegrityDisplay(item.integrityStatus);
  const isCompleted = item.status === "completed";
  const canResume =
    item.status === "paused" ||
    item.status === "failed" ||
    item.status === "scheduled";
  const isZip = isZipArchiveItem(item);
  const isMedia = isMediaFileItem(item);

  return (
    <div className="flex flex-col gap-gutter-xl flex-1">
      {/* Header */}
      <div className="flex flex-wrap items-start justify-between gap-gutter-md">
        <div className="flex items-start gap-gutter-md min-w-0">
          {!embedded ? (
            <IconButton
              aria-label={t("pages.detail.back")}
              onPress={() => navigate(lastBrowseRoute)}
            >
              <IconArrowBack className="w-4 h-4" />
            </IconButton>
          ) : null}
          <div className="flex flex-col gap-0.5 min-w-0">
            {embedded ? (
              <h2 className="font-headline text-headline-md text-dd-text truncate">
                {item.filename}
              </h2>
            ) : (
              <h1 className="font-headline text-headline-lg text-dd-text truncate">
                {item.filename}
              </h1>
            )}
            <span className="font-mono text-mono-sm text-dd-text-muted truncate max-w-2xl">
              {item.url}
            </span>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-gutter-sm shrink-0">
          {isActive ? (
            <Button
              variant="primary"
              onPress={() =>
                void pauseDownload(item.id).then(() => loadDetail())
              }
            >
              <IconPauseCircleOutline aria-hidden="true" className="w-4 h-4" />
              <span>{t("downloads.detail.pauseTransfer")}</span>
            </Button>
          ) : canResume ? (
            <Button
              variant="primary"
              onPress={() =>
                void resumeDownload(item.id).then(() => loadDetail())
              }
            >
              <IconPlayArrow aria-hidden="true" className="w-4 h-4" />
              <span>{t("downloads.detail.resumeTransfer")}</span>
            </Button>
          ) : null}

          {isCompleted ? (
            <Button
              variant="secondary"
              onPress={() =>
                void openDownloadFile(item.id).catch((err) =>
                  addToast({
                    title: err instanceof Error ? err.message : String(err),
                    tone: "error",
                  }),
                )
              }
            >
              <IconCheckCircleOutline aria-hidden="true" className="w-4 h-4" />
              <span>{t("downloads.menu.open")}</span>
            </Button>
          ) : null}

          <Button
            variant="secondary"
            onPress={() =>
              void openDownloadFolder({
                id: item.id,
                category: item.category,
              })
            }
          >
            <IconFolderOpenOutline aria-hidden="true" className="w-4 h-4" />
            <span>{t("downloads.menu.openFolder")}</span>
          </Button>

          <Button
            variant="secondary"
            onPress={() => {
              void navigator.clipboard?.writeText(item.url);
              addToast({
                title: t("downloads.toasts.urlCopied"),
                tone: "info",
              });
            }}
          >
            <IconContentPaste aria-hidden="true" className="w-4 h-4" />
            <span>{t("downloads.menu.copyUrl")}</span>
          </Button>

          <Button
            variant="secondary"
            onPress={() =>
              void redownloadItem(item.id).then((created) => {
                addToast({
                  title: t("downloads.toasts.redownloaded"),
                  tone: "success",
                });
                if (onNavigateToItem) {
                  onNavigateToItem(created.id);
                } else {
                  navigate(`/downloads/${created.id}`);
                }
              })
            }
          >
            <IconRestartAlt aria-hidden="true" className="w-4 h-4" />
            <span>{t("downloads.menu.redownload")}</span>
          </Button>

          {!isCompleted ? (
            <Button variant="secondary" onPress={() => setRefreshUrlOpen(true)}>
              <IconLink aria-hidden="true" className="w-4 h-4" />
              <span>{t("downloads.menu.refreshAddress")}</span>
            </Button>
          ) : null}

          <Button variant="danger" onPress={() => setDeleteOpen(true)}>
            <IconDeleteOutline aria-hidden="true" className="w-4 h-4" />
            <span>{t("downloads.bulk.delete")}</span>
          </Button>
        </div>
      </div>

      {/* Transfer Progress Card */}
      <Card className="flex flex-col gap-gutter-lg">
        <div className="flex flex-wrap items-end justify-between gap-gutter-md">
          <div className="flex items-baseline gap-gutter-md">
            <span className="font-headline text-headline-lg text-dd-text tabular-nums">
              <AnimatedNumber value={Math.round(pct)} suffix="%" />
            </span>
            <span className="font-body text-body-sm text-dd-text-muted tabular-nums">
              {t("downloads.detail.downloadedSummary", {
                done: formatBytes(item.downloadedBytes, locale),
                total: item.totalBytes
                  ? formatBytes(item.totalBytes, locale)
                  : t("downloads.row.unknownSize"),
              })}
            </span>
          </div>
          <span className="font-mono text-mono-sm text-dd-text tabular-nums">
            {isActive
              ? t("downloads.detail.speedAndEta", {
                  speed: formatSpeed(item.speedBytesPerSec, locale),
                  eta: formatEtaDuration(eta),
                })
              : t(`downloads.status.${item.status}`)}
          </span>
        </div>

        <ProgressBar
          value={pct}
          size="md"
          tone={
            item.status === "completed"
              ? "success"
              : item.status === "failed"
                ? "error"
                : item.status === "paused"
                  ? "muted"
                  : "primary"
          }
          aria-label={item.filename}
        />

        {detailSpeedSamples.length > 0 || isActive ? (
          <SpeedChart
            samples={detailSpeedSamples}
            locale={locale}
            height={92}
            title={t("downloads.detail.torrentSpeedChartTitle")}
            emptyLabel={t("pages.active.speedChartWaiting")}
            currentLabel={t("pages.active.speedChartCurrent")}
            avgLabel={t("pages.active.speedChartAvg")}
            peakLabel={t("pages.active.speedChartPeak")}
          />
        ) : null}

        <div className="flex flex-wrap items-end justify-between gap-gutter-md pt-gutter-sm border-t border-dd-border">
          <div className="flex items-end gap-gutter-sm">
            <TextField
              type="number"
              mono
              label={t("downloads.detail.speedLimitLabel")}
              placeholder={t("downloads.detail.speedLimitPlaceholder")}
              value={speedLimitDraft}
              onChange={setSpeedLimitDraft}
              className="w-44"
            />
            <Button
              size="sm"
              variant="secondary"
              className="whitespace-nowrap shrink-0"
              onPress={() => {
                const parsed = Number.parseInt(speedLimitDraft.trim(), 10);
                const nextLimit =
                  Number.isFinite(parsed) && parsed > 0 ? parsed : null;
                void setDownloadSpeedLimit(item.id, nextLimit).then(() =>
                  addToast({
                    title: t("downloads.detail.speedLimitToast"),
                    tone: "info",
                  }),
                );
              }}
            >
              {t("downloads.detail.applySpeedLimit")}
            </Button>
            {currentPerDownloadLimit !== null ? (
              <Button
                size="sm"
                variant="ghost"
                className="whitespace-nowrap shrink-0"
                onPress={() => {
                  setSpeedLimitDraft("");
                  void setDownloadSpeedLimit(item.id, null);
                }}
              >
                {t("downloads.detail.clearSpeedLimit")}
              </Button>
            ) : null}
          </div>

          <div className="flex items-center gap-gutter-xs">
            <IconSpeedOutline
              aria-hidden="true"
              className="w-4 h-4 text-dd-text-muted"
            />
            <Badge
              variant={currentPerDownloadLimit !== null ? "warning" : "neutral"}
            >
              {currentPerDownloadLimit !== null
                ? t("downloads.detail.speedLimitActive", {
                    kbps: formatNumber(currentPerDownloadLimit, locale),
                  })
                : t("downloads.detail.clearSpeedLimit")}
            </Badge>
          </div>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-4 gap-gutter-lg pt-gutter-sm border-t border-dd-border">
          <DetailMetaField
            label={t("downloads.detail.savePath")}
            value={item.savePath}
            mono
            className="md:col-span-2"
          />
          <DetailMetaField
            label={t("downloads.detail.activeThreads")}
            value={t("downloads.detail.threadsValue", {
              count: formatNumber(
                segments.filter((s) => s.status === "active").length ||
                  item.maxConnections,
                locale,
              ),
            })}
          />
          <DetailMetaField
            label={t("downloads.detail.resumeSupport")}
            value={
              item.resumable
                ? t("downloads.detail.resumeSupported")
                : t("downloads.detail.resumeUnsupported")
            }
          />
          <DetailMetaField
            label={t("downloads.detail.startedAt")}
            value={formatDateTime(item.createdAt, locale)}
          />
          <DetailMetaField
            label={t("downloads.columns.fileType")}
            value={
              resolveFileTypeMeta(item.filename, item.mimeType, item.category)
                .typeLabel
            }
          />
          <DetailMetaField
            label={t("downloads.columns.downloadDuration")}
            value={formatTransferDuration(item, locale) ?? "—"}
          />
        </div>
      </Card>

      {/* Torrent Peers & Selective File Checklist */}
      {item.sourceKind === "torrent" ? (
        <Card className="flex flex-col gap-gutter-md">
          <div className="flex flex-wrap items-center justify-between gap-gutter-md">
            <div className="flex items-center gap-gutter-sm">
              <IconHubOutline
                aria-hidden="true"
                className="w-4 h-4 text-dd-text-muted"
              />
              <h2 className="font-title text-title-md text-dd-text">
                {t("downloads.detail.torrentFilesTitle")}
              </h2>
              <Badge
                variant={liveTorrentStats?.seeding ? "success" : "neutral"}
              >
                {liveTorrentStats?.seeding
                  ? t("downloads.detail.torrentSeedingBadge")
                  : t("downloads.detail.torrentBadge")}
              </Badge>
            </div>
            {liveTorrentStats ? (
              <div className="flex items-center gap-gutter-md font-mono text-mono-sm text-dd-text-muted tabular-nums">
                <span>
                  {t("downloads.detail.torrentPeersSummary", {
                    peers: liveTorrentStats.peersConnected,
                    seeders: liveTorrentStats.seeders,
                  })}
                </span>
                <span>
                  {t("downloads.detail.torrentUploadSummary", {
                    speed: formatSpeed(
                      liveTorrentStats.uploadSpeedBytesPerSec,
                      locale,
                    ),
                    uploaded: formatBytes(
                      liveTorrentStats.uploadedBytes,
                      locale,
                    ),
                  })}
                </span>
              </div>
            ) : null}
          </div>

          {torrentFiles.length > 0 ? (
            <>
              <div className="max-h-64 overflow-auto dropdock-scroll rounded-md border border-dd-border divide-y divide-dd-border">
                {torrentFiles.map((file) => {
                  const checked = torrentSelectedIndices.includes(file.index);
                  return (
                    <Checkbox
                      key={file.index}
                      label={file.path}
                      trailing={formatBytes(file.sizeBytes, locale)}
                      isSelected={checked}
                      onChange={(nextSelected) => {
                        setTorrentSelectedIndices((prev) =>
                          nextSelected
                            ? Array.from(new Set([...prev, file.index]))
                            : prev.filter((idx) => idx !== file.index),
                        );
                      }}
                    />
                  );
                })}
              </div>
              <div className="flex flex-wrap items-center justify-between gap-gutter-sm">
                <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums">
                  {t("downloads.detail.torrentFilesSelected", {
                    selected: torrentSelectedIndices.length,
                    total: torrentFiles.length,
                  })}
                </span>
                <Button
                  size="sm"
                  variant="secondary"
                  isDisabled={
                    updatingTorrentFiles || torrentSelectedIndices.length === 0
                  }
                  onPress={() => {
                    setUpdatingTorrentFiles(true);
                    void updateTorrentFiles(item.id, torrentSelectedIndices)
                      .then(() => {
                        addToast({
                          title: t("downloads.detail.torrentFilesUpdatedToast"),
                          tone: "success",
                        });
                      })
                      .catch((err) =>
                        addToast({
                          title:
                            err instanceof Error ? err.message : String(err),
                          tone: "error",
                        }),
                      )
                      .finally(() => setUpdatingTorrentFiles(false));
                  }}
                >
                  {t("downloads.detail.torrentApplyFiles")}
                </Button>
              </div>
            </>
          ) : (
            <p className="font-body text-body-sm text-dd-text-muted">
              {t("downloads.detail.torrentNoFilesMetadata")}
            </p>
          )}
        </Card>
      ) : (
        <section className="flex flex-col gap-gutter-md">
          <div className="flex items-center justify-between gap-gutter-md">
            <div className="flex items-center gap-gutter-md">
              <h2 className="font-title text-title-md text-dd-text">
                {t("downloads.detail.segmentConnections")}
              </h2>
              <Badge>
                {t("downloads.detail.segmentCount", {
                  count: formatNumber(
                    segments.length || segmentSlices.length,
                    locale,
                  ),
                })}
              </Badge>
            </div>
          </div>

          <SegmentBar
            segments={segmentSlices}
            height="md"
            aria-label={t("downloads.detail.segmentConnections")}
          />

          {segmentRows.length > 0 ? (
            <DataTable
              aria-label={t("downloads.detail.segmentConnections")}
              columns={segmentColumns}
              rows={segmentRows}
            />
          ) : (
            <div className="p-gutter-lg rounded-lg bg-dd-surface border border-dd-border font-body text-body-sm text-dd-text-muted">
              {t("downloads.detail.noSegmentsYet")}
            </div>
          )}
        </section>
      )}

      {/* Progressive Media Preview (playable while downloading) */}
      {item.category === "media" ? (
        <Card className="flex flex-col gap-gutter-md">
          <div className="flex flex-wrap items-center justify-between gap-gutter-md">
            <div className="flex items-center gap-gutter-sm">
              <h2 className="font-title text-title-md text-dd-text">
                {t("downloads.detail.progressivePreviewTitle")}
              </h2>
              {previewInfo?.isPartial ? (
                <Badge variant="warning">
                  {t("downloads.detail.progressivePreviewPartial")}
                </Badge>
              ) : null}
            </div>
            <Button
              size="sm"
              variant="secondary"
              isDisabled={item.downloadedBytes === 0}
              onPress={() => {
                void getDownloadPreviewInfo(item.id)
                  .then(async (info) => {
                    setPreviewInfo(info);
                    if (isTauriRuntime()) {
                      const { convertFileSrc } = await import("@tauri-apps/api/core");
                      setPreviewSrc(convertFileSrc(info.path));
                    } else {
                      setPreviewSrc(item.url);
                    }
                    setPreviewOpen(true);
                  })
                  .catch((err) =>
                    addToast({
                      title: err instanceof Error ? err.message : String(err),
                      tone: "error",
                    }),
                  );
              }}
            >
              <IconPlayArrow aria-hidden="true" className="w-4 h-4" />
              <span>{t("downloads.detail.progressivePreviewAction")}</span>
            </Button>
          </div>
          {previewOpen && previewSrc ? (
            previewInfo?.mimeHint.startsWith("audio/") ? (
              <audio
                controls
                preload="metadata"
                src={previewSrc}
                className="w-full"
              >
                <track kind="captions" />
              </audio>
            ) : (
              <video
                controls
                preload="metadata"
                src={previewSrc}
                className="w-full max-h-80 rounded-lg bg-dd-surface-lowest border border-dd-border"
              >
                <track kind="captions" />
              </video>
            )
          ) : (
            <p className="font-body text-body-sm text-dd-text-muted">
              {t("downloads.detail.progressivePreviewDesc")}
            </p>
          )}
        </Card>
      ) : null}

      {/* Source & Integrity Metadata */}
      <Card className="flex flex-col gap-gutter-lg">
        <div className="flex flex-wrap items-center justify-between gap-gutter-md">
          <h2 className="font-title text-title-md text-dd-text">
            {t("downloads.detail.metadataTitle")}
          </h2>
          {isCompleted ? (
            <div className="flex items-center gap-gutter-sm">
              <Button variant="secondary" onPress={() => setVerifyOpen(true)}>
                <IconVerifiedUserOutline
                  aria-hidden="true"
                  className="w-4 h-4"
                />
                <span>{t("downloads.menu.verifyChecksum")}</span>
              </Button>
              {isZip ? (
                <Button
                  variant="secondary"
                  onPress={() =>
                    void verifyArchive(item.id)
                      .then((report) => {
                        addToast({
                          title:
                            report.integrityStatus === "archiveVerified"
                              ? t("downloads.toasts.archiveVerified", {
                                  entries: report.entryCount,
                                })
                              : t("downloads.toasts.archiveInvalid"),
                          tone:
                            report.integrityStatus === "archiveVerified"
                              ? "success"
                              : "error",
                        });
                        return loadDetail();
                      })
                      .catch((err) =>
                        addToast({
                          title:
                            err instanceof Error ? err.message : String(err),
                          tone: "error",
                        }),
                      )
                  }
                >
                  <IconVerifiedUserOutline
                    aria-hidden="true"
                    className="w-4 h-4"
                  />
                  <span>{t("downloads.menu.verifyArchive")}</span>
                </Button>
              ) : null}
              {isMedia ? (
                <>
                  <Button
                    variant="secondary"
                    onPress={() => setMediaToolMode("convert")}
                  >
                    <IconMovieOutline aria-hidden="true" className="w-4 h-4" />
                    <span>{t("downloads.menu.convertMedia")}</span>
                  </Button>
                  <Button
                    variant="secondary"
                    onPress={() => setMediaToolMode("shrink")}
                  >
                    <IconSpeedOutline aria-hidden="true" className="w-4 h-4" />
                    <span>{t("downloads.menu.shrinkMedia")}</span>
                  </Button>
                </>
              ) : null}
            </div>
          ) : null}
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-gutter-lg">
          <DetailMetaField
            label={t("downloads.detail.sourceUrl")}
            value={item.url}
            mono
          />
          <DetailMetaField
            label={t("downloads.detail.finalUrl")}
            value={item.finalUrl ?? item.url}
            mono
          />
          <DetailMetaField
            label={t("downloads.detail.etag")}
            value={item.etag ?? "—"}
            mono
          />
          <DetailMetaField
            label={t("downloads.detail.mimeType")}
            value={item.mimeType ?? "—"}
            mono
          />
          <div className="flex flex-col gap-1">
            <span className="font-label text-label-md text-dd-text-muted">
              {t("downloads.detail.integrityStatus")}
            </span>
            <div>
              {item.status !== "completed" &&
              item.integrityStatus === "none" ? (
                <Badge>{t("downloads.detail.notVerifiedYet")}</Badge>
              ) : (
                <Badge variant={integrityDisplay.tone}>
                  {t(`downloads.integrity.${integrityDisplay.key}`)}
                </Badge>
              )}
            </div>
          </div>
          <DetailMetaField
            label={t("downloads.detail.verifiedHash")}
            value={item.verifiedHash ?? t("downloads.detail.notVerifiedYet")}
            mono
          />
          <DetailMetaField
            label={t("downloads.detail.protocol")}
            value={
              item.url.toLowerCase().startsWith("ftps://")
                ? "FTPS"
                : item.sourceKind === "ftp" || item.url.toLowerCase().startsWith("ftp://")
                  ? "FTP"
                  : item.sourceKind === "torrent"
                    ? "BitTorrent"
                    : "HTTP/HTTPS"
            }
            mono
          />
          <div className="flex items-center justify-between md:col-span-2 pt-gutter-sm border-t border-dd-border">
            <Switch
              label={t("addUrl.browserModeLabel")}
              isSelected={Boolean(item.browserMode)}
              onChange={(checked) => {
                void updateDownloadBrowserMode(item.id, checked)
                  .then(() => loadDetail())
                  .catch((err) =>
                    addToast({
                      title: err instanceof Error ? err.message : String(err),
                      tone: "error",
                    }),
                  );
              }}
            />
          </div>
          <div className="md:col-span-2 flex flex-col gap-gutter-sm pt-gutter-sm border-t border-dd-border">
            <div className="flex flex-wrap items-end gap-gutter-sm">
              <div className="flex-1 min-w-60">
                <TextField
                  label={t("addUrl.mirrorsLabel")}
                  mono
                  value={mirrorsDraft}
                  onChange={setMirrorsDraft}
                  placeholder={t("addUrl.mirrorsPlaceholder")}
                />
              </div>
              <Button
                variant="secondary"
                isDisabled={savingNetOpts || isCompleted}
                onPress={() => {
                  setSavingNetOpts(true);
                  const list = mirrorsDraft
                    .split(/[\n,]+/)
                    .map((u) => u.trim())
                    .filter(Boolean);
                  void updateDownloadMirrors(item.id, list)
                    .then(() => {
                      addToast({
                        title: t("downloads.toasts.mirrorsSaved"),
                        tone: "success",
                      });
                      return loadDetail();
                    })
                    .catch((err) =>
                      addToast({
                        title: err instanceof Error ? err.message : String(err),
                        tone: "error",
                      }),
                    )
                    .finally(() => setSavingNetOpts(false));
                }}
              >
                {t("downloads.detail.saveMirrors")}
              </Button>
            </div>
            <div className="flex flex-wrap items-end gap-gutter-sm">
              <div className="w-44">
                <Select<"global" | ProxyMode>
                  label={t("addUrl.proxyOverrideLabel")}
                  selectedKey={proxyModeDraft}
                  onSelectionChange={setProxyModeDraft}
                  options={[
                    { id: "global", label: t("addUrl.proxyGlobal") },
                    { id: "direct", label: t("settings.bandwidth.proxyDirect") },
                    { id: "system", label: t("settings.bandwidth.proxySystem") },
                    { id: "http", label: t("settings.bandwidth.proxyHttp") },
                    { id: "socks5", label: t("settings.bandwidth.proxySocks5") },
                  ]}
                />
              </div>
              {proxyModeDraft === "http" || proxyModeDraft === "socks5" ? (
                <>
                  <div className="w-48">
                    <TextField
                      label={t("settings.bandwidth.proxyHost")}
                      mono
                      value={proxyHostDraft}
                      onChange={setProxyHostDraft}
                      placeholder="127.0.0.1"
                    />
                  </div>
                  <div className="w-24">
                    <TextField
                      label={t("settings.bandwidth.proxyPort")}
                      mono
                      inputMode="numeric"
                      value={proxyPortDraft}
                      onChange={setProxyPortDraft}
                      placeholder="8080"
                    />
                  </div>
                </>
              ) : null}
              <Button
                variant="secondary"
                isDisabled={savingNetOpts || isCompleted}
                onPress={() => {
                  setSavingNetOpts(true);
                  const ov: ProxyOverride | null =
                    proxyModeDraft === "global"
                      ? null
                      : {
                          mode: proxyModeDraft,
                          host: proxyHostDraft.trim(),
                          port: Number.parseInt(proxyPortDraft, 10) || 8080,
                        };
                  void updateDownloadProxy(item.id, ov)
                    .then(() => {
                      addToast({
                        title: t("downloads.toasts.proxySaved"),
                        tone: "success",
                      });
                      return loadDetail();
                    })
                    .catch((err) =>
                      addToast({
                        title: err instanceof Error ? err.message : String(err),
                        tone: "error",
                      }),
                    )
                    .finally(() => setSavingNetOpts(false));
                }}
              >
                {t("settings.bandwidth.saveProxy")}
              </Button>
            </div>
          </div>
        </div>
      </Card>

      <DeleteDownloadsDialog
        isOpen={deleteOpen}
        count={1}
        busy={deleteBusy}
        onOpenChange={setDeleteOpen}
        onConfirmRemoveList={() => {
          setDeleteBusy(true);
          void removeDownloads([item.id], false, false)
            .then(() => {
              setDeleteOpen(false);
              if (onDeleted) {
                onDeleted();
              } else {
                navigate(lastBrowseRoute);
              }
            })
            .finally(() => setDeleteBusy(false));
        }}
        onConfirmMoveToRecycleBin={() => {
          setDeleteBusy(true);
          void removeDownloads([item.id], true, true)
            .then(() => {
              setDeleteOpen(false);
              if (onDeleted) {
                onDeleted();
              } else {
                navigate(lastBrowseRoute);
              }
            })
            .finally(() => setDeleteBusy(false));
        }}
      />

      <VerifyChecksumDialog
        isOpen={verifyOpen}
        filename={item.filename}
        initialExpectedHash={item.expectedSha256}
        onOpenChange={setVerifyOpen}
        onRunVerify={async (
          algorithm: ChecksumAlgorithm,
          expected: string | null,
        ) => {
          const report = await verifyChecksum(item.id, algorithm, expected);
          addToast({
            title:
              report.matches === false
                ? t("downloads.toasts.checksumMismatch")
                : report.matches === true
                  ? t("downloads.toasts.checksumMatch", {
                      algorithm: report.algorithm.toUpperCase(),
                    })
                  : t("downloads.toasts.checksumComputed", {
                      algorithm: report.algorithm.toUpperCase(),
                    }),
            tone: report.matches === false ? "error" : "success",
          });
          await loadDetail();
          return report;
        }}
      />

      <RefreshUrlDialog
        isOpen={refreshUrlOpen}
        filename={item.filename}
        currentUrl={item.url}
        onOpenChange={setRefreshUrlOpen}
        onConfirm={async (newUrl) => {
          await refreshDownloadUrl(item.id, newUrl, true);
          addToast({
            title: t("downloads.toasts.urlRefreshed"),
            tone: "success",
          });
          await loadDetail();
        }}
      />

      {mediaToolMode ? (
        <MediaToolDialog
          isOpen
          mode={mediaToolMode}
          filename={item.filename}
          savePath={item.savePath}
          locale={locale}
          onOpenChange={(open) => {
            if (!open) setMediaToolMode(null);
          }}
          onCompleted={(res) => {
            addToast({
              title: t("downloads.toasts.mediaToolDone", {
                size: formatBytes(res.sizeBytes, locale),
              }),
              tone: "success",
            });
          }}
        />
      ) : null}
    </div>
  );
}

function DetailMetaField({
  label,
  value,
  mono = false,
  className = "",
}: {
  label: string;
  value: string;
  mono?: boolean;
  className?: string;
}) {
  return (
    <div className={`flex flex-col gap-0.5 min-w-0 ${className}`.trim()}>
      <span className="font-label text-label-md text-dd-text-muted">
        {label}
      </span>
      <span
        className={`${mono ? "font-mono text-mono-sm" : "font-body text-body-sm"} text-dd-text break-all`}
      >
        {value}
      </span>
    </div>
  );
}
