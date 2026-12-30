import { emit, listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  Category,
  DetectedDownloadPayload_Serialize,
  DownloadItem_Serialize,
  EnqueueDownloadInput_Deserialize,
  MiniWindowState_Serialize,
  SegmentItem_Serialize,
} from "../../lib/bindings";
import { resolveFileTypeMeta } from "../../lib/fileExtensions";
import { formatBytes, formatSpeed } from "../../lib/format";
import {
  ipcGetDownloadDetail,
  ipcGetMiniWindowState,
  ipcResizeMiniWindowHeight,
  isTauriRuntime,
} from "../../lib/ipc";
import { minimizeMiniWindow } from "../../lib/tauri";
import { useAppStore } from "../../stores/appStore";
import {
  applyAccentColor,
  applyThemePreference,
  readStoredAccent,
  readStoredThemePreference,
} from "../../app/theme";
import {
  addToast,
  Badge,
  Button,
  Checkbox,
  DropDockMark,
  EmptyState,
  IconCheckCircleOutline,
  IconClose,
  IconDownload,
  IconFolder,
  IconFolderOpenOutline,
  IconKeyboardReturn,
  IconPauseOutline,
  IconPlayArrow,
  IconRemove,
  IconScheduleOutline,
  IconSpeedOutline,
  Popover,
  PopoverTrigger,
  ProgressBar,
  SegmentBar,
  type SegmentSlice,
  Select,
  type SelectOption,
  TextField,
  Tooltip,
} from "../../ui";
import {
  categorySubfolderClient,
  extractExtensionFromFilename,
  inferCategoryFromFilenameClient,
  inferFilenameFromUrlClient,
} from "../add-url/urlUtils";
import { CategoryIcon } from "../downloads/CategoryIcon";
import {
  computeEtaSeconds,
  computeProgressPercent,
  extractHost,
  formatEtaDuration,
  formatTransferDuration,
} from "../downloads/downloadFormatters";

export function MiniWindowPage() {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;

  const activeLibraryId = useAppStore((s) => s.activeLibraryId);
  const libraries = useAppStore((s) => s.libraries);
  const settings = useAppStore((s) => s.settings);
  const downloads = useAppStore((s) => s.downloads);
  const getPendingDetectedDownload = useAppStore(
    (s) => s.getPendingDetectedDownload,
  );
  const acceptDetectedDownload = useAppStore((s) => s.acceptDetectedDownload);
  const dismissMiniWindow = useAppStore((s) => s.dismissMiniWindow);
  const pickFolder = useAppStore((s) => s.pickFolder);
  const pauseDownload = useAppStore((s) => s.pauseDownload);
  const resumeDownload = useAppStore((s) => s.resumeDownload);
  const scheduleDownload = useAppStore((s) => s.scheduleDownload);
  const removeDownloads = useAppStore((s) => s.removeDownloads);
  const setDownloadSpeedLimit = useAppStore((s) => s.setDownloadSpeedLimit);
  const downloadSpeedLimits = useAppStore((s) => s.downloadSpeedLimits);
  const openDownloadFile = useAppStore((s) => s.openDownloadFile);
  const openDownloadFolder = useAppStore((s) => s.openDownloadFolder);
  const openDownloadInMain = useAppStore((s) => s.openDownloadInMain);
  const updateDownloadDestination = useAppStore(
    (s) => s.updateDownloadDestination,
  );

  const [miniState, setMiniState] = useState<MiniWindowState_Serialize | null>(
    null,
  );
  const [fallbackSegments, setFallbackSegments] = useState<
    SegmentItem_Serialize[]
  >([]);
  const [payload, setPayload] =
    useState<DetectedDownloadPayload_Serialize | null>(null);
  const [category, setCategory] = useState<Category>("others");
  const [saveDir, setSaveDir] = useState("");
  const [editingPathInline, setEditingPathInline] = useState(false);
  const [rememberExtension, setRememberExtension] = useState(false);
  const [mediaQuality, setMediaQuality] = useState<string>("best");
  const [submitting, setSubmitting] = useState(false);
  const [windowPhase, setWindowPhase] = useState<"open" | "closing">("open");

  const shellRef = useRef<HTMLDivElement | null>(null);
  const headerRef = useRef<HTMLElement | null>(null);
  const stageRef = useRef<HTMLDivElement | null>(null);
  const lastResizedHeightRef = useRef<number>(0);
  const heightRetryRef = useRef<{ height: number; count: number }>({
    height: 0,
    count: 0,
  });
  const syncHeightTriggerRef = useRef<((forceCheck?: boolean) => void) | null>(
    null,
  );
  const customDirEditedRef = useRef(false);
  const progressCustomDirRef = useRef<Record<string, boolean>>({});
  const lastDetectedAtRef = useRef<number | null>(null);
  const closingRef = useRef(false);

  const activeLibrary = useMemo(
    () => libraries.find((l) => l.id === activeLibraryId) ?? libraries[0],
    [activeLibraryId, libraries],
  );

  const replayOpenTransition = useCallback(() => {
    closingRef.current = false;
    setWindowPhase("open");
    lastResizedHeightRef.current = 0;
    heightRetryRef.current = { height: 0, count: 0 };
    if (document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }
    const el = shellRef.current;
    if (el) {
      el.classList.remove("dd-mini-shell--animate-enter");
      void el.offsetWidth;
      el.classList.add("dd-mini-shell--animate-enter");
    }
    window.requestAnimationFrame(() => {
      syncHeightTriggerRef.current?.(true);
    });
    window.setTimeout(() => {
      syncHeightTriggerRef.current?.(false);
    }, 200);
  }, []);

  // Notify native backend after first paint so the initial mini window opens flash-free
  useEffect(() => {
    if (!isTauriRuntime()) return;
    const rafId = window.requestAnimationFrame(() => {
      void emit("dropdock://mini-ready").catch(() => {});
    });
    return () => {
      window.cancelAnimationFrame(rafId);
    };
  }, []);

  // Apply payload update cleanly while respecting manual user folder edits
  useEffect(() => {
    let active = true;

    const applyDetected = (next: DetectedDownloadPayload_Serialize | null) => {
      if (!active || !next) return;
      const isNewDetection = lastDetectedAtRef.current !== next.detectedAt;
      if (isNewDetection) {
        lastDetectedAtRef.current = next.detectedAt;
        customDirEditedRef.current = false;
        setEditingPathInline(false);
        setSubmitting(false);
      }
      setPayload(next);
      setCategory(next.category);
      if (!customDirEditedRef.current) {
        setSaveDir(next.saveDir);
      }
      if (next.matchedRuleId && !next.matchedRuleId.startsWith("builtin-")) {
        setRememberExtension(true);
      } else if (isNewDetection) {
        setRememberExtension(false);
      }
    };

    const applyMiniState = (next: MiniWindowState_Serialize | null) => {
      if (!active || !next) return;
      if (closingRef.current) {
        closingRef.current = false;
        setWindowPhase("open");
      }
      setMiniState(next);
      if (next.mode === "detected" && next.detected) {
        applyDetected(next.detected);
      } else {
        setPayload(null);
      }
    };

    void ipcGetMiniWindowState().then((state) => {
      if (state) {
        applyMiniState(state);
        return;
      }
      void getPendingDetectedDownload().then((pending) => {
        if (pending) {
          applyMiniState({
            mode: "detected",
            detected: pending,
            downloadId: null,
            download: null,
            segments: [],
          });
          return;
        }
        if (typeof window !== "undefined") {
          const hashPart = window.location.hash.split("?")[1] ?? "";
          const params = new URLSearchParams(
            hashPart || window.location.search,
          );
          const queryMode = params.get("mode");
          const queryDownloadId = params.get("downloadId");
          if (
            (queryMode === "progress" || queryMode === "completed") &&
            queryDownloadId
          ) {
            const found =
              useAppStore
                .getState()
                .downloads.find((d) => d.id === queryDownloadId) ?? null;
            if (found) {
              applyMiniState({
                mode:
                  queryMode === "completed" || found.status === "completed"
                    ? "completed"
                    : "progress",
                detected: null,
                downloadId: found.id,
                download: found,
                segments: [],
              });
              return;
            }
          }
          const queryUrl = params.get("url");
          if (queryUrl) {
            const fname = inferFilenameFromUrlClient(queryUrl);
            const inferredCat = inferCategoryFromFilenameClient(fname);
            const root = activeLibrary?.rootDir || "";
            const sep = root.includes("/") ? "/" : "\\";
            const detected: DetectedDownloadPayload_Serialize = {
              url: queryUrl,
              filename: fname,
              totalBytes: null,
              resumable: true,
              contentType: null,
              etag: null,
              headerSha256: null,
              category: inferredCat,
              saveDir: root
                ? `${root}${sep}${categorySubfolderClient(inferredCat)}`
                : categorySubfolderClient(inferredCat),
              matchedRuleId: null,
              matchedRuleName: null,
              probing: false,
              source: "manual",
              detectedAt: Date.now(),
              isVideoPage: false,
              qualityOptions: [],
            };
            applyMiniState({
              mode: "detected",
              detected,
              downloadId: null,
              download: null,
              segments: [],
            });
          }
        }
      });
    });

    let unlistenMini: (() => void) | undefined;
    let unlistenDetected: (() => void) | undefined;
    let unlistenLifecycle: (() => void) | undefined;
    if (isTauriRuntime()) {
      void listen<MiniWindowState_Serialize>(
        "dropdock://mini-state",
        (event) => {
          applyMiniState(event.payload);
        },
      ).then((fn) => {
        if (active) unlistenMini = fn;
        else fn();
      });
      void listen<DetectedDownloadPayload_Serialize>(
        "dropdock://detected-download",
        (event) => {
          applyMiniState({
            mode: "detected",
            detected: event.payload,
            downloadId: null,
            download: null,
            segments: [],
          });
        },
      ).then((fn) => {
        if (active) unlistenDetected = fn;
        else fn();
      });
      void listen<string>("dropdock://mini-lifecycle", (event) => {
        if (!active) return;
        if (event.payload === "opening") {
          replayOpenTransition();
        } else if (event.payload === "closing") {
          closingRef.current = true;
          setWindowPhase("closing");
        }
      }).then((fn) => {
        if (active) unlistenLifecycle = fn;
        else fn();
      });
    }

    return () => {
      active = false;
      unlistenMini?.();
      unlistenDetected?.();
      unlistenLifecycle?.();
    };
  }, [
    activeLibrary?.rootDir,
    getPendingDetectedDownload,
    replayOpenTransition,
  ]);

  // Recover immediately if WebView visibility/focus returns while a stale closing state was active
  useEffect(() => {
    const ensureVisibleState = () => {
      if (document.hidden) return;
      applyAccentColor(readStoredAccent());
      applyThemePreference(readStoredThemePreference());
      heightRetryRef.current = { height: 0, count: 0 };
      if (closingRef.current) {
        closingRef.current = false;
        setWindowPhase("open");
      }
      window.requestAnimationFrame(() => {
        syncHeightTriggerRef.current?.(false);
      });
      if (isTauriRuntime()) {
        void ipcGetMiniWindowState().then((fresh) => {
          if (!fresh) return;
          setMiniState(fresh);
          if (fresh.mode === "detected" && fresh.detected) {
            setPayload(fresh.detected);
            setCategory(fresh.detected.category);
            if (!customDirEditedRef.current) {
              setSaveDir(fresh.detected.saveDir);
            }
          } else {
            setPayload(null);
          }
        });
      }
    };

    document.addEventListener("visibilitychange", ensureVisibleState);
    window.addEventListener("focus", ensureVisibleState);
    return () => {
      document.removeEventListener("visibilitychange", ensureVisibleState);
      window.removeEventListener("focus", ensureVisibleState);
    };
  }, []);

  const trackedDownload: DownloadItem_Serialize | null = useMemo(() => {
    if (!miniState || miniState.mode === "detected") return null;
    if (miniState.downloadId) {
      const live = downloads.find((d) => d.id === miniState.downloadId);
      if (live) return live;
    }
    return miniState.download;
  }, [downloads, miniState]);

  const trackedId = trackedDownload?.id ?? miniState?.downloadId ?? null;
  const pushedSegments = miniState?.segments ?? [];

  useEffect(() => {
    if (!trackedId || pushedSegments.length > 0) {
      setFallbackSegments([]);
      return;
    }
    let cancelled = false;
    void ipcGetDownloadDetail(trackedId).then((detail) => {
      if (!cancelled && detail?.segments) {
        setFallbackSegments(detail.segments);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [trackedId, pushedSegments.length]);

  const trackedSegments =
    pushedSegments.length > 0 ? pushedSegments : fallbackSegments;

  const effectiveMode = useMemo(() => {
    if (!miniState) return null;
    if (
      miniState.mode === "progress" &&
      trackedDownload?.status === "completed"
    ) {
      return "completed";
    }
    return miniState.mode;
  }, [miniState, trackedDownload?.status]);

  // Periodically sync Mini Window state in Tauri runtime so live segments stay visible immediately
  useEffect(() => {
    if (
      !isTauriRuntime() ||
      effectiveMode !== "progress" ||
      !trackedId ||
      trackedDownload?.status !== "downloading"
    ) {
      return;
    }
    let disposed = false;
    const timer = window.setInterval(() => {
      void ipcGetMiniWindowState().then((fresh) => {
        if (!disposed && fresh) {
          setMiniState(fresh);
        }
      });
    }, 650);
    return () => {
      disposed = true;
      window.clearInterval(timer);
    };
  }, [effectiveMode, trackedId, trackedDownload?.status]);

  const categoryOptions: SelectOption<Category>[] = useMemo(
    () => [
      { id: "documents", label: t("sidebar.documents") },
      { id: "media", label: t("sidebar.media") },
      { id: "applications", label: t("sidebar.applications") },
      { id: "compressed", label: t("sidebar.compressed") },
      { id: "others", label: t("sidebar.others") },
    ],
    [t],
  );

  const handleCategoryChange = (nextCategory: Category) => {
    setCategory(nextCategory);
    if (!customDirEditedRef.current) {
      const root =
        activeLibrary?.rootDir ||
        (payload?.saveDir ? extractParentDir(payload.saveDir) : "") ||
        "";
      if (!root) return;
      const sep = root.includes("/") ? "/" : "\\";
      setSaveDir(`${root}${sep}${categorySubfolderClient(nextCategory)}`);
    }
  };

  const handleBrowseFolder = async () => {
    if (!isTauriRuntime()) {
      setEditingPathInline((prev) => !prev);
      return;
    }
    try {
      const chosen = await pickFolder(saveDir || null);
      if (chosen) {
        setSaveDir(chosen);
        customDirEditedRef.current = true;
      }
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    }
  };

  const handleAccept = async (later: boolean) => {
    if (!payload) return;
    setSubmitting(true);
    try {
      const targetDir =
        saveDir.trim() || payload.saveDir || activeLibrary?.rootDir || "";
      const isMp3 = Boolean(payload.isVideoPage && mediaQuality === "mp3");
      const effectiveFilename = isMp3
        ? payload.filename.replace(/\.[^.]+$/, ".mp3")
        : payload.filename;
      const input: EnqueueDownloadInput_Deserialize = {
        libraryId: activeLibraryId,
        url: payload.url,
        filenameOverride: effectiveFilename,
        saveDir: targetDir,
        category,
        applyRouting: false,
        referrer: null,
        userAgent: null,
        basicAuthUsername: null,
        basicAuthPassword: null,
        expectedSha256: payload.headerSha256,
        maxConnections: settings.connectionsPerDownload,
        priority: 0,
        startPaused: false,
        scheduleForNextWindow: later,
        scheduledFor: null,
        mediaQuality: payload.isVideoPage ? mediaQuality : null,
      };
      const created = await acceptDetectedDownload(input, rememberExtension);
      if (later) {
        if (!isTauriRuntime()) {
          setPayload(null);
          setMiniState(null);
        }
      } else if (!isTauriRuntime()) {
        setPayload(null);
        setMiniState({
          mode: "progress",
          detected: null,
          downloadId: created.id,
          download: created,
          segments: [],
        });
      }
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    } finally {
      setSubmitting(false);
    }
  };

  const handleCancel = useCallback(async () => {
    if (closingRef.current) return;
    closingRef.current = true;
    setWindowPhase("closing");
    if (document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }

    if (isTauriRuntime()) {
      await dismissMiniWindow();
      window.setTimeout(() => {
        closingRef.current = false;
        setWindowPhase("open");
      }, 350);
      return;
    }

    const shellEl = shellRef.current;
    if (shellEl && typeof shellEl.getAnimations === "function") {
      await new Promise<void>((resolve) => {
        window.requestAnimationFrame(() => resolve());
      });
      const animations = shellEl.getAnimations();
      if (animations.length > 0) {
        await Promise.race([
          Promise.allSettled(animations.map((anim) => anim.finished)),
          new Promise<void>((resolve) => {
            window.setTimeout(resolve, 180);
          }),
        ]);
      }
    }

    await dismissMiniWindow();
    setPayload(null);
    setMiniState(null);
    closingRef.current = false;
    setWindowPhase("open");
  }, [dismissMiniWindow]);

  const handleOpenCompletedFile = useCallback(
    async (downloadId: string) => {
      if (closingRef.current) return;
      try {
        await openDownloadFile(downloadId);
        await handleCancel();
      } catch (err) {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      }
    },
    [handleCancel, openDownloadFile],
  );

  const handleOpenCompletedFolder = useCallback(
    async (downloadId: string) => {
      if (closingRef.current) return;
      try {
        await openDownloadFolder({ id: downloadId });
        await handleCancel();
      } catch (err) {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      }
    },
    [handleCancel, openDownloadFolder],
  );

  const handleOpenInMain = useCallback(
    async (downloadId: string) => {
      if (closingRef.current) return;
      try {
        await openDownloadInMain(downloadId);
        if (!isTauriRuntime()) {
          await handleCancel();
        } else {
          closingRef.current = true;
          setWindowPhase("closing");
        }
      } catch (err) {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      }
    },
    [handleCancel, openDownloadInMain],
  );

  const handleProgressOpenSaveFolder = useCallback(
    async (downloadId: string) => {
      try {
        await openDownloadFolder({ id: downloadId });
      } catch (err) {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      }
    },
    [openDownloadFolder],
  );

  const handleProgressBrowseFolder = useCallback(
    async (dl: DownloadItem_Serialize) => {
      const currentDir =
        extractParentDir(dl.savePath) || activeLibrary?.rootDir || null;
      try {
        const chosen = await pickFolder(currentDir);
        if (!chosen) return;
        progressCustomDirRef.current[dl.id] = true;
        const updated = await updateDownloadDestination(
          dl.id,
          dl.category,
          chosen,
        );
        setMiniState((prev) =>
          prev && prev.downloadId === dl.id
            ? { ...prev, download: updated }
            : prev,
        );
      } catch (err) {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      }
    },
    [activeLibrary?.rootDir, pickFolder, updateDownloadDestination],
  );

  const handleProgressCategoryChange = useCallback(
    async (dl: DownloadItem_Serialize, nextCat: Category) => {
      const currentDir =
        extractParentDir(dl.savePath) || activeLibrary?.rootDir || "";
      const root = activeLibrary?.rootDir || currentDir;
      const sep = root.includes("/") ? "/" : "\\";
      const nextDir =
        progressCustomDirRef.current[dl.id] || !root
          ? currentDir
          : `${root}${sep}${categorySubfolderClient(nextCat)}`;
      try {
        const updated = await updateDownloadDestination(
          dl.id,
          nextCat,
          nextDir,
        );
        setMiniState((prev) =>
          prev && prev.downloadId === dl.id
            ? { ...prev, download: updated }
            : prev,
        );
      } catch (err) {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      }
    },
    [activeLibrary?.rootDir, updateDownloadDestination],
  );

  const handleProgressSchedule = useCallback(
    async (downloadId: string) => {
      if (closingRef.current) return;
      try {
        await scheduleDownload(downloadId);
        await handleCancel();
      } catch (err) {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      }
    },
    [handleCancel, scheduleDownload],
  );

  const isMp3Selected = Boolean(payload?.isVideoPage && mediaQuality === "mp3");
  const effectiveDetectedFilename = payload
    ? isMp3Selected
      ? payload.filename.replace(/\.[^.]+$/, ".mp3")
      : payload.filename
    : "";
  const effectiveContentType = isMp3Selected
    ? "audio/mpeg"
    : (payload?.contentType ?? null);
  const selectedQualityOption = payload?.qualityOptions?.find(
    (q) => q.id === mediaQuality,
  );
  const effectiveTotalBytes =
    selectedQualityOption?.sizeBytes ?? payload?.totalBytes ?? null;
  const ext = payload
    ? extractExtensionFromFilename(effectiveDetectedFilename)
    : null;
  const categoryName = isMp3Selected
    ? t("categories.audio", { defaultValue: "Audio" })
    : t(`sidebar.${category}`);
  const host = payload ? extractHost(payload.url) : "";
  const sizeText = effectiveTotalBytes
    ? formatBytes(effectiveTotalBytes, locale)
    : t("downloads.row.unknownSize");
  const detectedMeta = payload
    ? resolveFileTypeMeta(
        effectiveDetectedFilename,
        effectiveContentType,
        category,
      )
    : null;
  const detectedCategoryOptions = useMemo(
    () =>
      categoryOptions.map((opt) =>
        isMp3Selected && opt.id === "media"
          ? { ...opt, label: t("categories.audio", { defaultValue: "Audio" }) }
          : opt,
      ),
    [categoryOptions, isMp3Selected, t],
  );
  const qualitySelectOptions = useMemo(() => {
    const probed = payload?.qualityOptions;
    if (probed && probed.length > 0) {
      return probed.map((q) => ({
        id: q.id,
        label: q.sizeBytes
          ? `${q.label} · ${formatBytes(q.sizeBytes, locale)}`
          : q.label,
      }));
    }
    return [
      {
        id: "best",
        label: t("mini.qualityBest", { defaultValue: "Best Video (Auto MP4)" }),
      },
      { id: "1080", label: "1080p Full HD (MP4)" },
      { id: "720", label: "720p HD (MP4)" },
      { id: "480", label: "480p SD (MP4)" },
      { id: "360", label: "360p (MP4)" },
      {
        id: "mp3",
        label: t("mini.qualityMp3", { defaultValue: "Audio Only (MP3)" }),
      },
    ];
  }, [locale, payload?.qualityOptions, t]);

  const handleQualityChange = (nextKey: string) => {
    setMediaQuality(nextKey);
    if (!customDirEditedRef.current && payload) {
      const sep = saveDir.includes("/") ? "/" : "\\";
      if (nextKey === "mp3") {
        setCategory("media");
        if (/[\\/]video$/i.test(saveDir)) {
          setSaveDir(saveDir.replace(/[\\/]video$/i, `${sep}Audio`));
        } else if (!/[\\/]audio$/i.test(saveDir)) {
          setSaveDir(`${saveDir.replace(/[\\/]+$/, "")}${sep}Audio`);
        }
      } else {
        setSaveDir(payload.saveDir);
        setCategory(payload.category);
      }
    }
  };

  useEffect(() => {
    const headerEl = headerRef.current;
    const stageEl = stageRef.current;
    if (!headerEl || !stageEl) return;

    // Reset cache on mode/content transition so a window reset by the OS/backend always re-fits.
    lastResizedHeightRef.current = 0;
    heightRetryRef.current = { height: 0, count: 0 };

    const measureContentHeight = () => {
      // Prefer layout offsetHeight so CSS enter scale transforms never skew the measured height.
      const headerH =
        headerEl.offsetHeight || headerEl.getBoundingClientRect().height;
      const stageH =
        stageEl.offsetHeight || stageEl.getBoundingClientRect().height;
      return Math.ceil(headerH + stageH);
    };

    const syncHeight = (forceCheck = false) => {
      if (closingRef.current) return;
      const h = measureContentHeight();
      if (h < 180) return;

      const viewportMismatch =
        typeof window !== "undefined" &&
        window.innerHeight > 0 &&
        Math.abs(window.innerHeight - h) >= 2;
      const heightChanged = Math.abs(h - lastResizedHeightRef.current) >= 1;

      if (!forceCheck && !heightChanged && !viewportMismatch) {
        return;
      }

      if (forceCheck || heightChanged) {
        heightRetryRef.current = { height: h, count: 1 };
      } else if (viewportMismatch) {
        if (heightRetryRef.current.height !== h) {
          heightRetryRef.current = { height: h, count: 1 };
        } else if (heightRetryRef.current.count >= 8) {
          return;
        } else {
          heightRetryRef.current.count += 1;
        }
      }

      lastResizedHeightRef.current = h;
      void ipcResizeMiniWindowHeight(h);
    };

    syncHeightTriggerRef.current = syncHeight;

    let resizeDebounceTimer: number | undefined;
    const rafId = requestAnimationFrame(() => syncHeight(false));
    const settleTimerEarly = window.setTimeout(() => syncHeight(false), 60);
    const settleTimerMid = window.setTimeout(() => syncHeight(false), 210);
    const settleTimerLate = window.setTimeout(() => syncHeight(false), 420);
    const onResize = () => {
      window.clearTimeout(resizeDebounceTimer);
      resizeDebounceTimer = window.setTimeout(() => syncHeight(false), 50);
    };
    const onFocus = () => {
      heightRetryRef.current = { height: 0, count: 0 };
      syncHeight(true);
    };
    window.addEventListener("resize", onResize);
    window.addEventListener("focus", onFocus);

    let ro: ResizeObserver | undefined;
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(() => syncHeight(false));
      ro.observe(stageEl);
      if (stageEl.firstElementChild) {
        ro.observe(stageEl.firstElementChild);
      }
    }

    return () => {
      syncHeightTriggerRef.current = null;
      cancelAnimationFrame(rafId);
      window.clearTimeout(settleTimerEarly);
      window.clearTimeout(settleTimerMid);
      window.clearTimeout(settleTimerLate);
      window.clearTimeout(resizeDebounceTimer);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("focus", onFocus);
      ro?.disconnect();
    };
  }, [
    effectiveMode,
    payload?.url,
    payload?.isVideoPage,
    trackedDownload?.id,
    trackedDownload?.filename,
    trackedDownload?.savePath,
    trackedDownload?.completedAt,
    trackedDownload?.integrityStatus,
    trackedSegments.length,
    trackedDownload?.status,
    trackedDownload?.errorMessage,
  ]);

  const headerTitle =
    effectiveMode === "completed"
      ? t("pages.mini.completedTitle")
      : effectiveMode === "progress"
        ? t("pages.mini.downloadingTitle")
        : t("pages.mini.title");

  return (
    <div
      ref={shellRef}
      data-testid="mini-window-shell"
      data-mini-phase={windowPhase}
      className={`dd-mini-shell ${windowPhase === "open" ? "dd-mini-shell--animate-enter" : ""} h-screen w-screen bg-dd-surface text-dd-text flex flex-col overflow-hidden`}
    >
      <header
        ref={headerRef}
        data-tauri-drag-region
        className="h-9 pl-gutter-lg pr-0 bg-dd-surface-low border-b border-dd-border flex items-center justify-between shrink-0"
      >
        <div
          data-tauri-drag-region
          data-testid="mini-header-brand"
          className="flex-1 min-w-0 h-full flex items-center gap-gutter-sm pointer-events-none select-none"
        >
          <DropDockMark className="w-4 h-4 shrink-0" />
          <span className="font-title text-title-sm text-dd-text truncate">
            {headerTitle}
          </span>
        </div>

        <div className="flex items-stretch h-full">
          <Tooltip content={t("app.minimize")} placement="bottom">
            <Button
              variant="caption"
              aria-label={t("app.minimize")}
              onPress={() => void minimizeMiniWindow()}
              className="w-9"
            >
              <IconRemove className="w-4 h-4" />
            </Button>
          </Tooltip>
          <Tooltip content={t("app.close")} placement="bottom">
            <Button
              variant="captionClose"
              aria-label={t("app.close")}
              onPress={() => void handleCancel()}
              className="w-9"
            >
              <IconClose className="w-4 h-4" />
            </Button>
          </Tooltip>
        </div>
      </header>

      <div
        ref={stageRef}
        key={effectiveMode ?? (payload ? "detected" : "empty")}
        className="dd-mini-stage shrink-0 flex flex-col"
      >
        {effectiveMode === "progress" && trackedDownload ? (
          <MiniProgressView
            download={trackedDownload}
            segments={trackedSegments}
            locale={locale}
            categoryOptions={categoryOptions}
            speedLimitKbps={downloadSpeedLimits[trackedDownload.id] ?? null}
            onSetSpeedLimit={(kbps) =>
              void setDownloadSpeedLimit(trackedDownload.id, kbps)
            }
            onOpenSaveFolder={() =>
              void handleProgressOpenSaveFolder(trackedDownload.id)
            }
            onBrowseFolder={() =>
              void handleProgressBrowseFolder(trackedDownload)
            }
            onChangeCategory={(nextCat) =>
              void handleProgressCategoryChange(trackedDownload, nextCat)
            }
            onOpenMain={() => void handleOpenInMain(trackedDownload.id)}
            onPause={() => void pauseDownload(trackedDownload.id)}
            onResume={() => void resumeDownload(trackedDownload.id)}
            onSchedule={() => void handleProgressSchedule(trackedDownload.id)}
            onCancelTransfer={() => {
              void removeDownloads([trackedDownload.id], false, false).then(
                () => handleCancel(),
              );
            }}
          />
        ) : effectiveMode === "completed" && trackedDownload ? (
          <MiniCompletedView
            download={trackedDownload}
            locale={locale}
            isClosing={windowPhase === "closing"}
            onOpenMain={() => void handleOpenInMain(trackedDownload.id)}
            onOpenFile={() => void handleOpenCompletedFile(trackedDownload.id)}
            onOpenFolder={() =>
              void handleOpenCompletedFolder(trackedDownload.id)
            }
            onClose={() => void handleCancel()}
          />
        ) : !payload ? (
          <div className="flex-1 p-gutter-lg flex items-center justify-center">
            <EmptyState
              icon={<DropDockMark className="w-8 h-8" />}
              title={t("pages.mini.title")}
              description={t("pages.mini.ready")}
            />
          </div>
        ) : (
          <div
            data-testid="mini-detected-body"
            className="shrink-0 px-gutter-lg pt-gutter-lg pb-gutter-md flex flex-col gap-gutter-md overflow-hidden"
          >
            {/* Detected File Card */}
            <div className="flex items-center justify-between gap-gutter-md p-gutter-md rounded-lg bg-dd-surface-low border border-dd-border">
              <div className="flex items-center gap-gutter-md min-w-0">
                <CategoryIcon
                  category={category}
                  filename={effectiveDetectedFilename}
                  mimeType={effectiveContentType}
                />
                <div className="flex flex-col min-w-0">
                  <span className="font-title text-title-sm text-dd-text truncate">
                    {effectiveDetectedFilename}
                  </span>
                  <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums truncate">
                    {sizeText} · {detectedMeta?.typeLabel ?? categoryName} ·{" "}
                    {host}
                  </span>
                </div>
              </div>
              <Badge
                variant={
                  payload.probing
                    ? "warning"
                    : payload.resumable
                      ? "success"
                      : "neutral"
                }
              >
                {payload.probing
                  ? t("mini.probing")
                  : payload.resumable
                    ? t("mini.resumable")
                    : t("mini.singleStream")}
              </Badge>
            </div>

            {/* Source URL */}
            <TextField
              label={t("mini.urlLabel")}
              type="url"
              mono
              isReadOnly
              value={payload.url}
            />

            {payload.isVideoPage ? (
              <Select
                label={t("mini.qualityLabel", { defaultValue: "Quality & Format" })}
                selectedKey={mediaQuality}
                onSelectionChange={(key) => handleQualityChange(String(key))}
                options={qualitySelectOptions}
              />
            ) : null}

            {/* Category & Save As */}
            <div className="grid grid-cols-3 gap-gutter-md">
              <Select
                label={t("mini.categoryLabel")}
                selectedKey={category}
                onSelectionChange={handleCategoryChange}
                options={detectedCategoryOptions}
              />

              <div className="col-span-2 flex flex-col gap-gutter-xs">
                <span className="font-label text-label-md text-dd-text">
                  {t("mini.saveAsLabel")}
                </span>
                <div className="flex items-center gap-gutter-xs">
                  {editingPathInline ? (
                    <TextField
                      aria-label={t("mini.saveAsLabel")}
                      mono
                      value={saveDir}
                      onChange={(val) => {
                        setSaveDir(val);
                        customDirEditedRef.current = true;
                      }}
                    />
                  ) : (
                    <div className="flex-1 flex items-center gap-gutter-xs px-gutter-md py-1.5 rounded bg-dd-surface border border-dd-border min-w-0">
                      <IconFolder
                        aria-hidden="true"
                        className="w-4 h-4 text-dd-primary shrink-0"
                      />
                      <span className="font-mono text-mono-sm text-dd-text truncate">
                        {saveDir}
                      </span>
                    </div>
                  )}
                  <Button
                    variant="secondary"
                    onPress={() => void handleBrowseFolder()}
                  >
                    <span>{t("mini.browse")}</span>
                  </Button>
                </div>
              </div>
            </div>

            {/* Remember This Path Checkbox */}
            <div className="pt-gutter-sm border-t border-dd-border">
              <Checkbox
                label={t("mini.rememberThisPath")}
                description={
                  ext
                    ? t("mini.rememberDesc", {
                        ext,
                        folder: categoryName,
                      })
                    : t("mini.rememberThisPathDesc", {
                        folder: categoryName,
                      })
                }
                isSelected={rememberExtension}
                onChange={setRememberExtension}
              />
            </div>

            {/* Action Footer */}
            <footer className="flex items-center justify-between gap-gutter-sm pt-gutter-xs pb-1">
              <Tooltip content={t("mini.cancel")} placement="top">
                <Button
                  variant="secondary"
                  size="sm"
                  className="h-8 px-3 py-0 whitespace-nowrap"
                  isDisabled={submitting}
                  onPress={() => void handleCancel()}
                >
                  <span>{t("mini.cancel")}</span>
                </Button>
              </Tooltip>

              <div className="flex items-center gap-gutter-xs">
                <Tooltip content={t("mini.downloadLater")} placement="top">
                  <Button
                    data-testid="mini-schedule-btn"
                    variant="secondary"
                    size="sm"
                    className="h-8 w-9 p-0 shrink-0"
                    aria-label={t("mini.downloadLater")}
                    isDisabled={submitting}
                    onPress={() => void handleAccept(true)}
                  >
                    <IconScheduleOutline
                      aria-hidden="true"
                      className="w-5 h-5"
                    />
                  </Button>
                </Tooltip>
                <Tooltip content={t("mini.startDownload")} placement="top">
                  <Button
                    variant="primary"
                    size="sm"
                    className="h-8 px-3 py-0 whitespace-nowrap"
                    isDisabled={submitting}
                    onPress={() => void handleAccept(false)}
                  >
                    <IconDownload aria-hidden="true" className="w-4 h-4" />
                    <span>{t("mini.startDownload")}</span>
                  </Button>
                </Tooltip>
              </div>
            </footer>
          </div>
        )}
      </div>
    </div>
  );
}

function MiniProgressView({
  download,
  segments,
  locale,
  categoryOptions,
  speedLimitKbps,
  onSetSpeedLimit,
  onOpenSaveFolder,
  onBrowseFolder,
  onChangeCategory,
  onOpenMain,
  onPause,
  onResume,
  onSchedule,
  onCancelTransfer,
}: {
  download: DownloadItem_Serialize;
  segments: SegmentItem_Serialize[];
  locale: string;
  categoryOptions: SelectOption<Category>[];
  speedLimitKbps: number | null;
  onSetSpeedLimit: (kbps: number | null) => void;
  onOpenSaveFolder: () => void;
  onBrowseFolder: () => void;
  onChangeCategory: (category: Category) => void;
  onOpenMain: () => void;
  onPause: () => void;
  onResume: () => void;
  onSchedule: () => void;
  onCancelTransfer: () => void;
}) {
  const { t } = useTranslation();
  const currentSaveDir = extractParentDir(download.savePath);
  const folderDisplayName = extractFolderDisplayName(currentSaveDir);
  const pct = computeProgressPercent(download);
  const isPaused = download.status === "paused";
  const isFailed = download.status === "failed";
  const etaSeconds = computeEtaSeconds(
    download.downloadedBytes,
    download.totalBytes,
    download.speedBytesPerSec,
  );
  const doneStr = formatBytes(download.downloadedBytes, locale);
  const totalStr = download.totalBytes
    ? formatBytes(download.totalBytes, locale)
    : t("downloads.row.unknownSize");
  const fileMeta = resolveFileTypeMeta(
    download.filename,
    download.mimeType,
    download.category,
  );
  const activeSegCount = useMemo(
    () => segments.filter((s) => s.status === "active").length,
    [segments],
  );
  const segmentSlices: SegmentSlice[] = useMemo(() => {
    const mapSegStatus = (
      status: SegmentItem_Serialize["status"],
    ): SegmentSlice["status"] => {
      if (status === "completed") return "completed";
      if (status === "active") return "active";
      if (status === "paused") return "paused";
      if (status === "failed") return "error";
      return undefined;
    };
    return segments.map((seg) => {
      const span =
        seg.endByte >= seg.startByte && seg.endByte > 0
          ? seg.endByte - seg.startByte + 1
          : 0;
      const progress =
        span > 0
          ? Math.min(100, (seg.downloadedBytes / span) * 100)
          : seg.status === "completed"
            ? 100
            : 0;
      return {
        id: seg.segmentIndex,
        progress,
        status: mapSegStatus(seg.status),
      };
    });
  }, [segments]);

  return (
    <div
      data-testid="mini-progress-body"
      className="shrink-0 px-gutter-lg pt-gutter-lg pb-gutter-lg flex flex-col gap-gutter-md overflow-hidden"
    >
      <div className="shrink-0 flex items-center justify-between gap-gutter-md p-gutter-md rounded-lg bg-dd-surface-low border border-dd-border">
        <div className="flex items-center gap-gutter-md min-w-0">
          <CategoryIcon
            category={download.category}
            filename={download.filename}
            mimeType={download.mimeType}
          />
          <div className="flex flex-col min-w-0">
            <span className="font-title text-title-sm text-dd-text truncate">
              {download.filename}
            </span>
            <span className="font-mono text-mono-xs text-dd-text-muted truncate">
              {fileMeta.typeLabel} · {extractHost(download.url)}
            </span>
          </div>
        </div>
        <Badge variant={isFailed ? "error" : isPaused ? "warning" : "accent"}>
          {t(`downloads.status.${download.status}`)}
        </Badge>
      </div>

      <div className="shrink-0 flex flex-col gap-gutter-xs">
        <ProgressBar
          aria-label={download.filename}
          value={pct}
          isIndeterminate={
            download.totalBytes == null && !isPaused && !isFailed
          }
        />
        <div className="flex items-center justify-between font-mono text-mono-xs text-dd-text-secondary tabular-nums">
          <span>
            {t("downloads.row.ofSize", { done: doneStr, total: totalStr })}
          </span>
          <span>
            {download.totalBytes != null ? `${pct.toFixed(1)}%` : "—"}
          </span>
        </div>
      </div>

      <div
        data-testid="mini-speed-monitor"
        className="shrink-0 grid grid-cols-3 gap-gutter-sm px-gutter-md py-gutter-sm rounded-lg bg-dd-surface-low border border-dd-border"
      >
        <div className="flex flex-col gap-0.5">
          <span className="font-label text-label-sm text-dd-text-muted">
            {t("mini.speedLabel")}
          </span>
          <span className="font-mono text-mono-sm text-dd-text tabular-nums">
            {formatSpeed(download.speedBytesPerSec, locale)}
          </span>
        </div>
        <div className="flex flex-col gap-0.5">
          <span className="font-label text-label-sm text-dd-text-muted">
            {t("mini.etaLabel")}
          </span>
          <span className="font-mono text-mono-sm text-dd-text tabular-nums">
            {formatEtaDuration(etaSeconds)}
          </span>
        </div>
        <div className="flex flex-col gap-0.5">
          <span className="font-label text-label-sm text-dd-text-muted">
            {t("mini.threadsLabel")}
          </span>
          <span className="font-mono text-mono-sm text-dd-text tabular-nums">
            {segments.length > 0
              ? `${activeSegCount} / ${download.maxConnections}`
              : download.maxConnections}
          </span>
        </div>
      </div>

      {/* Save To · Browse · Category Rail */}
      <fieldset
        data-testid="mini-destination-bar"
        aria-label={t("mini.saveAsLabel")}
        className="border-0 p-0 m-0 min-w-0 shrink-0 flex items-center gap-gutter-xs"
      >
        <div className="flex-1 min-w-0 flex [&>span]:flex-1 [&>span]:min-w-0">
          <Tooltip content={currentSaveDir || download.savePath} placement="top">
            <Button
              data-testid="mini-save-to-btn"
              variant="secondary"
              size="sm"
              className="w-full min-w-0 h-8 px-gutter-sm py-0 justify-start overflow-hidden"
              onPress={onOpenSaveFolder}
            >
              <IconFolder
                aria-hidden="true"
                className="w-5 h-5 text-dd-primary shrink-0"
              />
              <span className="text-dd-text-muted shrink-0">
                {t("mini.saveToLabel")}
              </span>
              <span className="font-mono text-mono-xs text-dd-text truncate min-w-0">
                {folderDisplayName}
              </span>
            </Button>
          </Tooltip>
        </div>

        <Tooltip content={t("mini.browse")} placement="top">
          <Button
            data-testid="mini-browse-btn"
            variant="secondary"
            size="sm"
            className="h-8 w-9 p-0 shrink-0"
            aria-label={t("mini.browse")}
            onPress={onBrowseFolder}
          >
            <IconFolderOpenOutline aria-hidden="true" className="w-5 h-5" />
          </Button>
        </Tooltip>

        <Select
          size="sm"
          aria-label={t("mini.categoryLabel")}
          selectedKey={download.category}
          onSelectionChange={onChangeCategory}
          options={categoryOptions}
          className="w-[132px] shrink-0"
        />
      </fieldset>

      <section
        aria-label={t("downloads.detail.segmentConnections")}
        className="flex-initial min-h-0 flex flex-col rounded-lg bg-dd-surface-low border border-dd-border overflow-hidden pb-2"
      >
        <div className="shrink-0 flex items-center justify-between gap-gutter-sm px-gutter-md py-1.5 border-b border-dd-border">
          <span className="font-label text-label-sm text-dd-text">
            {t("downloads.detail.segmentConnections")}
          </span>
          <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums">
            {t("downloads.detail.segmentCount", { count: segments.length })}
          </span>
        </div>

        {segments.length > 0 ? (
          <>
            <div className="shrink-0 px-gutter-md py-1.5 border-b border-dd-border/70">
              <SegmentBar
                segments={segmentSlices}
                aria-label={t("downloads.detail.segmentConnections")}
              />
            </div>
            {/* Inner scrollable list for segments (at most 6 rows = 156px); outer mini window never scrolls */}
            <div
              data-testid="mini-segments-scroll"
              className="flex-1 min-h-0 max-h-[156px] overflow-y-auto dropdock-scroll divide-y divide-dd-border/60"
            >
              {segments.map((seg) => {
                const segSpan =
                  seg.endByte >= seg.startByte && seg.endByte > 0
                    ? seg.endByte - seg.startByte + 1
                    : 0;
                const segPct =
                  segSpan > 0
                    ? Math.min(100, (seg.downloadedBytes / segSpan) * 100)
                    : seg.status === "completed"
                      ? 100
                      : 0;
                const statusKey =
                  seg.status === "active"
                    ? "segmentReceiving"
                    : seg.status === "completed"
                      ? "segmentCompleted"
                      : seg.status === "paused"
                        ? "segmentPaused"
                        : seg.status === "failed"
                          ? "segmentFailed"
                          : "segmentPending";
                const statusTone =
                  seg.status === "active"
                    ? "text-dd-primary font-medium"
                    : seg.status === "completed"
                      ? "text-dd-success"
                      : seg.status === "paused"
                        ? "text-dd-warning"
                        : seg.status === "failed"
                          ? "text-dd-error"
                          : "text-dd-text-muted";

                return (
                  <div
                    key={seg.segmentIndex}
                    data-testid={`mini-segment-row-${seg.segmentIndex}`}
                    className="h-[26px] px-gutter-md grid grid-cols-[34px_1fr_76px_62px] items-center gap-gutter-xs"
                  >
                    <span className="font-mono text-mono-xs text-dd-text-secondary tabular-nums">
                      #{String(seg.segmentIndex + 1).padStart(2, "0")}
                    </span>
                    <div className="min-w-0 flex items-center gap-1.5">
                      <ProgressBar
                        aria-label={`#${String(seg.segmentIndex + 1).padStart(2, "0")}`}
                        value={segPct}
                      />
                    </div>
                    <span className="font-mono text-mono-xs text-dd-text-muted text-right tabular-nums truncate">
                      {seg.status === "active" && seg.speedBytesPerSec > 0
                        ? formatSpeed(seg.speedBytesPerSec, locale)
                        : formatBytes(seg.downloadedBytes, locale)}
                    </span>
                    <span
                      className={`font-label text-[11px] text-right truncate ${statusTone}`}
                    >
                      {t(`downloads.detail.${statusKey}`)}
                    </span>
                  </div>
                );
              })}
            </div>
          </>
        ) : (
          <p className="px-gutter-md py-gutter-sm font-body text-body-xs text-dd-text-muted">
            {t("downloads.detail.noSegmentsYet")}
          </p>
        )}
      </section>

      {isFailed && download.errorMessage ? (
        <p
          title={download.errorMessage}
          className="shrink-0 font-body text-body-sm text-dd-error line-clamp-2"
        >
          {download.errorMessage}
        </p>
      ) : null}

      <footer className="shrink-0 flex items-center justify-between gap-gutter-sm pt-gutter-xs pb-1">
        <div className="flex items-center gap-gutter-xs">
          <Tooltip content={t("mini.cancelTransfer")} placement="top">
            <Button
              variant="secondary"
              size="sm"
              className="h-8 px-3 py-0 whitespace-nowrap"
              onPress={onCancelTransfer}
            >
              <span>{t("mini.cancelTransfer")}</span>
            </Button>
          </Tooltip>
          <PopoverTrigger>
            <Tooltip content={t("mini.speedLimitAction")} placement="top">
              <Button
                variant={speedLimitKbps !== null ? "primary" : "secondary"}
                size="sm"
                className="h-8 w-9 p-0 shrink-0"
                aria-label={t("mini.speedLimitAction")}
              >
                <IconSpeedOutline aria-hidden="true" className="w-5 h-5" />
              </Button>
            </Tooltip>
            <Popover
              placement="top start"
              className="w-56 flex flex-col gap-gutter-sm"
            >
              <span className="font-label text-label-md text-dd-text">
                {t("mini.speedLimitTitle")}
              </span>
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
                      speedLimitKbps === preset.value ? "primary" : "secondary"
                    }
                    onPress={() => onSetSpeedLimit(preset.value)}
                  >
                    {preset.label}
                  </Button>
                ))}
              </div>
            </Popover>
          </PopoverTrigger>
          <Tooltip content={t("mini.downloadLater")} placement="top">
            <Button
              data-testid="mini-schedule-btn"
              variant="secondary"
              size="sm"
              className="h-8 w-9 p-0 shrink-0"
              aria-label={t("mini.downloadLater")}
              onPress={onSchedule}
            >
              <IconScheduleOutline aria-hidden="true" className="w-5 h-5" />
            </Button>
          </Tooltip>
        </div>
        <div className="flex items-center gap-gutter-xs">
          <Tooltip content={t("mini.showMain")} placement="top">
            <Button
              data-testid="mini-enter-main-btn"
              variant="secondary"
              size="sm"
              className="h-8 w-9 p-0 shrink-0"
              aria-label={t("mini.showMain")}
              onPress={onOpenMain}
            >
              <IconKeyboardReturn aria-hidden="true" className="w-5 h-5" />
            </Button>
          </Tooltip>
          {isPaused || isFailed ? (
            <Tooltip content={t("downloads.menu.resume")} placement="top">
              <Button
                variant="primary"
                size="sm"
                className="h-8 px-3 py-0 whitespace-nowrap"
                onPress={onResume}
              >
                <IconPlayArrow aria-hidden="true" className="w-4 h-4" />
                <span>{t("downloads.menu.resume")}</span>
              </Button>
            </Tooltip>
          ) : (
            <Tooltip content={t("downloads.menu.pause")} placement="top">
              <Button
                variant="primary"
                size="sm"
                className="h-8 px-3 py-0 whitespace-nowrap"
                onPress={onPause}
              >
                <IconPauseOutline aria-hidden="true" className="w-4 h-4" />
                <span>{t("downloads.menu.pause")}</span>
              </Button>
            </Tooltip>
          )}
        </div>
      </footer>
    </div>
  );
}

function MiniCompletedView({
  download,
  locale,
  isClosing,
  onOpenMain,
  onOpenFile,
  onOpenFolder,
  onClose,
}: {
  download: DownloadItem_Serialize;
  locale: string;
  isClosing: boolean;
  onOpenMain: () => void;
  onOpenFile: () => void;
  onOpenFolder: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const sizeStr = formatBytes(
    download.totalBytes ?? download.downloadedBytes,
    locale,
  );
  const fileMeta = resolveFileTypeMeta(
    download.filename,
    download.mimeType,
    download.category,
  );
  const durationStr = formatTransferDuration(download, locale);

  return (
    <div
      data-testid="mini-completed-body"
      className="shrink-0 px-gutter-lg pt-gutter-lg pb-gutter-md flex flex-col gap-gutter-md overflow-hidden"
    >
      <div className="flex items-center justify-between gap-gutter-md p-gutter-md rounded-lg bg-dd-surface-low border border-dd-border">
        <div className="flex items-center gap-gutter-md min-w-0">
          <CategoryIcon
            category={download.category}
            filename={download.filename}
            mimeType={download.mimeType}
          />
          <div className="flex flex-col min-w-0">
            <span className="font-title text-title-sm text-dd-text truncate">
              {download.filename}
            </span>
            <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums truncate">
              {sizeStr} · {fileMeta.typeLabel}
            </span>
            {durationStr ? (
              <span className="font-mono text-mono-xs text-dd-text-secondary tabular-nums">
                {t("downloads.row.downloadTime", { duration: durationStr })}
              </span>
            ) : null}
          </div>
        </div>
        <Badge variant="success" className="py-1.5 px-2.5">
          <IconCheckCircleOutline
            aria-hidden="true"
            className="w-3.5 h-3.5 shrink-0"
          />
          <span>{t(`downloads.integrity.${download.integrityStatus}`)}</span>
        </Badge>
      </div>

      <TextField
        label={t("mini.savedPathLabel")}
        mono
        isReadOnly
        value={download.savePath}
      />

      <footer className="shrink-0 flex items-center justify-between gap-gutter-sm pt-gutter-xs pb-1">
        <Button
          variant="secondary"
          size="sm"
          className="h-8 px-3 py-0 whitespace-nowrap"
          isDisabled={isClosing}
          onPress={onClose}
        >
          <span>{t("settings.closeAction")}</span>
        </Button>

        <div className="flex items-center gap-gutter-xs">
          <Tooltip content={t("mini.showMain")} placement="top">
            <Button
              data-testid="mini-enter-main-btn"
              variant="secondary"
              size="sm"
              className="h-8 w-9 p-0 shrink-0"
              isDisabled={isClosing}
              aria-label={t("mini.showMain")}
              onPress={onOpenMain}
            >
              <IconKeyboardReturn aria-hidden="true" className="w-5 h-5" />
            </Button>
          </Tooltip>
          <Button
            variant="secondary"
            size="sm"
            className="h-8 px-3 py-0 whitespace-nowrap"
            isDisabled={isClosing}
            onPress={onOpenFolder}
          >
            <IconFolderOpenOutline aria-hidden="true" className="w-4 h-4" />
            <span>{t("downloads.menu.openFolder")}</span>
          </Button>
          <Button
            variant="primary"
            size="sm"
            className="h-8 px-3 py-0 whitespace-nowrap"
            isDisabled={isClosing}
            onPress={onOpenFile}
          >
            <IconDownload aria-hidden="true" className="w-4 h-4" />
            <span>{t("mini.openFile")}</span>
          </Button>
        </div>
      </footer>
    </div>
  );
}

function extractParentDir(fullPath: string): string {
  const trimmed = fullPath.trim();
  if (!trimmed) return "";
  const lastSep = Math.max(trimmed.lastIndexOf("\\"), trimmed.lastIndexOf("/"));
  if (lastSep <= 0) return trimmed;
  if (lastSep === 2 && /^[A-Za-z]:/.test(trimmed)) {
    return trimmed.slice(0, 3);
  }
  return trimmed.slice(0, lastSep);
}

function extractFolderDisplayName(dirPath: string): string {
  const clean = dirPath.trim().replace(/[\\/]+$/, "");
  if (!clean) return "Downloads";
  const lastSep = Math.max(clean.lastIndexOf("\\"), clean.lastIndexOf("/"));
  if (lastSep === -1) return clean;
  const tail = clean.slice(lastSep + 1);
  return tail || clean;
}
