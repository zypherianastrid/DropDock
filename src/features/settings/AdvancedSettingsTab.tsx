import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { SupportedLocale } from "../../app/i18n";
import type {
  AppSettings_Serialize,
  CacheStats,
  HuggingFaceModelPlan,
  HuggingFaceModelSummary,
  NativeMessagingStatus,
} from "../../lib/bindings";
import { formatBytes } from "../../lib/format";
import { useAppStore } from "../../stores/appStore";
import {
  ipcGetLmStudioModelsDir,
  ipcGetNativeMessagingStatus,
  ipcListHuggingfaceModelFiles,
  ipcOpenExtensionFolder,
  ipcRepairBrowserIntegration,
  ipcSearchHuggingfaceModels,
} from "../../lib/ipc";
import {
  addToast,
  Badge,
  Button,
  Card,
  IconCleaningServicesOutline,
  IconExtensionOutline,
  IconFolderOpenOutline,
  IconKeyOutline,
  IconLink,
  IconMemory,
  IconMovieOutline,
  IconSearch,
  IconSubtitlesOutline,
  IconSyncOutline,
  IconUnarchiveOutline,
  IconVerifiedUserOutline,
  Switch,
  TextField,
} from "../../ui";
import { SettingsRow } from "./SettingsRow";

export interface AdvancedSettingsTabProps {
  settings: AppSettings_Serialize;
  currentLocale: SupportedLocale;
  cacheStats: CacheStats | null;
  onPatch: (patch: Partial<AppSettings_Serialize>) => void;
  onPickFolder: (initialDir?: string | null) => Promise<string | null>;
  onRefreshCacheStats: () => Promise<CacheStats | null>;
  onClearTempCache: () => Promise<CacheStats>;
}

export function AdvancedSettingsTab({
  settings,
  currentLocale,
  cacheStats,
  onPatch,
  onPickFolder,
  onRefreshCacheStats,
  onClearTempCache,
}: AdvancedSettingsTabProps) {
  const { t } = useTranslation();
  const startDownload = useAppStore((s) => s.startDownload);
  const activeLibraryId = useAppStore((s) => s.activeLibraryId);
  const libraries = useAppStore((s) => s.libraries);
  const [minSizeDraft, setMinSizeDraft] = useState(
    String(settings.minimumInterceptSizeKb),
  );
  const [minSizeError, setMinSizeError] = useState<string | null>(null);
  const [cachePathDraft, setCachePathDraft] = useState(settings.tempCachePath);
  const [cachePathError, setCachePathError] = useState<string | null>(null);
  const [isPurging, setIsPurging] = useState(false);
  const [nativeStatus, setNativeStatus] =
    useState<NativeMessagingStatus | null>(null);
  const [hfMirrorDraft, setHfMirrorDraft] = useState(
    settings.huggingfaceMirror || "https://huggingface.co",
  );
  const [hfTokenDraft, setHfTokenDraft] = useState(
    settings.huggingfaceToken ?? "",
  );
  const [lmStudioDir, setLmStudioDir] = useState<string | null>(null);
  const [hfQuery, setHfQuery] = useState("");
  const [hfResults, setHfResults] = useState<HuggingFaceModelSummary[]>([]);
  const [hfPlan, setHfPlan] = useState<HuggingFaceModelPlan | null>(null);
  const [hfBusy, setHfBusy] = useState(false);

  useEffect(() => {
    setMinSizeDraft(String(settings.minimumInterceptSizeKb));
  }, [settings.minimumInterceptSizeKb]);

  useEffect(() => {
    setCachePathDraft(settings.tempCachePath);
  }, [settings.tempCachePath]);

  useEffect(() => {
    setHfMirrorDraft(settings.huggingfaceMirror || "https://huggingface.co");
  }, [settings.huggingfaceMirror]);

  useEffect(() => {
    setHfTokenDraft(settings.huggingfaceToken ?? "");
  }, [settings.huggingfaceToken]);

  useEffect(() => {
    void onRefreshCacheStats();
    void ipcGetNativeMessagingStatus()
      .then(setNativeStatus)
      .catch(() => {});
    void ipcGetLmStudioModelsDir()
      .then(setLmStudioDir)
      .catch(() => {});
  }, [onRefreshCacheStats]);

  const handleSaveHfMirror = () => {
    const cleaned = hfMirrorDraft.trim().replace(/\/+$/, "");
    const next = cleaned || "https://huggingface.co";
    setHfMirrorDraft(next);
    onPatch({ huggingfaceMirror: next });
  };

  const handleSaveHfToken = () => {
    const cleaned = hfTokenDraft.trim();
    onPatch({ huggingfaceToken: cleaned || null });
  };

  const handleSearchHf = () => {
    setHfBusy(true);
    setHfPlan(null);
    void ipcSearchHuggingfaceModels(
      hfQuery.trim() || "gguf",
      8,
      hfMirrorDraft.trim() || null,
    )
      .then(setHfResults)
      .catch((err) =>
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        }),
      )
      .finally(() => setHfBusy(false));
  };

  const handleInspectHfRepo = (repoId: string) => {
    setHfBusy(true);
    void ipcListHuggingfaceModelFiles(
      repoId,
      "main",
      null,
      hfMirrorDraft.trim() || null,
    )
      .then(setHfPlan)
      .catch((err) =>
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        }),
      )
      .finally(() => setHfBusy(false));
  };

  const commitMinSize = () => {
    const parsed = Number.parseInt(minSizeDraft.trim(), 10);
    if (!Number.isFinite(parsed) || parsed < 0 || parsed > 10_485_760) {
      setMinSizeError(t("settings.advanced.minSizeError"));
      return;
    }
    setMinSizeError(null);
    onPatch({ minimumInterceptSizeKb: parsed });
  };

  const commitCachePath = (nextPath: string) => {
    const trimmed = nextPath.trim();
    if (trimmed.includes("..")) {
      setCachePathError(t("settings.advanced.cachePathError"));
      return;
    }
    setCachePathError(null);
    onPatch({ tempCachePath: trimmed });
  };

  const handleBrowseCache = () => {
    void onPickFolder(cachePathDraft || undefined).then((selected) => {
      if (selected) {
        setCachePathDraft(selected);
        commitCachePath(selected);
      }
    });
  };

  const handlePurgeCache = () => {
    setIsPurging(true);
    void onClearTempCache()
      .then((updated) => {
        const remaining = formatBytes(updated.totalBytes, currentLocale);
        addToast({
          title: t("settings.advanced.cacheClearedToast", { size: remaining }),
          tone: "success",
        });
      })
      .catch((err) => {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      })
      .finally(() => {
        setIsPurging(false);
      });
  };

  const totalFormatted = formatBytes(
    cacheStats?.totalBytes ?? 0,
    currentLocale,
  );
  const protectedBytes = Math.max(
    0,
    (cacheStats?.totalBytes ?? 0) - (cacheStats?.clearableBytes ?? 0),
  );
  const protectedFormatted = formatBytes(protectedBytes, currentLocale);

  return (
    <div className="flex flex-col gap-gutter-xl">
      <Card
        variant="outlined"
        title={t("settings.advanced.browserTitle")}
        description={t("settings.advanced.browserSubtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <SettingsRow
            icon={<IconExtensionOutline className="w-4 h-4" />}
            title={t("settings.advanced.interceptDownloads")}
            description={t("settings.advanced.interceptDownloadsDesc")}
          >
            <Switch
              aria-label={t("settings.advanced.interceptDownloads")}
              isSelected={settings.interceptBrowserDownloads}
              onChange={(interceptBrowserDownloads) =>
                onPatch({ interceptBrowserDownloads })
              }
            />
          </SettingsRow>

          <SettingsRow
            title={t("settings.advanced.minInterceptSize")}
            description={t("settings.advanced.minInterceptSizeDesc")}
          >
            <div className="flex items-start gap-gutter-sm">
              <div className="w-40">
                <TextField
                  aria-label={t("settings.advanced.minInterceptSize")}
                  value={minSizeDraft}
                  onChange={(val) => {
                    setMinSizeDraft(val);
                    setMinSizeError(null);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") commitMinSize();
                  }}
                  mono
                  inputMode="numeric"
                  errorMessage={minSizeError ?? undefined}
                  trailingElement={
                    <span className="font-mono text-mono-xs text-dd-text-muted">
                      KB
                    </span>
                  }
                />
              </div>
              <Button variant="secondary" onPress={commitMinSize}>
                {t("settings.applyAction")}
              </Button>
            </div>
          </SettingsRow>

          <SettingsRow
            icon={<IconVerifiedUserOutline className="w-4 h-4" />}
            title={t("settings.advanced.autoVerifySha256")}
            description={t("settings.advanced.autoVerifySha256Desc")}
          >
            <Switch
              aria-label={t("settings.advanced.autoVerifySha256")}
              isSelected={settings.autoVerifySha256}
              onChange={(autoVerifySha256) => onPatch({ autoVerifySha256 })}
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconUnarchiveOutline className="w-4 h-4" />}
            title={t("settings.advanced.autoExtractArchives")}
            description={t("settings.advanced.autoExtractArchivesDesc")}
          >
            <Switch
              aria-label={t("settings.advanced.autoExtractArchives")}
              isSelected={Boolean(settings.autoExtractArchives)}
              onChange={(autoExtractArchives) =>
                onPatch({ autoExtractArchives })
              }
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconVerifiedUserOutline className="w-4 h-4" />}
            title={t("settings.advanced.autoScanDefender")}
            description={t("settings.advanced.autoScanDefenderDesc")}
          >
            <Switch
              aria-label={t("settings.advanced.autoScanDefender")}
              isSelected={Boolean(settings.autoScanDefender)}
              onChange={(autoScanDefender) => onPatch({ autoScanDefender })}
            />
          </SettingsRow>

          {nativeStatus ? (
            <div className="py-gutter-md last:pb-0 flex flex-col gap-gutter-sm">
              <SettingsRow
                icon={<IconExtensionOutline className="w-4 h-4" />}
                title={t("settings.advanced.nativeHostTitle")}
                description={t("settings.advanced.nativeHostDesc", {
                  id: nativeStatus.chromiumExtensionId,
                })}
              >
                <div className="flex flex-wrap items-center gap-1.5">
                  <Badge
                    variant={
                      nativeStatus.chromeRegistered ? "success" : "warning"
                    }
                  >
                    Chrome
                  </Badge>
                  <Badge
                    variant={
                      nativeStatus.edgeRegistered ? "success" : "warning"
                    }
                  >
                    Edge
                  </Badge>
                  <Badge
                    variant={
                      nativeStatus.braveRegistered ? "success" : "warning"
                    }
                  >
                    Brave
                  </Badge>
                  <Badge
                    variant={
                      nativeStatus.firefoxRegistered ? "success" : "warning"
                    }
                  >
                    Firefox
                  </Badge>
                </div>
              </SettingsRow>

              <div className="pl-7 flex flex-col gap-gutter-sm">
                <div className="flex flex-wrap items-center gap-gutter-sm">
                  <Button
                    variant="secondary"
                    size="sm"
                    onPress={() =>
                      void ipcOpenExtensionFolder("chromium").catch((err) =>
                        addToast({
                          title:
                            err instanceof Error ? err.message : String(err),
                          tone: "error",
                        }),
                      )
                    }
                  >
                    <IconFolderOpenOutline className="w-4 h-4" />
                    <span>{t("settings.advanced.openChromiumFolder")}</span>
                  </Button>
                  <Button
                    variant="secondary"
                    size="sm"
                    onPress={() =>
                      void ipcOpenExtensionFolder("firefox").catch((err) =>
                        addToast({
                          title:
                            err instanceof Error ? err.message : String(err),
                          tone: "error",
                        }),
                      )
                    }
                  >
                    <IconFolderOpenOutline className="w-4 h-4" />
                    <span>{t("settings.advanced.openFirefoxPackage")}</span>
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    onPress={() =>
                      void ipcRepairBrowserIntegration()
                        .then((updated) => {
                          setNativeStatus(updated);
                          addToast({
                            title: t("settings.advanced.repairedToast"),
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
                    }
                  >
                    <IconSyncOutline className="w-4 h-4" />
                    <span>{t("settings.advanced.repairIntegration")}</span>
                  </Button>
                </div>
                <p className="font-body text-body-sm text-dd-text-muted">
                  {t("settings.advanced.extensionManualHint", {
                    path: nativeStatus.chromiumExtensionDir,
                  })}
                </p>
              </div>
            </div>
          ) : null}
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.advanced.storageTitle")}
        description={t("settings.advanced.storageSubtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <div className="py-gutter-md first:pt-0 flex flex-col gap-gutter-sm">
            <div className="flex items-center gap-gutter-sm">
              <IconFolderOpenOutline
                className="w-4 h-4 text-dd-text-muted shrink-0"
                aria-hidden="true"
              />
              <span className="font-label text-label-lg text-dd-text">
                {t("settings.advanced.cachePath")}
              </span>
            </div>
            <p className="font-body text-body-sm text-dd-text-muted">
              {t("settings.advanced.cachePathDesc")}
            </p>
            <div className="flex flex-wrap items-start gap-gutter-sm pt-gutter-xs">
              <div className="flex-1 min-w-[240px]">
                <TextField
                  aria-label={t("settings.advanced.cachePath")}
                  value={cachePathDraft}
                  onChange={(val) => {
                    setCachePathDraft(val);
                    setCachePathError(null);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") commitCachePath(cachePathDraft);
                  }}
                  mono
                  errorMessage={cachePathError ?? undefined}
                />
              </div>
              <Button
                variant="secondary"
                onPress={() => commitCachePath(cachePathDraft)}
              >
                {t("settings.saveAction")}
              </Button>
              <Button variant="secondary" onPress={handleBrowseCache}>
                {t("settings.advanced.browseCache")}
              </Button>
            </div>
          </div>

          <SettingsRow
            icon={<IconCleaningServicesOutline className="w-4 h-4" />}
            title={t("settings.advanced.clearCacheTitle")}
            description={t("settings.advanced.clearCacheDesc", {
              count: cacheStats?.fileCount ?? 0,
              protectedSize: protectedFormatted,
            })}
          >
            <Button
              variant="secondary"
              isDisabled={isPurging || (cacheStats?.clearableBytes ?? 0) === 0}
              onPress={handlePurgeCache}
            >
              {t("settings.advanced.clearCache", { size: totalFormatted })}
            </Button>
          </SettingsRow>
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.advanced.mediaToolsTitle")}
        description={t("settings.advanced.mediaToolsSubtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <SettingsRow
            icon={<IconMovieOutline className="w-4 h-4" />}
            title={t("settings.advanced.sponsorblockTitle")}
            description={t("settings.advanced.sponsorblockDesc")}
          >
            <Switch
              aria-label={t("settings.advanced.sponsorblockTitle")}
              isSelected={Boolean(settings.mediaSponsorblockEnabled)}
              onChange={(mediaSponsorblockEnabled) =>
                onPatch({ mediaSponsorblockEnabled })
              }
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconSubtitlesOutline className="w-4 h-4" />}
            title={t("settings.advanced.embedChaptersTitle")}
            description={t("settings.advanced.embedChaptersDesc")}
          >
            <Switch
              aria-label={t("settings.advanced.embedChaptersTitle")}
              isSelected={settings.mediaEmbedChapters !== false}
              onChange={(mediaEmbedChapters) =>
                onPatch({ mediaEmbedChapters })
              }
            />
          </SettingsRow>
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.advanced.hfTitle")}
        description={t("settings.advanced.hfSubtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <SettingsRow
            icon={<IconLink className="w-4 h-4" />}
            title={t("settings.advanced.hfMirrorLabel")}
            description={t("settings.advanced.hfMirrorDesc")}
          >
            <div className="flex items-start gap-gutter-sm">
              <div className="w-64">
                <TextField
                  aria-label={t("settings.advanced.hfMirrorLabel")}
                  value={hfMirrorDraft}
                  onChange={setHfMirrorDraft}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") handleSaveHfMirror();
                  }}
                  placeholder="https://huggingface.co"
                  mono
                />
              </div>
              <Button variant="secondary" onPress={handleSaveHfMirror}>
                {t("settings.applyAction")}
              </Button>
            </div>
          </SettingsRow>

          <SettingsRow
            icon={<IconKeyOutline className="w-4 h-4" />}
            title={t("settings.advanced.hfTokenLabel")}
            description={t("settings.advanced.hfTokenDesc")}
          >
            <div className="flex items-start gap-gutter-sm">
              <div className="w-64">
                <TextField
                  aria-label={t("settings.advanced.hfTokenLabel")}
                  type="password"
                  value={hfTokenDraft}
                  onChange={setHfTokenDraft}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") handleSaveHfToken();
                  }}
                  placeholder="hf_…"
                  mono
                />
              </div>
              <Button variant="secondary" onPress={handleSaveHfToken}>
                {t("settings.saveAction")}
              </Button>
            </div>
          </SettingsRow>

          <SettingsRow
            icon={<IconFolderOpenOutline className="w-4 h-4" />}
            title={t("settings.advanced.lmStudioLabel")}
            description={
              lmStudioDir
                ? t("settings.advanced.lmStudioDescFound")
                : t("settings.advanced.lmStudioDescMissing")
            }
          >
            <span className="font-mono text-mono-xs text-dd-text-secondary truncate max-w-[320px]">
              {lmStudioDir ?? "—"}
            </span>
          </SettingsRow>

          <div className="py-gutter-md last:pb-0 flex flex-col gap-gutter-md">
            <div className="flex flex-wrap items-center gap-gutter-sm">
              <div className="flex-1 min-w-[220px]">
                <TextField
                  aria-label={t("settings.advanced.hfSearchPlaceholder")}
                  placeholder={t("settings.advanced.hfSearchPlaceholder")}
                  leadingIcon={<IconSearch className="w-4 h-4" />}
                  value={hfQuery}
                  onChange={setHfQuery}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") handleSearchHf();
                  }}
                />
              </div>
              <Button
                variant="secondary"
                isDisabled={hfBusy}
                onPress={handleSearchHf}
              >
                <IconMemory className="w-4 h-4" />
                <span>{t("settings.advanced.hfSearchAction")}</span>
              </Button>
            </div>

            {hfResults.length > 0 ? (
              <div className="rounded-lg border border-dd-border divide-y divide-dd-border overflow-hidden">
                {hfResults.map((model) => (
                  <div
                    key={model.id}
                    className="flex items-center justify-between gap-gutter-md px-gutter-md py-gutter-sm bg-dd-surface"
                  >
                    <div className="flex flex-col min-w-0">
                      <div className="flex items-center gap-gutter-sm">
                        <span className="font-mono text-mono-sm text-dd-text truncate">
                          {model.id}
                        </span>
                        {model.gated ? (
                          <Badge variant="warning">
                            {t("settings.advanced.hfGatedBadge")}
                          </Badge>
                        ) : null}
                      </div>
                      <span className="font-body text-body-sm text-dd-text-muted tabular-nums">
                        {t("settings.advanced.hfDownloadsMeta", {
                          downloads: model.downloads.toLocaleString(
                            currentLocale,
                          ),
                          likes: model.likes.toLocaleString(currentLocale),
                        })}
                      </span>
                    </div>
                    <Button
                      variant="secondary"
                      size="sm"
                      isDisabled={hfBusy}
                      onPress={() => handleInspectHfRepo(model.id)}
                    >
                      {t("settings.advanced.hfInspectAction")}
                    </Button>
                  </div>
                ))}
              </div>
            ) : null}

            {hfPlan ? (
              <div className="rounded-lg border border-dd-border p-gutter-md flex flex-col gap-gutter-sm bg-dd-surface-low">
                <div className="flex flex-wrap items-center justify-between gap-gutter-sm">
                  <span className="font-mono text-mono-sm text-dd-text">
                    {hfPlan.repoId}
                  </span>
                  {hfPlan.ggufVariants.length > 0 ? (
                    <div className="flex flex-wrap items-center gap-gutter-xs">
                      {hfPlan.ggufVariants.map((variant) => (
                        <Badge key={variant} variant="neutral">
                          {variant}
                        </Badge>
                      ))}
                    </div>
                  ) : null}
                </div>
                <div className="flex flex-col divide-y divide-dd-border">
                  {hfPlan.files.slice(0, 6).map((file) => {
                    const baseName = file.path.split("/").pop() || file.path;
                    return (
                      <div
                        key={file.path}
                        className="flex items-center justify-between gap-gutter-md py-gutter-xs"
                      >
                        <span className="font-mono text-mono-xs text-dd-text-secondary truncate flex-1 min-w-0">
                          {file.path}
                        </span>
                        <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums shrink-0">
                          {formatBytes(file.sizeBytes ?? 0, currentLocale)}
                        </span>
                        <Button
                          variant="secondary"
                          size="sm"
                          onPress={() => {
                            const activeLib = libraries.find(
                              (l) => l.id === activeLibraryId,
                            );
                            const targetDir =
                              lmStudioDir ||
                              activeLib?.rootDir ||
                              "C:\\Users\\DropDock\\Downloads";
                            void startDownload({
                              url: file.downloadUrl,
                              libraryId: activeLibraryId || "default",
                              category: "others",
                              saveDir: targetDir,
                              filenameOverride: baseName,
                              expectedSha256: file.sha256,
                              startPaused: false,
                              scheduleForNextWindow: false,
                            })
                              .then(() =>
                                addToast({
                                  title: t("settings.advanced.hfQueuedToast", {
                                    file: baseName,
                                  }),
                                  tone: "success",
                                }),
                              )
                              .catch((err) =>
                                addToast({
                                  title:
                                    err instanceof Error
                                      ? err.message
                                      : String(err),
                                  tone: "error",
                                }),
                              );
                          }}
                        >
                          {t("settings.advanced.hfQueueAction")}
                        </Button>
                      </div>
                    );
                  })}
                </div>
              </div>
            ) : null}
          </div>
        </div>
      </Card>
    </div>
  );
}
