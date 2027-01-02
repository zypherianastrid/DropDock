import {
  type ReactNode,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { Key, Selection, SortDescriptor } from "react-aria-components";
import { useTranslation } from "react-i18next";
import { useLocation } from "wouter";
import type {
  ChecksumAlgorithm,
  DownloadItem_Serialize,
} from "../../lib/bindings";
import { resolveFileTypeMeta } from "../../lib/fileExtensions";
import {
  formatBytes,
  formatDateTime,
  formatNumber,
  formatSpeed,
} from "../../lib/format";
import { useDownloadsData } from "../../lib/useAppData";
import { useViewportPageSize } from "../../lib/useViewportPageSize";
import {
  addToast,
  Badge,
  Button,
  ControlledContextMenu,
  DataTable,
  IconButton,
  IconCheckCircleOutline,
  IconContentPaste,
  IconDeleteOutline,
  IconFolderOpenOutline,
  IconHubOutline,
  IconInfoOutline,
  IconLink,
  IconMoreHoriz,
  IconMovieOutline,
  IconPauseCircleOutline,
  IconPlayArrow,
  IconRestartAlt,
  IconSpeedOutline,
  IconVerifiedUserOutline,
  Menu,
  type MenuEntry,
  PaginationBar,
  ProgressBar,
  type TableColumnDef,
} from "../../ui";
import { CATEGORY_TONES, CategoryIcon } from "./CategoryIcon";
import {
  DeleteDownloadsDialog,
  MediaToolDialog,
  RefreshUrlDialog,
  VerifyChecksumDialog,
} from "./DownloadDialogs";
import {
  computeEtaSeconds,
  computeProgressPercent,
  extractHost,
  extractParentFolder,
  formatDownloadSizeSummary,
  formatEtaDuration,
  formatTransferDuration,
  isActiveTransferStatus,
  isMediaFileItem,
  isZipArchiveItem,
  mapIntegrityDisplay,
} from "./downloadFormatters";

type QueueTableVariant =
  | "all"
  | "active"
  | "paused"
  | "completed"
  | "scheduled"
  | "category";

export interface DownloadQueueTableProps {
  rows: readonly DownloadItem_Serialize[];
  variant: QueueTableVariant;
  sortDescriptor?: SortDescriptor;
  onSortChange?: (descriptor: SortDescriptor) => void;
  emptyState: ReactNode;
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
  return target.isContentEditable;
}

function resolveSelectedIds(
  selection: Selection,
  rows: readonly DownloadItem_Serialize[],
): string[] {
  if (selection === "all") {
    return rows.map((row) => row.id);
  }
  const visibleSet = new Set(rows.map((row) => row.id));
  const ids: string[] = [];
  for (const key of selection) {
    const str = String(key);
    if (visibleSet.has(str)) ids.push(str);
  }
  return ids;
}

export function DownloadQueueTable({
  rows,
  variant,
  sortDescriptor,
  onSortChange,
  emptyState,
}: DownloadQueueTableProps) {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const [, navigate] = useLocation();
  const {
    settings,
    pauseDownload,
    resumeDownload,
    pauseDownloads,
    resumeDownloads,
    removeDownloads,
    redownloadItem,
    refreshDownloadUrl,
    torrentStats,
    verifyChecksum,
    verifyArchive,
    openDownloadFile,
    openDownloadFolder,
  } = useDownloadsData();

  const [selectedKeys, setSelectedKeys] = useState<Selection>(new Set());
  const [contextState, setContextState] = useState<{
    open: boolean;
    point: { x: number; y: number };
    row: DownloadItem_Serialize | null;
  }>({ open: false, point: { x: 0, y: 0 }, row: null });
  const [deleteTargetIds, setDeleteTargetIds] = useState<string[] | null>(null);
  const [deleteBusy, setDeleteBusy] = useState(false);
  const [verifyTarget, setVerifyTarget] =
    useState<DownloadItem_Serialize | null>(null);
  const [refreshUrlTarget, setRefreshUrlTarget] =
    useState<DownloadItem_Serialize | null>(null);
  const [mediaToolTarget, setMediaToolTarget] = useState<{
    item: DownloadItem_Serialize;
    mode: "convert" | "shrink";
  } | null>(null);

  const selectedIds = useMemo(
    () => resolveSelectedIds(selectedKeys, rows),
    [selectedKeys, rows],
  );
  const selectedRows = useMemo(() => {
    const idSet = new Set(selectedIds);
    return rows.filter((row) => idSet.has(row.id));
  }, [rows, selectedIds]);

  const rowMap = useMemo(() => {
    const map = new Map<string, DownloadItem_Serialize>();
    for (const r of rows) map.set(r.id, r);
    return map;
  }, [rows]);

  const handleCopyUrl = useCallback(
    async (item: DownloadItem_Serialize) => {
      try {
        await navigator.clipboard?.writeText(item.url);
        addToast({ title: t("downloads.toasts.urlCopied"), tone: "info" });
      } catch {
        addToast({ title: item.url, tone: "info" });
      }
    },
    [t],
  );

  const handleConfirmDelete = async (moveToRecycleBin: boolean) => {
    if (!deleteTargetIds || deleteTargetIds.length === 0) return;
    setDeleteBusy(true);
    try {
      const removed = await removeDownloads(
        deleteTargetIds,
        moveToRecycleBin,
        moveToRecycleBin,
      );
      setSelectedKeys(new Set());
      setDeleteTargetIds(null);
      addToast({
        title: moveToRecycleBin
          ? t("downloads.toasts.recycled", { count: removed })
          : t("downloads.toasts.removed", { count: removed }),
        tone: "info",
      });
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    } finally {
      setDeleteBusy(false);
    }
  };

  const runActionForItem = useCallback(
    async (
      actionId: string,
      item: DownloadItem_Serialize,
      multiIds?: readonly string[],
    ) => {
      const targetIds =
        multiIds && multiIds.length > 1 && multiIds.includes(item.id)
          ? [...multiIds]
          : [item.id];

      try {
        switch (actionId) {
          case "open":
            await openDownloadFile(item.id);
            break;
          case "openFolder":
            await openDownloadFolder({ id: item.id, category: item.category });
            break;
          case "copyUrl":
            await handleCopyUrl(item);
            break;
          case "pause":
            if (targetIds.length > 1) {
              await pauseDownloads(targetIds);
            } else {
              await pauseDownload(item.id);
            }
            addToast({ title: t("downloads.toasts.paused"), tone: "info" });
            break;
          case "resume":
            if (targetIds.length > 1) {
              await resumeDownloads(targetIds);
            } else {
              await resumeDownload(item.id);
            }
            addToast({ title: t("downloads.toasts.resumed"), tone: "info" });
            break;
          case "redownload":
            await redownloadItem(item.id);
            addToast({
              title: t("downloads.toasts.redownloaded"),
              tone: "success",
            });
            break;
          case "refreshUrl":
            setRefreshUrlTarget(item);
            break;
          case "verifyChecksum":
            setVerifyTarget(item);
            break;
          case "convertMedia":
            setMediaToolTarget({ item, mode: "convert" });
            break;
          case "shrinkMedia":
            setMediaToolTarget({ item, mode: "shrink" });
            break;
          case "verifyArchive": {
            const report = await verifyArchive(item.id);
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
            break;
          }
          case "properties":
            navigate(`/downloads/${item.id}`);
            break;
          case "delete":
            setDeleteTargetIds(targetIds);
            break;
          default:
            break;
        }
      } catch (err) {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      }
    },
    [
      handleCopyUrl,
      navigate,
      openDownloadFile,
      openDownloadFolder,
      pauseDownload,
      pauseDownloads,
      redownloadItem,
      resumeDownload,
      resumeDownloads,
      t,
      verifyArchive,
    ],
  );

  const buildMenuItems = useCallback(
    (item: DownloadItem_Serialize): MenuEntry[] => {
      const canPause = isActiveTransferStatus(item.status);
      const canResume =
        item.status === "paused" ||
        item.status === "failed" ||
        item.status === "scheduled";
      const isCompleted = item.status === "completed";
      const isZip = isZipArchiveItem(item);
      const isMedia = isMediaFileItem(item);

      return [
        ...(isCompleted
          ? [
              {
                id: "open",
                label: t("downloads.menu.open"),
                icon: <IconCheckCircleOutline className="w-4 h-4" />,
              },
            ]
          : []),
        {
          id: "openFolder",
          label: t("downloads.menu.openFolder"),
          icon: <IconFolderOpenOutline className="w-4 h-4" />,
        },
        {
          id: "copyUrl",
          label: t("downloads.menu.copyUrl"),
          icon: <IconContentPaste className="w-4 h-4" />,
          separatorAfter: true,
        },
        ...(canPause
          ? [
              {
                id: "pause",
                label: t("downloads.menu.pause"),
                icon: <IconPauseCircleOutline className="w-4 h-4" />,
                shortcut: "Space",
              },
            ]
          : []),
        ...(canResume
          ? [
              {
                id: "resume",
                label: t("downloads.menu.resume"),
                icon: <IconPlayArrow className="w-4 h-4" />,
                shortcut: "Space",
              },
            ]
          : []),
        {
          id: "redownload",
          label: t("downloads.menu.redownload"),
          icon: <IconRestartAlt className="w-4 h-4" />,
          separatorAfter: isCompleted,
        },
        ...(!isCompleted
          ? [
              {
                id: "refreshUrl",
                label: t("downloads.menu.refreshAddress"),
                icon: <IconLink className="w-4 h-4" />,
              },
            ]
          : []),
        ...(isCompleted
          ? [
              {
                id: "verifyChecksum",
                label: t("downloads.menu.verifyChecksum"),
                icon: <IconVerifiedUserOutline className="w-4 h-4" />,
              },
              ...(isZip
                ? [
                    {
                      id: "verifyArchive",
                      label: t("downloads.menu.verifyArchive"),
                      icon: <IconVerifiedUserOutline className="w-4 h-4" />,
                    },
                  ]
                : []),
              ...(isMedia
                ? [
                    {
                      id: "convertMedia",
                      label: t("downloads.menu.convertMedia"),
                      icon: <IconMovieOutline className="w-4 h-4" />,
                    },
                    {
                      id: "shrinkMedia",
                      label: t("downloads.menu.shrinkMedia"),
                      icon: <IconSpeedOutline className="w-4 h-4" />,
                    },
                  ]
                : []),
            ]
          : []),
        {
          id: "properties",
          label: t("downloads.menu.properties"),
          icon: <IconInfoOutline className="w-4 h-4" />,
          shortcut: "Enter",
          separatorAfter: true,
        },
        {
          id: "delete",
          label: t("downloads.menu.delete"),
          icon: <IconDeleteOutline className="w-4 h-4" />,
          tone: "danger",
          shortcut: "Del",
        },
      ];
    },
    [t],
  );

  // Queue keyboard shortcuts: Space (pause/resume), Delete (remove/recycle), Esc (clear selection)
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (isEditableTarget(event.target)) return;
      if (
        deleteTargetIds ||
        verifyTarget ||
        refreshUrlTarget ||
        contextState.open
      ) {
        return;
      }

      if (event.key === "Escape" && selectedIds.length > 0) {
        event.preventDefault();
        setSelectedKeys(new Set());
        return;
      }

      if (selectedIds.length === 0) return;

      if (
        event.key === " " &&
        !event.ctrlKey &&
        !event.metaKey &&
        !event.altKey
      ) {
        const target = event.target as HTMLElement | null;
        if (target?.closest("button")) return;
        event.preventDefault();
        const hasActive = selectedRows.some((r) =>
          isActiveTransferStatus(r.status),
        );
        if (hasActive) {
          void pauseDownloads(selectedIds);
        } else {
          void resumeDownloads(selectedIds);
        }
        return;
      }

      if (
        event.key === "Delete" &&
        !event.ctrlKey &&
        !event.metaKey &&
        !event.altKey
      ) {
        event.preventDefault();
        setDeleteTargetIds(selectedIds);
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    contextState.open,
    deleteTargetIds,
    pauseDownloads,
    refreshUrlTarget,
    resumeDownloads,
    selectedIds,
    selectedRows,
    verifyTarget,
  ]);

  const columns: TableColumnDef<DownloadItem_Serialize>[] = useMemo(() => {
    const fileCol: TableColumnDef<DownloadItem_Serialize> = {
      id: "name",
      label: t("downloads.columns.fileName"),
      allowsSorting: true,
      width: "2.4fr",
      minWidth: 190,
      render: (row) => {
        const fileMeta = resolveFileTypeMeta(
          row.filename,
          row.mimeType,
          row.category,
        );
        const durationText = formatTransferDuration(row, locale);
        const parentFolder = extractParentFolder(row.savePath);
        const liveTorrent =
          row.sourceKind === "torrent" ? torrentStats[row.id] : undefined;
        const torrentMetaSuffix =
          row.sourceKind === "torrent"
            ? liveTorrent
              ? liveTorrent.seeding
                ? ` · ${t("downloads.detail.torrentSeedingBadge")} (${t("downloads.detail.torrentPeersSummary", { peers: liveTorrent.peersConnected, seeders: liveTorrent.seeders })})`
                : ` · ${t("downloads.detail.torrentPeersSummary", { peers: liveTorrent.peersConnected, seeders: liveTorrent.seeders })}`
              : ""
            : "";
        const metaSummary = durationText
          ? `${fileMeta.typeLabel} · ${
              row.status === "completed"
                ? t("downloads.row.downloadedIn", { duration: durationText })
                : t("downloads.row.elapsed", { duration: durationText })
            } · ${parentFolder}${torrentMetaSuffix}`
          : `${fileMeta.typeLabel} · ${parentFolder}${torrentMetaSuffix}`;

        return (
          <div className="flex items-center gap-gutter-sm lg:gap-gutter-md w-full min-w-0 overflow-hidden">
            <CategoryIcon
              category={row.category}
              filename={row.filename}
              mimeType={row.mimeType}
            />
            <div className="flex flex-col min-w-0 flex-1">
              <div className="flex items-center gap-1.5 min-w-0">
                <span
                  className="font-body text-body-md text-dd-text font-medium truncate"
                  title={row.filename}
                >
                  {row.filename}
                </span>
                {row.sourceKind === "torrent" ? (
                  <Badge variant={liveTorrent?.seeding ? "success" : "neutral"}>
                    <IconHubOutline className="w-3 h-3 mr-0.5 inline-block" />
                    {t("downloads.detail.torrentBadge")}
                  </Badge>
                ) : null}
              </div>
              <span
                className="font-mono text-mono-xs text-dd-text-muted tabular-nums truncate"
                title={metaSummary}
              >
                {metaSummary}
              </span>
            </div>
          </div>
        );
      },
    };

    const actionsCol: TableColumnDef<DownloadItem_Serialize> = {
      id: "actions",
      label: t("downloads.columns.actions"),
      align: "right",
      width: 142,
      minWidth: 142,
      render: (row) => {
        const canPause = isActiveTransferStatus(row.status);
        const canResume =
          row.status === "paused" ||
          row.status === "failed" ||
          row.status === "scheduled";
        const isCompleted = row.status === "completed";
        const compactBtn = "w-7 h-7";

        return (
          <div className="inline-flex items-center justify-end gap-0.5 shrink-0 whitespace-nowrap">
            {canPause ? (
              <IconButton
                aria-label={`${t("downloads.menu.pause")} ${row.filename}`}
                tooltip={t("downloads.menu.pause")}
                className={compactBtn}
                onPress={() => void runActionForItem("pause", row)}
              >
                <IconPauseCircleOutline className="w-4 h-4" />
              </IconButton>
            ) : null}
            {canResume ? (
              <IconButton
                aria-label={`${t("downloads.menu.resume")} ${row.filename}`}
                tooltip={t("downloads.menu.resume")}
                className={compactBtn}
                onPress={() => void runActionForItem("resume", row)}
              >
                <IconPlayArrow className="w-4 h-4" />
              </IconButton>
            ) : null}
            {isCompleted ? (
              <>
                <IconButton
                  aria-label={`${t("downloads.menu.openFolder")} ${row.filename}`}
                  tooltip={t("downloads.menu.openFolder")}
                  className={compactBtn}
                  onPress={() => void runActionForItem("openFolder", row)}
                >
                  <IconFolderOpenOutline className="w-4 h-4" />
                </IconButton>
                <IconButton
                  aria-label={`${t("downloads.menu.verifyChecksum")} ${row.filename}`}
                  tooltip={t("downloads.menu.verifyChecksum")}
                  className={compactBtn}
                  onPress={() => setVerifyTarget(row)}
                >
                  <IconVerifiedUserOutline className="w-4 h-4" />
                </IconButton>
              </>
            ) : null}
            <IconButton
              aria-label={`${t("downloads.menu.properties")} ${row.filename}`}
              tooltip={t("downloads.menu.properties")}
              className={compactBtn}
              onPress={() => navigate(`/downloads/${row.id}`)}
            >
              <IconInfoOutline className="w-4 h-4" />
            </IconButton>
            <Menu
              aria-label={`${row.filename} menu`}
              items={buildMenuItems(row)}
              onAction={(id) => void runActionForItem(id, row)}
              trigger={
                <IconButton
                  aria-label={`More actions for ${row.filename}`}
                  tooltip={t("downloads.menu.moreActions")}
                  className={compactBtn}
                >
                  <IconMoreHoriz className="w-4 h-4" />
                </IconButton>
              }
            />
          </div>
        );
      },
    };

    if (variant === "active") {
      return [
        fileCol,
        {
          id: "progress",
          label: t("downloads.columns.progressAndSegments"),
          allowsSorting: true,
          width: 210,
          minWidth: 160,
          render: (row) => {
            const pct = computeProgressPercent(row);
            const totalLabel = row.totalBytes
              ? formatBytes(row.totalBytes, locale)
              : t("downloads.row.unknownSize");
            const doneLabel = formatBytes(row.downloadedBytes, locale);
            const threadText =
              row.maxConnections === 1
                ? t("downloads.row.threadSingle", { count: row.maxConnections })
                : t("downloads.row.threads", { count: row.maxConnections });

            return (
              <div className="flex flex-col gap-1 w-full min-w-0 overflow-hidden">
                <ProgressBar
                  value={pct}
                  aria-label={`${row.filename} ${Math.round(pct)}%`}
                  tone={row.status === "verifying" ? "success" : "primary"}
                  isIndeterminate={row.status === "probing"}
                />
                <span className="font-mono text-mono-sm text-dd-text-muted tabular-nums truncate">
                  {Math.round(pct)}% · {doneLabel} / {totalLabel} · {threadText}
                </span>
              </div>
            );
          },
        },
        {
          id: "speed",
          label: t("downloads.columns.speedAndEta"),
          allowsSorting: true,
          width: 126,
          minWidth: 110,
          render: (row) => {
            const eta = computeEtaSeconds(
              row.downloadedBytes,
              row.totalBytes,
              row.speedBytesPerSec,
            );
            return (
              <div className="flex flex-col tabular-nums">
                <span className="font-mono text-mono-sm text-dd-text font-medium">
                  {formatSpeed(row.speedBytesPerSec, locale)}
                </span>
                <span className="font-body text-body-sm text-dd-text-muted">
                  {eta !== null
                    ? t("downloads.row.etaLeft", {
                        eta: formatEtaDuration(eta),
                      })
                    : t(`downloads.status.${row.status}`)}
                </span>
              </div>
            );
          },
        },
        {
          id: "size",
          label: t("downloads.columns.size"),
          allowsSorting: true,
          align: "right",
          width: 96,
          minWidth: 80,
          render: (row) => (
            <span className="font-mono text-mono-sm text-dd-text tabular-nums">
              {formatDownloadSizeSummary(
                row,
                locale,
                t("downloads.row.unknownSize"),
              )}
            </span>
          ),
        },
        {
          id: "source",
          label: t("downloads.columns.source"),
          width: 140,
          minWidth: 110,
          render: (row) => (
            <span className="font-mono text-mono-sm text-dd-text-muted truncate block">
              {extractHost(row.finalUrl ?? row.url)}
            </span>
          ),
        },
        actionsCol,
      ];
    }

    if (variant === "paused") {
      return [
        fileCol,
        {
          id: "progress",
          label: t("downloads.columns.savedProgress"),
          allowsSorting: true,
          width: 180,
          minWidth: 140,
          render: (row) => {
            const pct = computeProgressPercent(row);
            const totalLabel = row.totalBytes
              ? formatBytes(row.totalBytes, locale)
              : t("downloads.row.unknownSize");
            return (
              <div className="flex flex-col gap-1 w-full min-w-0">
                <ProgressBar
                  value={pct}
                  aria-label={`${row.filename} ${Math.round(pct)}%`}
                  tone="muted"
                />
                <span className="font-mono text-mono-sm text-dd-text-muted tabular-nums truncate">
                  {Math.round(pct)}% ·{" "}
                  {formatBytes(row.downloadedBytes, locale)} / {totalLabel}
                </span>
              </div>
            );
          },
        },
        {
          id: "size",
          label: t("downloads.columns.size"),
          allowsSorting: true,
          align: "right",
          width: 96,
          minWidth: 80,
          render: (row) => (
            <span className="font-mono text-mono-sm text-dd-text tabular-nums">
              {formatDownloadSizeSummary(
                row,
                locale,
                t("downloads.row.unknownSize"),
              )}
            </span>
          ),
        },
        {
          id: "source",
          label: t("downloads.columns.source"),
          width: 140,
          minWidth: 100,
          render: (row) => (
            <span className="font-mono text-mono-sm text-dd-text-muted truncate block">
              {extractHost(row.finalUrl ?? row.url)}
            </span>
          ),
        },
        {
          id: "added",
          label: t("downloads.columns.pausedAt"),
          allowsSorting: true,
          width: 172,
          minWidth: 156,
          render: (row) => (
            <span className="font-body text-body-sm text-dd-text-muted tabular-nums whitespace-nowrap">
              {formatDateTime(row.updatedAt, locale)}
            </span>
          ),
        },
        actionsCol,
      ];
    }

    if (variant === "completed") {
      return [
        fileCol,
        {
          id: "fileType",
          label: t("downloads.columns.fileType"),
          width: 220,
          minWidth: 190,
          render: (row) => {
            const typeLabel = resolveFileTypeMeta(
              row.filename,
              row.mimeType,
              row.category,
            ).typeLabel;
            return (
              <Badge variant="neutral" className="max-w-full whitespace-nowrap">
                <span className="truncate" title={typeLabel}>
                  {typeLabel}
                </span>
              </Badge>
            );
          },
        },
        {
          id: "size",
          label: t("downloads.columns.size"),
          allowsSorting: true,
          align: "right",
          width: 96,
          minWidth: 80,
          render: (row) => (
            <span className="font-mono text-mono-sm text-dd-text tabular-nums">
              {formatDownloadSizeSummary(
                row,
                locale,
                t("downloads.row.unknownSize"),
              )}
            </span>
          ),
        },
        {
          id: "integrity",
          label: t("downloads.columns.integrity"),
          width: 120,
          minWidth: 100,
          render: (row) => {
            const display = mapIntegrityDisplay(row.integrityStatus);
            return (
              <Badge variant={display.tone}>
                {t(`downloads.integrity.${display.key}`)}
              </Badge>
            );
          },
        },
        {
          id: "completed",
          label: t("downloads.columns.completedAt"),
          allowsSorting: true,
          width: 176,
          minWidth: 160,
          render: (row) => {
            const durationText = formatTransferDuration(row, locale);
            return (
              <div className="flex flex-col tabular-nums">
                <span className="font-body text-body-sm text-dd-text whitespace-nowrap">
                  {formatDateTime(row.completedAt ?? row.updatedAt, locale)}
                </span>
                {durationText ? (
                  <span className="font-mono text-mono-xs text-dd-text-muted">
                    {t("downloads.row.downloadTime", {
                      duration: durationText,
                    })}
                  </span>
                ) : null}
              </div>
            );
          },
        },
        actionsCol,
      ];
    }

    if (variant === "scheduled") {
      return [
        fileCol,
        {
          id: "scheduled",
          label: t("downloads.columns.scheduledTime"),
          allowsSorting: true,
          width: 150,
          minWidth: 120,
          render: (row) => (
            <span className="font-body text-body-sm text-dd-text tabular-nums">
              {row.scheduledFor
                ? formatDateTime(row.scheduledFor, locale)
                : t("pages.scheduled.windowTitle")}
            </span>
          ),
        },
        {
          id: "size",
          label: t("downloads.columns.size"),
          allowsSorting: true,
          align: "right",
          width: 96,
          minWidth: 80,
          render: (row) => (
            <span className="font-mono text-mono-sm text-dd-text tabular-nums">
              {formatDownloadSizeSummary(
                row,
                locale,
                t("downloads.row.unknownSize"),
              )}
            </span>
          ),
        },
        {
          id: "priority",
          label: t("downloads.columns.priority"),
          allowsSorting: true,
          width: 100,
          minWidth: 84,
          render: (row) => {
            const pKey =
              row.priority > 0 ? "high" : row.priority < 0 ? "low" : "normal";
            return (
              <Badge variant={row.priority > 0 ? "warning" : "neutral"}>
                {t(`downloads.priorityLabels.${pKey}`)}
              </Badge>
            );
          },
        },
        {
          id: "source",
          label: t("downloads.columns.source"),
          width: 140,
          minWidth: 100,
          render: (row) => (
            <span className="font-mono text-mono-sm text-dd-text-muted truncate block">
              {extractHost(row.finalUrl ?? row.url)}
            </span>
          ),
        },
        actionsCol,
      ];
    }

    // All Downloads + Category view
    return [
      fileCol,
      ...(variant === "all"
        ? [
            {
              id: "category",
              label: t("downloads.columns.category"),
              width: 118,
              minWidth: 108,
              render: (row: DownloadItem_Serialize) => {
                const tone = CATEGORY_TONES[row.category];
                return (
                  <Badge
                    className={`border-0 whitespace-nowrap ${tone.bg} ${tone.fg}`}
                  >
                    {t(`sidebar.${row.category}`)}
                  </Badge>
                );
              },
            },
          ]
        : []),
      {
        id: "fileType",
        label: t("downloads.columns.fileType"),
        width: 220,
        minWidth: 185,
        render: (row: DownloadItem_Serialize) => {
          const typeLabel = resolveFileTypeMeta(
            row.filename,
            row.mimeType,
            row.category,
          ).typeLabel;
          return (
            <span
              className="font-mono text-mono-xs text-dd-text-secondary truncate block w-full"
              title={typeLabel}
            >
              {typeLabel}
            </span>
          );
        },
      },
      {
        id: "progress",
        label: t("downloads.columns.statusAndProgress"),
        allowsSorting: true,
        width: 146,
        minWidth: 132,
        render: (row) => {
          const pct = computeProgressPercent(row);
          const durationText = formatTransferDuration(row, locale);
          const statusTone =
            row.status === "completed"
              ? "success"
              : row.status === "failed"
                ? "error"
                : row.status === "paused" || row.status === "scheduled"
                  ? "warning"
                  : row.status === "downloading"
                    ? "accent"
                    : "neutral";

          return (
            <div className="flex flex-col gap-1 w-full min-w-0">
              <div className="flex items-center justify-between gap-1.5 min-w-0">
                <Badge variant={statusTone}>
                  {t(`downloads.status.${row.status}`)}
                </Badge>
                <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums whitespace-nowrap shrink-0">
                  {row.status === "completed" && durationText
                    ? durationText
                    : `${Math.round(pct)}%`}
                </span>
              </div>
              <ProgressBar
                value={pct}
                aria-label={`${row.filename} ${Math.round(pct)}%`}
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
            </div>
          );
        },
      },
      {
        id: "size",
        label: t("downloads.columns.size"),
        allowsSorting: true,
        align: "right",
        width: 92,
        minWidth: 80,
        render: (row) => (
          <span className="font-mono text-mono-sm text-dd-text tabular-nums whitespace-nowrap">
            {formatDownloadSizeSummary(
              row,
              locale,
              t("downloads.row.unknownSize"),
            )}
          </span>
        ),
      },
      {
        id: "added",
        label: t("downloads.columns.dateAdded"),
        allowsSorting: true,
        width: 128,
        minWidth: 108,
        render: (row) => (
          <span className="font-body text-body-sm text-dd-text-muted tabular-nums block truncate">
            {formatDateTime(row.createdAt, locale)}
          </span>
        ),
      },
      actionsCol,
    ];
  }, [
    buildMenuItems,
    locale,
    navigate,
    runActionForItem,
    t,
    torrentStats,
    variant,
  ]);

  const contextItems = useMemo(
    () => (contextState.row ? buildMenuItems(contextState.row) : []),
    [buildMenuItems, contextState.row],
  );

  const canBulkPause = selectedRows.some((r) =>
    isActiveTransferStatus(r.status),
  );
  const canBulkResume = selectedRows.some(
    (r) =>
      r.status === "paused" ||
      r.status === "failed" ||
      r.status === "scheduled",
  );

  const tableContainerRef = useRef<HTMLDivElement | null>(null);
  const pageSize = useViewportPageSize({
    containerRef: tableContainerRef,
    rowHeight: 60,
    headerHeight: 42,
    bottomReserve: 74,
    minRows: 3,
    maxRows: 30,
    fallbackRows: 12,
    recomputeKey: variant,
  });
  const [currentPage, setCurrentPage] = useState(1);

  const totalPages = Math.max(1, Math.ceil(rows.length / pageSize));
  const safePage = Math.min(currentPage, totalPages);
  const pagedRows = useMemo(() => {
    if (rows.length <= pageSize) return rows;
    const start = (safePage - 1) * pageSize;
    return rows.slice(start, start + pageSize);
  }, [pageSize, rows, safePage]);

  useEffect(() => {
    setCurrentPage(1);
  }, [variant]);

  useEffect(() => {
    if (currentPage > totalPages) {
      setCurrentPage(totalPages);
    }
  }, [currentPage, totalPages]);

  const shouldVirtualize = Boolean(settings.virtualizedDownloadsList);
  const pageStart = rows.length === 0 ? 0 : (safePage - 1) * pageSize + 1;
  const pageEnd = Math.min(safePage * pageSize, rows.length);

  return (
    <div
      ref={tableContainerRef}
      className="flex flex-col gap-gutter-md min-h-0 min-w-0 w-full"
    >
      {selectedIds.length > 0 ? (
        <section
          aria-label="Bulk selection actions"
          className="flex flex-wrap items-center justify-between gap-gutter-md px-gutter-lg py-gutter-sm rounded-lg bg-dd-surface border border-dd-border"
        >
          <span className="font-label text-label-md text-dd-text tabular-nums">
            {t("downloads.bulk.selectedCount", {
              count: formatNumber(selectedIds.length, locale),
            })}
          </span>
          <div className="flex items-center gap-gutter-sm">
            {canBulkPause ? (
              <Button
                variant="secondary"
                onPress={() =>
                  void pauseDownloads(selectedIds).then(() => {
                    addToast({
                      title: t("downloads.toasts.paused"),
                      tone: "info",
                    });
                  })
                }
              >
                <IconPauseCircleOutline className="w-4 h-4" />
                <span>{t("downloads.bulk.pause")}</span>
              </Button>
            ) : null}
            {canBulkResume ? (
              <Button
                variant="secondary"
                onPress={() =>
                  void resumeDownloads(selectedIds).then(() => {
                    addToast({
                      title: t("downloads.toasts.resumed"),
                      tone: "info",
                    });
                  })
                }
              >
                <IconPlayArrow className="w-4 h-4" />
                <span>{t("downloads.bulk.resume")}</span>
              </Button>
            ) : null}
            <Button
              variant="danger"
              onPress={() => setDeleteTargetIds(selectedIds)}
            >
              <IconDeleteOutline className="w-4 h-4" />
              <span>{t("downloads.bulk.delete")}</span>
            </Button>
            <Button variant="ghost" onPress={() => setSelectedKeys(new Set())}>
              <span>{t("downloads.bulk.clearSelection")}</span>
            </Button>
          </div>
        </section>
      ) : null}

      <DataTable
        key={variant}
        aria-label={t("downloads.tableLabel")}
        columns={columns}
        rows={shouldVirtualize ? rows : pagedRows}
        selectionMode="multiple"
        selectionBehavior="replace"
        selectedKeys={selectedKeys}
        onSelectionChange={setSelectedKeys}
        sortDescriptor={sortDescriptor}
        onSortChange={onSortChange}
        onRowAction={(key: Key) => {
          const id = String(key);
          if (rowMap.has(id)) {
            navigate(`/downloads/${id}`);
          }
        }}
        onRowContextMenu={(row, point) => {
          setContextState({ open: true, point, row });
        }}
        virtualized={shouldVirtualize}
        rowHeight={60}
        maxHeight={shouldVirtualize ? "calc(100vh - 260px)" : "none"}
        emptyState={emptyState}
      />

      {!shouldVirtualize ? (
        <PaginationBar
          currentPage={safePage}
          totalItems={rows.length}
          pageSize={pageSize}
          onPageChange={setCurrentPage}
          rangeLabel={t("pages.details.pageRange", {
            start: formatNumber(pageStart, locale),
            end: formatNumber(pageEnd, locale),
            total: formatNumber(rows.length, locale),
          })}
          prevLabel={t("pages.details.prevPage")}
          nextLabel={t("pages.details.nextPage")}
        />
      ) : null}

      <ControlledContextMenu
        isOpen={contextState.open}
        onOpenChange={(open) => setContextState((prev) => ({ ...prev, open }))}
        point={contextState.point}
        items={contextItems}
        onAction={(actionId) => {
          if (contextState.row) {
            void runActionForItem(actionId, contextState.row, selectedIds);
          }
        }}
      />

      <DeleteDownloadsDialog
        isOpen={deleteTargetIds !== null}
        count={deleteTargetIds?.length ?? 0}
        busy={deleteBusy}
        onOpenChange={(open) => {
          if (!open) setDeleteTargetIds(null);
        }}
        onConfirmRemoveList={() => {
          void handleConfirmDelete(false);
        }}
        onConfirmMoveToRecycleBin={() => {
          void handleConfirmDelete(true);
        }}
      />

      {verifyTarget ? (
        <VerifyChecksumDialog
          isOpen
          filename={verifyTarget.filename}
          initialExpectedHash={verifyTarget.expectedSha256}
          onOpenChange={(open) => {
            if (!open) setVerifyTarget(null);
          }}
          onRunVerify={async (
            algorithm: ChecksumAlgorithm,
            expected: string | null,
          ) => {
            const report = await verifyChecksum(
              verifyTarget.id,
              algorithm,
              expected,
            );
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
            return report;
          }}
        />
      ) : null}

      {refreshUrlTarget ? (
        <RefreshUrlDialog
          isOpen
          filename={refreshUrlTarget.filename}
          currentUrl={refreshUrlTarget.url}
          onOpenChange={(open) => {
            if (!open) setRefreshUrlTarget(null);
          }}
          onConfirm={async (newUrl) => {
            await refreshDownloadUrl(refreshUrlTarget.id, newUrl, true);
            addToast({
              title: t("downloads.toasts.urlRefreshed"),
              tone: "success",
            });
          }}
        />
      ) : null}

      {mediaToolTarget ? (
        <MediaToolDialog
          isOpen
          mode={mediaToolTarget.mode}
          filename={mediaToolTarget.item.filename}
          savePath={mediaToolTarget.item.savePath}
          locale={locale}
          onOpenChange={(open) => {
            if (!open) setMediaToolTarget(null);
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
