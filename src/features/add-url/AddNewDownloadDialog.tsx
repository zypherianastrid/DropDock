import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  EnqueueDownloadInput_Deserialize,
  ProbeMetadata_Serialize,
  RoutingDecision_Serialize,
  TorrentProbeMetadata,
} from "../../lib/bindings";
import { formatBytes } from "../../lib/format";
import { isTauriRuntime } from "../../lib/ipc";
import { useDownloadsData } from "../../lib/useAppData";
import { useAppStore } from "../../stores/appStore";
import {
  addToast,
  Badge,
  Button,
  Checkbox,
  Dialog,
  FileUploadTrigger,
  IconExpandMore,
  IconFolder,
  IconHubOutline,
  NumberStepper,
  SegmentedControl,
  Switch,
  TextField,
} from "../../ui";
import { CategoryIcon } from "../downloads/CategoryIcon";
import { extractHost } from "../downloads/downloadFormatters";
import {
  expandBatchUrlsFromText,
  extractUrlsFromText,
  hasWildcardSequence,
  inferCategoryFromFilenameClient,
  inferFilenameFromUrlClient,
  isTorrentSourceClient,
} from "./urlUtils";

function arrayBufferToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  let binary = "";
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const slice = bytes.subarray(i, i + chunkSize);
    binary += String.fromCharCode(...slice);
  }
  return btoa(binary);
}

type AddMode = "single" | "batch";
type StartBehavior = "start" | "paused" | "schedule";

export function AddNewDownloadDialog() {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;

  const isOpen = useAppStore((s) => s.addModalOpen);
  const initialUrls = useAppStore((s) => s.addModalInitialUrls);
  const initialSchedule = useAppStore((s) => s.addModalInitialSchedule);
  const closeAddModal = useAppStore((s) => s.closeAddModal);
  const activeLibraryId = useAppStore((s) => s.activeLibraryId);
  const libraries = useAppStore((s) => s.libraries);
  const probeDownloadUrl = useAppStore((s) => s.probeDownloadUrl);
  const probeTorrent = useAppStore((s) => s.probeTorrent);
  const resolveRoutingPreview = useAppStore((s) => s.resolveRoutingPreview);
  const startDownload = useAppStore((s) => s.startDownload);
  const startTorrent = useAppStore((s) => s.startTorrent);
  const pickTorrentFile = useAppStore((s) => s.pickTorrentFile);
  const pickFolder = useAppStore((s) => s.pickFolder);
  const parseUrlsBatch = useAppStore((s) => s.parseUrlsBatch);

  const { settings } = useDownloadsData();

  const activeLibrary = useMemo(
    () => libraries.find((l) => l.id === activeLibraryId) ?? libraries[0],
    [activeLibraryId, libraries],
  );

  const defaultBehavior: StartBehavior = useMemo(() => {
    if (initialSchedule) return "schedule";
    if (settings.defaultDownloadBehavior === "addPaused") return "paused";
    return "start";
  }, [initialSchedule, settings.defaultDownloadBehavior]);

  const [mode, setMode] = useState<AddMode>("single");
  const [singleUrl, setSingleUrl] = useState("");
  const [batchText, setBatchText] = useState("");
  const [batchUrls, setBatchUrls] = useState<string[]>([]);
  const [probing, setProbing] = useState(false);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [probeMeta, setProbeMeta] = useState<ProbeMetadata_Serialize | null>(
    null,
  );
  const [torrentBytesBase64, setTorrentBytesBase64] = useState<string | null>(
    null,
  );
  const [torrentProbe, setTorrentProbe] = useState<TorrentProbeMetadata | null>(
    null,
  );
  const [selectedFileIndices, setSelectedFileIndices] = useState<number[]>([]);
  const [routingPreview, setRoutingPreview] =
    useState<RoutingDecision_Serialize | null>(null);

  const [saveDirOverride, setSaveDirOverride] = useState<string | null>(null);
  const [editingPathInline, setEditingPathInline] = useState(false);
  const [startBehavior, setStartBehavior] =
    useState<StartBehavior>(defaultBehavior);
  const [applyRouting, setApplyRouting] = useState(true);
  const [showMoreOptions, setShowMoreOptions] = useState(false);

  const [filenameOverride, setFilenameOverride] = useState("");
  const [referrer, setReferrer] = useState("");
  const [userAgent, setUserAgent] = useState("");
  const [basicAuthUsername, setBasicAuthUsername] = useState("");
  const [basicAuthPassword, setBasicAuthPassword] = useState("");
  const [expectedSha256, setExpectedSha256] = useState("");
  const [maxConnections, setMaxConnections] = useState(
    settings.connectionsPerDownload,
  );
  const [priority, setPriority] = useState(0);
  const [submitting, setSubmitting] = useState(false);

  // Sync modal open defaults whenever opened with initial URLs or schedule flag
  useEffect(() => {
    if (!isOpen) return;
    setProbeError(null);
    setProbeMeta(null);
    setTorrentBytesBase64(null);
    setTorrentProbe(null);
    setSelectedFileIndices([]);
    setRoutingPreview(null);
    setSaveDirOverride(null);
    setEditingPathInline(false);
    setFilenameOverride("");
    setReferrer("");
    setUserAgent("");
    setBasicAuthUsername("");
    setBasicAuthPassword("");
    setExpectedSha256("");
    setMaxConnections(settings.connectionsPerDownload);
    setPriority(0);
    setApplyRouting(true);
    setShowMoreOptions(false);
    setStartBehavior(
      initialSchedule
        ? "schedule"
        : settings.defaultDownloadBehavior === "addPaused"
          ? "paused"
          : "start",
    );

    if (initialUrls.length > 1) {
      setMode("batch");
      setBatchText(initialUrls.join("\n"));
      setBatchUrls(initialUrls);
      setSingleUrl(initialUrls[0] ?? "");
    } else if (initialUrls.length === 1) {
      setMode("single");
      setSingleUrl(initialUrls[0] ?? "");
      setBatchText(initialUrls[0] ?? "");
      setBatchUrls(initialUrls);
    } else {
      setMode("single");
      setSingleUrl("");
      setBatchText("");
      setBatchUrls([]);
    }
  }, [
    initialSchedule,
    initialUrls,
    isOpen,
    settings.connectionsPerDownload,
    settings.defaultDownloadBehavior,
  ]);

  const isTorrentTarget =
    mode === "single" &&
    (Boolean(torrentBytesBase64) || isTorrentSourceClient(singleUrl));

  const effectiveFilename = useMemo(() => {
    if (filenameOverride.trim()) return filenameOverride.trim();
    if (isTorrentTarget && torrentProbe?.name) return torrentProbe.name;
    if (probeMeta?.filename) return probeMeta.filename;
    if (singleUrl.trim()) return inferFilenameFromUrlClient(singleUrl);
    return "pending_download";
  }, [
    filenameOverride,
    isTorrentTarget,
    probeMeta?.filename,
    singleUrl,
    torrentProbe?.name,
  ]);

  const effectiveCategory = useMemo(() => {
    if (isTorrentTarget && torrentProbe?.suggestedCategory) {
      return torrentProbe.suggestedCategory;
    }
    if (applyRouting && routingPreview) return routingPreview.category;
    return inferCategoryFromFilenameClient(effectiveFilename);
  }, [
    applyRouting,
    effectiveFilename,
    isTorrentTarget,
    routingPreview,
    torrentProbe?.suggestedCategory,
  ]);

  const baseRootDir =
    activeLibrary?.rootDir || "C:\\Users\\DropDock\\Downloads";
  const effectiveSaveDir =
    saveDirOverride ??
    (applyRouting && routingPreview?.targetDir
      ? routingPreview.targetDir
      : baseRootDir);

  const runProbe = useCallback(
    async (rawUrl: string, overrideBytesB64?: string | null) => {
      const trimmed = rawUrl.trim();
      const b64 = overrideBytesB64 ?? torrentBytesBase64;
      if (!trimmed && !b64) {
        setProbeMeta(null);
        setTorrentProbe(null);
        setSelectedFileIndices([]);
        setProbeError(null);
        return;
      }

      if (b64 || isTorrentSourceClient(trimmed)) {
        setProbing(true);
        setProbeError(null);
        setProbeMeta(null);
        try {
          const meta = await probeTorrent({
            source: trimmed || "upload.torrent",
            torrentBytesBase64: b64 ?? null,
          });
          setTorrentProbe(meta);
          setSelectedFileIndices(
            meta.files.filter((f) => f.selected).map((f) => f.index),
          );
        } catch (err) {
          setProbeError(err instanceof Error ? err.message : String(err));
        } finally {
          setProbing(false);
        }
        return;
      }

      try {
        const parsed = new URL(trimmed);
        if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
          return;
        }
      } catch {
        return;
      }

      setProbing(true);
      setProbeError(null);
      setTorrentProbe(null);
      try {
        const meta = await probeDownloadUrl(trimmed, {
          userAgent: userAgent.trim() || null,
          referrer: referrer.trim() || null,
          basicAuthUsername: basicAuthUsername.trim() || null,
          basicAuthPassword: basicAuthPassword || null,
          customHeaders: {},
        });
        setProbeMeta(meta);
        if (meta.headerSha256 && !expectedSha256.trim()) {
          setExpectedSha256(meta.headerSha256);
        }
      } catch (err) {
        setProbeError(err instanceof Error ? err.message : String(err));
      } finally {
        setProbing(false);
      }
    },
    [
      basicAuthPassword,
      basicAuthUsername,
      expectedSha256,
      probeDownloadUrl,
      probeTorrent,
      referrer,
      torrentBytesBase64,
      userAgent,
    ],
  );

  // Debounced live metadata probe in Single URL mode
  useEffect(() => {
    if (!isOpen || mode !== "single") return;
    const trimmed = singleUrl.trim();
    if (!trimmed) {
      setProbeMeta(null);
      setProbeError(null);
      return;
    }
    const timer = window.setTimeout(() => {
      void runProbe(trimmed);
    }, 350);
    return () => window.clearTimeout(timer);
  }, [isOpen, mode, runProbe, singleUrl]);

  // Live routing preview whenever filename, size, MIME, or URL changes
  useEffect(() => {
    if (!isOpen) return;
    const targetUrl =
      mode === "single" ? singleUrl.trim() : (batchUrls[0] ?? "");
    const targetName =
      mode === "single"
        ? effectiveFilename
        : inferFilenameFromUrlClient(batchUrls[0] ?? "");

    if (!targetUrl) {
      setRoutingPreview(null);
      return;
    }

    let cancelled = false;
    void resolveRoutingPreview(
      activeLibraryId,
      targetUrl,
      targetName,
      probeMeta?.totalBytes ?? null,
      probeMeta?.contentType ?? null,
    )
      .then((decision) => {
        if (!cancelled) setRoutingPreview(decision);
      })
      .catch(() => {
        if (!cancelled) setRoutingPreview(null);
      });

    return () => {
      cancelled = true;
    };
  }, [
    activeLibraryId,
    batchUrls,
    effectiveFilename,
    isOpen,
    mode,
    probeMeta?.contentType,
    probeMeta?.totalBytes,
    resolveRoutingPreview,
    singleUrl,
  ]);

  // Parse batch URLs cleanly (supporting sequence wildcards like [01..20] or [a..z])
  const handleBatchTextChange = (nextText: string) => {
    setBatchText(nextText);
    const localParsed = expandBatchUrlsFromText(nextText);
    setBatchUrls(localParsed);
    if (isTauriRuntime() && !hasWildcardSequence(nextText)) {
      void parseUrlsBatch(nextText)
        .then((serverParsed) => setBatchUrls(serverParsed))
        .catch(() => {});
    }
  };

  const handleSingleUrlChange = (val: string) => {
    setTorrentBytesBase64(null);
    if (!isTorrentSourceClient(val)) {
      setTorrentProbe(null);
      setSelectedFileIndices([]);
    }
    const multi = extractUrlsFromText(val);
    if (multi.length > 1) {
      setMode("batch");
      setBatchText(multi.join("\n"));
      setBatchUrls(multi);
      setSingleUrl(multi[0] ?? "");
      return;
    }
    setSingleUrl(val);
  };

  const handlePickTauriTorrentFile = async () => {
    try {
      const selectedPath = await pickTorrentFile();
      if (!selectedPath) return;
      setMode("single");
      setTorrentBytesBase64(null);
      setSingleUrl(selectedPath);
      await runProbe(selectedPath, null);
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    }
  };

  const handlePickBrowserTorrentFile = (files: FileList | null) => {
    const file = files?.[0];
    if (!file) return;
    void file
      .arrayBuffer()
      .then((buf) => {
        const b64 = arrayBufferToBase64(buf);
        setMode("single");
        setSingleUrl(file.name);
        setTorrentBytesBase64(b64);
        return runProbe(file.name, b64);
      })
      .catch((err) => {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      });
  };

  const handleChooseFolder = async () => {
    if (!isTauriRuntime()) {
      setEditingPathInline((prev) => !prev);
      return;
    }
    try {
      const selected = await pickFolder(effectiveSaveDir);
      if (selected) {
        setSaveDirOverride(selected);
      }
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    }
  };

  const targetUrlsForSubmit = useMemo(() => {
    if (mode === "batch") return batchUrls;
    if (isTorrentTarget) {
      const source = singleUrl.trim() || "upload.torrent";
      return source ? [source] : [];
    }
    return extractUrlsFromText(singleUrl);
  }, [batchUrls, isTorrentTarget, mode, singleUrl]);

  const selectedTorrentBytes = useMemo(() => {
    if (!torrentProbe?.files.length) return torrentProbe?.totalBytes ?? 0;
    const set = new Set(selectedFileIndices);
    return torrentProbe.files
      .filter((f) => set.has(f.index))
      .reduce((sum, f) => sum + f.sizeBytes, 0);
  }, [selectedFileIndices, torrentProbe]);

  const handleSubmit = async () => {
    if (targetUrlsForSubmit.length === 0) {
      addToast({ title: t("addUrl.noValidUrls"), tone: "error" });
      return;
    }

    if (
      mode === "single" &&
      isTorrentTarget &&
      torrentProbe?.files.length &&
      selectedFileIndices.length === 0
    ) {
      addToast({ title: t("addUrl.torrentNeedOneFile"), tone: "error" });
      return;
    }

    setSubmitting(true);
    try {
      const baseInput = {
        libraryId: activeLibraryId,
        saveDir: saveDirOverride?.trim() || baseRootDir,
        applyRouting: applyRouting && !saveDirOverride,
        referrer: referrer.trim() || null,
        userAgent: userAgent.trim() || null,
        basicAuthUsername: basicAuthUsername.trim() || null,
        basicAuthPassword: basicAuthPassword || null,
        expectedSha256:
          mode === "single" ? expectedSha256.trim() || null : null,
        maxConnections,
        priority,
        startPaused: startBehavior === "paused",
        scheduleForNextWindow: startBehavior === "schedule",
        scheduledFor: null,
      };

      if (mode === "single" && isTorrentTarget) {
        const created = await startTorrent({
          libraryId: activeLibraryId,
          source: singleUrl.trim() || "upload.torrent",
          torrentBytesBase64,
          saveDir: effectiveSaveDir,
          selectedFileIndices: torrentProbe?.files.length
            ? selectedFileIndices
            : null,
          initialPeers: null,
          priority,
          startPaused: startBehavior === "paused",
        });
        addToast({
          title: t("addUrl.addedToast", { name: created.filename }),
          tone: "success",
        });
      } else if (mode === "single") {
        const url = targetUrlsForSubmit[0];
        if (!url) return;
        const input: EnqueueDownloadInput_Deserialize = {
          ...baseInput,
          url,
          filenameOverride:
            filenameOverride.trim() || probeMeta?.filename || null,
          category: applyRouting ? effectiveCategory : null,
          saveDir: effectiveSaveDir,
        };
        const created = await startDownload(input);
        addToast({
          title: t("addUrl.addedToast", { name: created.filename }),
          tone: "success",
        });
      } else {
        for (const url of targetUrlsForSubmit) {
          const fname = inferFilenameFromUrlClient(url);
          const input: EnqueueDownloadInput_Deserialize = {
            ...baseInput,
            url,
            filenameOverride: fname,
            category: null,
            saveDir: saveDirOverride?.trim() || baseRootDir,
          };
          await startDownload(input);
        }
        addToast({
          title: t("addUrl.batchAddedToast", {
            count: targetUrlsForSubmit.length,
          }),
          tone: "success",
        });
      }
      closeAddModal();
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    } finally {
      setSubmitting(false);
    }
  };

  const singleHost = singleUrl.trim() ? extractHost(singleUrl.trim()) : "—";
  const singleSizeLabel = isTorrentTarget
    ? selectedTorrentBytes > 0
      ? formatBytes(selectedTorrentBytes, locale)
      : t("downloads.row.unknownSize")
    : probeMeta?.totalBytes
      ? formatBytes(probeMeta.totalBytes, locale)
      : t("downloads.row.unknownSize");
  const singleTypeLabel = isTorrentTarget
    ? t("downloads.detail.torrentBadge")
    : probeMeta?.contentType
      ? (probeMeta.contentType.split(";")[0] ?? probeMeta.contentType)
      : t(`sidebar.${effectiveCategory}`);

  const primaryButtonLabel =
    mode === "batch"
      ? t("addUrl.startBatchAction", { count: targetUrlsForSubmit.length })
      : startBehavior === "paused"
        ? t("addUrl.addPausedAction")
        : startBehavior === "schedule"
          ? t("addUrl.scheduleAction")
          : t("addUrl.startAction");

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => {
        if (!open) closeAddModal();
      }}
      size="md"
      title={t("addUrl.title")}
      description={t("addUrl.subtitle")}
      footer={
        <>
          <Button
            variant="secondary"
            isDisabled={submitting}
            onPress={closeAddModal}
          >
            {t("addUrl.cancel")}
          </Button>
          <Button
            variant="primary"
            isDisabled={submitting || targetUrlsForSubmit.length === 0}
            onPress={() => void handleSubmit()}
          >
            {primaryButtonLabel}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-gutter-lg">
        {/* Mode Selector (Single URL vs Batch URLs) */}
        <SegmentedControl<AddMode>
          aria-label={t("addUrl.title")}
          fullWidth
          value={mode}
          onChange={setMode}
          options={[
            { value: "single", label: t("addUrl.singleMode") },
            { value: "batch", label: t("addUrl.batchMode") },
          ]}
        />

        {mode === "single" ? (
          <>
            <div className="flex items-end gap-gutter-sm">
              <TextField
                label={t("addUrl.downloadUrlLabel")}
                type="text"
                mono
                value={singleUrl}
                onChange={handleSingleUrlChange}
                placeholder={t("addUrl.downloadUrlPlaceholder")}
              />
              {isTauriRuntime() ? (
                <Button
                  variant="secondary"
                  className="shrink-0 whitespace-nowrap"
                  onPress={() => void handlePickTauriTorrentFile()}
                >
                  <IconHubOutline className="w-4 h-4" />
                  <span>{t("addUrl.openTorrentFile")}</span>
                </Button>
              ) : (
                <FileUploadTrigger
                  acceptedFileTypes={[".torrent"]}
                  onSelectFiles={handlePickBrowserTorrentFile}
                  buttonVariant="secondary"
                  buttonSize="md"
                  className="shrink-0 whitespace-nowrap"
                >
                  <IconHubOutline className="w-4 h-4" />
                  <span>{t("addUrl.openTorrentFile")}</span>
                </FileUploadTrigger>
              )}
              <Button
                variant="secondary"
                isDisabled={!singleUrl.trim() || probing}
                onPress={() => void runProbe(singleUrl)}
              >
                {t("addUrl.probeButton")}
              </Button>
            </div>

            {/* Detected File Metadata Card */}
            <div className="flex flex-col gap-gutter-sm p-gutter-md rounded-lg bg-dd-surface-low border border-dd-border">
              <div className="flex items-center justify-between gap-gutter-md">
                <div className="flex items-center gap-gutter-md min-w-0">
                  <CategoryIcon
                    category={effectiveCategory}
                    filename={effectiveFilename}
                    mimeType={probeMeta?.contentType}
                  />
                  <div className="flex flex-col min-w-0">
                    <span className="font-title text-title-sm text-dd-text truncate">
                      {effectiveFilename}
                    </span>
                    <span className="font-body text-body-sm text-dd-text-muted tabular-nums truncate">
                      {singleTypeLabel} · {singleSizeLabel} ·{" "}
                      {isTorrentTarget && torrentProbe?.infoHash
                        ? torrentProbe.infoHash.slice(0, 12)
                        : singleHost}
                    </span>
                  </div>
                </div>
                <Badge
                  variant={
                    probing
                      ? "warning"
                      : isTorrentTarget
                        ? "success"
                        : probeMeta?.warning
                          ? "error"
                          : probeMeta?.headerSha256 || probeMeta?.resumable
                            ? "success"
                            : probeError
                              ? "warning"
                              : "neutral"
                  }
                >
                  {probing
                    ? t("addUrl.probing")
                    : isTorrentTarget
                      ? t("addUrl.torrentDetectedBadge")
                      : probeMeta?.warning
                        ? t("addUrl.webpageWarningBadge")
                        : probeMeta?.headerSha256
                          ? t("addUrl.verifiedBadge")
                          : probeMeta?.resumable
                            ? t("addUrl.resumableBadge")
                            : probeMeta
                              ? t("addUrl.singleStreamBadge")
                              : t("addUrl.probeErrorBadge")}
                </Badge>
              </div>

              {isTorrentTarget && torrentProbe?.files.length ? (
                <div className="flex flex-col gap-gutter-xs pt-gutter-xs border-t border-dd-border">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="font-label text-label-sm text-dd-text">
                      {t("addUrl.torrentFilesLabel", {
                        selected: selectedFileIndices.length,
                        total: torrentProbe.files.length,
                        size: formatBytes(selectedTorrentBytes, locale),
                      })}
                    </span>
                    <div className="flex items-center gap-1.5">
                      <Button
                        size="sm"
                        variant="ghost"
                        onPress={() =>
                          setSelectedFileIndices(
                            torrentProbe.files.map((f) => f.index),
                          )
                        }
                      >
                        {t("addUrl.torrentSelectAll")}
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        onPress={() => setSelectedFileIndices([])}
                      >
                        {t("addUrl.torrentSelectNone")}
                      </Button>
                    </div>
                  </div>
                  <div className="max-h-36 overflow-auto dropdock-scroll rounded-md border border-dd-border bg-dd-surface divide-y divide-dd-border">
                    {torrentProbe.files.map((file) => {
                      const isChecked = selectedFileIndices.includes(
                        file.index,
                      );
                      return (
                        <Checkbox
                          key={file.index}
                          label={file.path}
                          trailing={formatBytes(file.sizeBytes, locale)}
                          isSelected={isChecked}
                          onChange={(nextChecked) => {
                            setSelectedFileIndices((prev) =>
                              nextChecked
                                ? Array.from(new Set([...prev, file.index]))
                                : prev.filter((idx) => idx !== file.index),
                            );
                          }}
                        />
                      );
                    })}
                  </div>
                  <p className="font-body text-[11px] text-dd-text-muted">
                    {t("addUrl.torrentStopSeedingHint")}
                  </p>
                </div>
              ) : isTorrentTarget ? (
                <p className="font-body text-body-sm text-dd-text-muted pt-1 border-t border-dd-border">
                  {t("addUrl.torrentMetadataWaiting")} —{" "}
                  {t("addUrl.torrentStopSeedingHint")}
                </p>
              ) : null}

              {probeMeta?.warning ? (
                <p className="font-body text-body-sm text-dd-error">
                  {probeMeta.warning}
                </p>
              ) : null}
            </div>
          </>
        ) : (
          <div className="flex flex-col gap-gutter-sm">
            <TextField
              label={t("addUrl.batchUrlsLabel")}
              multiline
              rows={4}
              mono
              value={batchText}
              onChange={handleBatchTextChange}
              placeholder={t("addUrl.batchUrlsPlaceholder")}
            />
            <div className="flex flex-wrap items-center justify-between gap-gutter-sm">
              <span className="font-mono text-mono-xs text-dd-text-muted">
                {t("addUrl.wildcardHint")}
              </span>
              <Badge variant={batchUrls.length > 0 ? "success" : "neutral"}>
                {t("addUrl.batchDetected", { count: batchUrls.length })}
              </Badge>
            </div>
            {batchUrls.length > 0 ? (
              <div className="max-h-32 overflow-auto dropdock-scroll rounded-lg border border-dd-border bg-dd-surface-low divide-y divide-dd-border">
                {batchUrls.map((url) => {
                  const name = inferFilenameFromUrlClient(url);
                  const cat = inferCategoryFromFilenameClient(name);
                  return (
                    <div
                      key={url}
                      className="px-gutter-md py-gutter-sm flex items-center justify-between gap-gutter-sm"
                    >
                      <div className="flex items-center gap-gutter-sm min-w-0">
                        <CategoryIcon category={cat} className="w-6 h-6" />
                        <span className="font-body text-body-sm text-dd-text truncate">
                          {name}
                        </span>
                      </div>
                      <span className="font-mono text-mono-sm text-dd-text-muted truncate shrink-0">
                        {extractHost(url)}
                      </span>
                    </div>
                  );
                })}
              </div>
            ) : null}
          </div>
        )}

        {/* Save Location */}
        <div className="flex flex-col gap-gutter-xs">
          <span className="font-label text-label-md text-dd-text">
            {t("addUrl.saveLocationLabel")}
          </span>
          <div className="flex items-center gap-gutter-sm">
            {editingPathInline ? (
              <TextField
                aria-label={t("addUrl.saveLocationLabel")}
                mono
                value={effectiveSaveDir}
                onChange={(val) => setSaveDirOverride(val)}
              />
            ) : (
              <div className="flex-1 flex items-center gap-gutter-sm px-gutter-md py-gutter-sm rounded bg-dd-surface border border-dd-border min-w-0">
                <IconFolder
                  aria-hidden="true"
                  className="w-4 h-4 text-folder-blue shrink-0"
                />
                <span className="font-mono text-mono-sm text-dd-text truncate">
                  {effectiveSaveDir}
                </span>
              </div>
            )}
            <Button
              variant="secondary"
              onPress={() => void handleChooseFolder()}
            >
              <span>{t("addUrl.changeLocation")}</span>
            </Button>
          </div>
        </div>

        {/* Start Behavior */}
        <SegmentedControl<StartBehavior>
          label={t("addUrl.startBehaviorLabel")}
          fullWidth
          value={startBehavior}
          onChange={setStartBehavior}
          options={[
            { value: "start", label: t("addUrl.behaviorStart") },
            { value: "paused", label: t("addUrl.behaviorPaused") },
            { value: "schedule", label: t("addUrl.behaviorSchedule") },
          ]}
        />

        {/* Routing Rule Toggle */}
        <div className="flex items-center justify-between gap-gutter-md pt-gutter-sm border-t border-dd-border">
          <div className="flex flex-col min-w-0">
            <span className="font-label text-label-lg text-dd-text">
              {t("addUrl.applyRoutingLabel")}
            </span>
            <span className="font-body text-body-sm text-dd-text-muted truncate">
              {routingPreview?.matchedRuleName
                ? t("addUrl.routingMatched", {
                    rule: routingPreview.matchedRuleName,
                    dir: routingPreview.targetDir,
                  })
                : t("addUrl.routingDefault", {
                    dir: routingPreview?.targetDir ?? effectiveSaveDir,
                  })}
            </span>
          </div>
          <Switch
            aria-label={t("addUrl.applyRoutingLabel")}
            isSelected={applyRouting}
            onChange={(checked) => {
              setApplyRouting(checked);
              if (checked) setSaveDirOverride(null);
            }}
          />
        </div>

        {/* More Options Expandable */}
        <div className="flex flex-col gap-gutter-md pt-gutter-sm border-t border-dd-border">
          <div>
            <Button
              variant="ghost"
              onPress={() => setShowMoreOptions((prev) => !prev)}
            >
              <IconExpandMore
                aria-hidden="true"
                className={`w-4 h-4 transition-transform duration-150 ${
                  showMoreOptions ? "rotate-180" : ""
                }`}
              />
              <span>{t("addUrl.moreOptions")}</span>
            </Button>
          </div>

          {showMoreOptions ? (
            <div className="grid grid-cols-1 md:grid-cols-2 gap-gutter-md p-gutter-md rounded-lg bg-dd-surface-low border border-dd-border">
              {mode === "single" ? (
                <TextField
                  label={t("addUrl.filenameLabel")}
                  value={filenameOverride}
                  onChange={setFilenameOverride}
                  placeholder={probeMeta?.filename ?? effectiveFilename}
                />
              ) : null}
              <TextField
                label={t("addUrl.expectedShaLabel")}
                mono
                value={expectedSha256}
                onChange={setExpectedSha256}
              />
              <TextField
                label={t("addUrl.referrerLabel")}
                mono
                value={referrer}
                onChange={setReferrer}
              />
              <TextField
                label={t("addUrl.userAgentLabel")}
                value={userAgent}
                onChange={setUserAgent}
              />
              <TextField
                label={t("addUrl.authUserLabel")}
                value={basicAuthUsername}
                onChange={setBasicAuthUsername}
              />
              <TextField
                label={t("addUrl.authPassLabel")}
                type="password"
                value={basicAuthPassword}
                onChange={setBasicAuthPassword}
              />
              <div className="flex flex-col gap-gutter-xs">
                <NumberStepper
                  label={t("addUrl.connectionsLabel")}
                  minValue={1}
                  maxValue={32}
                  value={maxConnections}
                  onChange={setMaxConnections}
                />
                {maxConnections > settings.totalConnections ? (
                  <span className="font-body text-body-sm text-dd-warning">
                    {t("addUrl.connectionsCappedByGlobal", {
                      total: settings.totalConnections,
                    })}
                  </span>
                ) : null}
              </div>
              <NumberStepper
                label={t("addUrl.priorityLabel")}
                minValue={-10}
                maxValue={10}
                value={priority}
                onChange={setPriority}
              />
            </div>
          ) : null}
        </div>
      </div>
    </Dialog>
  );
}
