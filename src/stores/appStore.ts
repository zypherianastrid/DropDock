import { create } from "zustand";
import {
  normalizeLocale,
  type SupportedLocale,
  setAppLocale,
} from "../app/i18n";
import { applyThemePreference } from "../app/theme";
import type {
  AppSettings_Serialize,
  ArchiveVerifyReport,
  CacheStats,
  Category,
  ChecksumAlgorithm,
  ChecksumReport_Serialize,
  CreateLibraryInput,
  DetectedDownloadPayload_Serialize,
  DownloadDetail_Serialize,
  DownloadItem_Serialize,
  EngineSnapshot_Serialize,
  EnqueueDownloadInput_Deserialize,
  EnqueueTorrentInput_Deserialize,
  GrabPageResult_Serialize,
  HistoryExportFormat,
  Library,
  PowerCountdownState,
  ProbeMetadata_Serialize,
  ProbeTorrentInput_Deserialize,
  RequestHeaders_Deserialize,
  RoutingDecision_Serialize,
  RoutingRule_Deserialize,
  RoutingRule_Serialize,
  StorageInfo,
  TorrentFileEntry,
  TorrentLiveStats,
  TorrentProbeMetadata,
  UpdateLibraryInput,
} from "../lib/bindings";
import {
  ipcAcceptDetectedDownload,
  ipcCancelPowerCountdown,
  ipcClearCompletedDownloads,
  ipcClearPausedDownloads,
  ipcCreateLibrary,
  ipcDeleteLibrary,
  ipcDeleteRule,
  ipcDismissMiniWindow,
  ipcExportHistoryReport,
  ipcExportRules,
  ipcExportSettings,
  ipcGetDownloadDetail,
  ipcGetPendingDetectedDownload,
  ipcGetSettings,
  ipcGetSnapshot,
  ipcGetTempCacheStats,
  ipcGrabPageLinks,
  ipcImportRules,
  ipcImportSettings,
  ipcListRules,
  ipcOpenDetectedMiniWindow,
  ipcOpenDownloadFile,
  ipcOpenDownloadFolder,
  ipcOpenDownloadInMain,
  ipcParseUrlsBatch,
  ipcPauseAllDownloads,
  ipcPauseDownload,
  ipcPauseDownloads,
  ipcPickFolder,
  ipcPickTorrentFile,
  ipcProbeDownloadUrl,
  ipcProbeTorrent,
  ipcPurgeTempCache,
  ipcRedownloadItem,
  ipcDetectGalleryDl,
  ipcDetectMediaTools,
  ipcGetDownloadPreviewInfo,
  ipcPreviewRssFeed,
  ipcProbeImageGalleryUrl,
  ipcProbeMediaUrl,
  ipcRefreshDownloadUrl,
  ipcStartMediaDownload,
  ipcStartTorrentViaDebrid,
  ipcSyncRssFeeds,
  ipcUpdateDownloadBrowserMode,
  ipcUpdateDownloadMirrors,
  ipcUpdateDownloadProxy,
  ipcRemoveDownloads,
  ipcReorderRules,
  ipcResetSettings,
  ipcResolveRoutingPreview,
  ipcRestoreBuiltinRules,
  ipcResumeAllDownloads,
  ipcResumeDownload,
  ipcResumeDownloads,
  ipcSaveExtensionRule,
  ipcSaveTextExportFile,
  ipcScheduleDownload,
  ipcSetActiveLibrary,
  ipcSetDownloadPriority,
  ipcSetDownloadSpeedLimit,
  ipcStartDownload,
  ipcStartQueueNow,
  ipcStartTorrent,
  ipcUpdateDownloadDestination,
  ipcUpdateLibrary,
  ipcUpdateSettings,
  ipcUpdateTorrentFiles,
  ipcUpsertRule,
  ipcVerifyDownloadArchive,
  ipcVerifyDownloadChecksum,
  subscribeSnapshot,
} from "../lib/ipc";
import { fetchStorageInfo } from "../lib/tauri";

const INITIAL_SETTINGS: AppSettings_Serialize = {
  activeLibraryId: "default",
  startAtLogin: false,
  runInBackground: true,
  automaticUpdates: true,
  clipboardMonitoring: true,
  defaultDownloadBehavior: "askEachTime",
  askWhereToSave: false,
  desktopNotifications: true,
  playSoundOnComplete: true,
  theme: "system",
  language: "en-US",
  showSpeedInTray: true,
  speedLimitKbps: null,
  adaptiveThrottling: false,
  adaptiveThrottlePercent: 25,
  connectionsPerDownload: 8,
  simultaneousDownloads: 3,
  totalConnections: 24,
  autoRetryFailedSegments: true,
  proxyMode: "system",
  proxyHost: "",
  proxyPort: 8080,
  proxyUsername: null,
  proxyPassword: null,
  browserMode: false,
  siteNetworkRules: [],
  scheduleWindowEnabled: true,
  scheduleStartTime: "00:00",
  scheduleStopTime: "06:00",
  scheduleActiveDays: ["mon", "tue", "wed", "thu", "fri", "sat", "sun"],
  onQueueCompletion: "doNothing",
  pauseOnBatteryPower: false,
  interceptBrowserDownloads: true,
  minimumInterceptSizeKb: 1024,
  autoVerifySha256: true,
  tempCachePath: "",
  torrentSeedAfterComplete: false,
  torrentUploadLimitKbps: null,
  autoExtractArchives: false,
  autoScanDefender: false,
  torrentRssFeeds: [],
  torrentSequentialDefault: false,
  torrentCustomTrackers: [],
  torrentUsePublicTrackers: true,
  torrentIpBlocklist: [],
  torrentSeedRatioLimitPercent: null,
  torrentPauseOnMetered: false,
  debridProvider: "none",
  debridApiKey: null,
  mcpEnabled: false,
  softwareRendering: false,
  huggingfaceToken: null,
  huggingfaceMirror: "https://huggingface.co",
  mediaSponsorblockEnabled: false,
  mediaEmbedChapters: true,
  webhookEnabled: false,
  webhookUrl: "",
  webhookSecret: null,
  virtualizedDownloadsList: false,
};

export interface AppStoreState {
  initialized: boolean;
  libraries: Library[];
  activeLibraryId: string;
  downloads: DownloadItem_Serialize[];
  aggregateSpeedBytesPerSec: number;
  activeConnections: number;
  activeCount: number;
  adaptiveThrottleActive: boolean;
  powerCountdown: PowerCountdownState | null;
  torrentStats: Record<string, TorrentLiveStats>;
  aggregateSpeedHistory: number[];
  downloadSpeedHistory: Record<string, number[]>;
  downloadSpeedLimits: Record<string, number | null>;
  settings: AppSettings_Serialize;
  rules: RoutingRule_Serialize[];
  cacheStats: CacheStats | null;
  storageInfo: StorageInfo | null;
  storageChecked: boolean;
  searchQuery: string;
  lastBrowseRoute: string;
  addModalOpen: boolean;
  addModalInitialUrls: string[];
  addModalInitialSchedule: boolean;
  lastError: string | null;

  initialize: () => Promise<void>;
  applySnapshot: (snapshot: EngineSnapshot_Serialize) => void;
  setSearchQuery: (query: string) => void;
  setLastBrowseRoute: (route: string) => void;
  openAddModal: (initialUrls?: string[], schedule?: boolean) => void;
  closeAddModal: () => void;
  probeDownloadUrl: (
    url: string,
    headers?: RequestHeaders_Deserialize | null,
  ) => Promise<ProbeMetadata_Serialize>;
  resolveRoutingPreview: (
    libraryId: string,
    url: string,
    filename: string,
    totalBytes: number | null,
    mimeType: string | null,
  ) => Promise<RoutingDecision_Serialize>;
  startDownload: (
    input: EnqueueDownloadInput_Deserialize,
  ) => Promise<DownloadItem_Serialize>;
  pickTorrentFile: () => Promise<string | null>;
  probeTorrent: (
    input: ProbeTorrentInput_Deserialize,
  ) => Promise<TorrentProbeMetadata>;
  startTorrent: (
    input: EnqueueTorrentInput_Deserialize,
  ) => Promise<DownloadItem_Serialize>;
  updateTorrentFiles: (
    id: string,
    selectedIndices: number[],
  ) => Promise<TorrentFileEntry[]>;
  exportHistoryReport: (
    format: HistoryExportFormat,
  ) => Promise<{ content: string; savedPath: string | null }>;
  pickFolder: (initialDir?: string | null) => Promise<string | null>;
  parseUrlsBatch: (rawText: string) => Promise<string[]>;
  saveExtensionRule: (
    filename: string,
    category: Category,
    targetDir: string,
  ) => Promise<RoutingRule_Serialize | null>;
  getPendingDetectedDownload: () => Promise<DetectedDownloadPayload_Serialize | null>;
  openDetectedMiniWindow: (url: string) => Promise<void>;
  dismissMiniWindow: () => Promise<void>;
  acceptDetectedDownload: (
    input: EnqueueDownloadInput_Deserialize,
    rememberExtension: boolean,
  ) => Promise<DownloadItem_Serialize>;
  refreshStorage: (pathOverride?: string) => Promise<void>;
  refreshSnapshot: () => Promise<void>;
  pauseDownload: (id: string) => Promise<void>;
  resumeDownload: (id: string) => Promise<void>;
  scheduleDownload: (
    id: string,
    scheduledFor?: number | null,
  ) => Promise<DownloadItem_Serialize>;
  grabPageLinks: (
    url: string,
    depth?: number,
    maxPages?: number | null,
  ) => Promise<GrabPageResult_Serialize>;
  pauseDownloads: (ids: string[]) => Promise<void>;
  resumeDownloads: (ids: string[]) => Promise<void>;
  pauseAllDownloads: () => Promise<void>;
  resumeAllDownloads: () => Promise<void>;
  startQueueNow: () => Promise<void>;
  removeDownloads: (
    ids: string[],
    deleteFiles: boolean,
    moveToRecycleBin: boolean,
  ) => Promise<number>;
  clearPausedDownloads: () => Promise<number>;
  clearCompletedDownloads: () => Promise<number>;
  redownloadItem: (id: string) => Promise<DownloadItem_Serialize>;
  detectGalleryDl: () => Promise<import("../lib/bindings").GalleryToolsStatus>;
  probeImageGalleryUrl: (
    url: string,
    useGalleryDl?: boolean,
    cookiesFromBrowser?: string | null,
  ) => Promise<import("../lib/bindings").GalleryProbeResult>;
  detectMediaTools: () => Promise<import("../lib/bindings").MediaToolsStatus>;
  probeMediaUrl: (
    url: string,
    cookiesFromBrowser?: string | null,
  ) => Promise<import("../lib/bindings").MediaProbeResult>;
  startMediaDownload: (
    input: import("../lib/bindings").MediaDownloadInput,
  ) => Promise<DownloadItem_Serialize>;
  getDownloadPreviewInfo: (
    id: string,
  ) => Promise<import("../lib/bindings").DownloadPreviewInfo>;
  previewRssFeed: (
    feed: import("../lib/bindings").TorrentRssFeed,
  ) => Promise<import("../lib/bindings").RssFeedEntry[]>;
  syncRssFeeds: () => Promise<number>;
  startTorrentViaDebrid: (
    libraryId: string,
    magnetUrl: string,
    saveDir: string,
  ) => Promise<DownloadItem_Serialize[]>;
  refreshDownloadUrl: (
    id: string,
    newUrl: string,
    resumeNow?: boolean,
  ) => Promise<DownloadItem_Serialize>;
  updateDownloadProxy: (
    id: string,
    proxyOverride: import("../lib/bindings").ProxyOverride | null,
  ) => Promise<DownloadItem_Serialize>;
  updateDownloadMirrors: (
    id: string,
    mirrorUrls: string[],
  ) => Promise<DownloadItem_Serialize>;
  updateDownloadBrowserMode: (
    id: string,
    browserMode: boolean,
  ) => Promise<DownloadItem_Serialize>;
  verifyChecksum: (
    id: string,
    algorithm: ChecksumAlgorithm,
    expected: string | null,
  ) => Promise<ChecksumReport_Serialize>;
  verifyArchive: (id: string) => Promise<ArchiveVerifyReport>;
  setDownloadPriority: (id: string, priority: number) => Promise<void>;
  setDownloadSpeedLimit: (
    id: string,
    limitKbps: number | null,
  ) => Promise<void>;
  cancelPowerCountdown: () => Promise<boolean>;
  openDownloadFile: (id: string) => Promise<void>;
  openDownloadFolder: (opts: {
    id?: string | null;
    category?: Category | null;
  }) => Promise<void>;
  openDownloadInMain: (id?: string | null) => Promise<void>;
  updateDownloadDestination: (
    id: string,
    category: Category,
    saveDir: string,
  ) => Promise<DownloadItem_Serialize>;
  getDownloadDetail: (id: string) => Promise<DownloadDetail_Serialize | null>;
  selectLibrary: (id: string) => Promise<void>;
  createLibrary: (input: CreateLibraryInput) => Promise<Library>;
  updateLibrary: (input: UpdateLibraryInput) => Promise<Library>;
  deleteLibrary: (id: string) => Promise<void>;
  updateSettings: (
    patch: Partial<AppSettings_Serialize>,
  ) => Promise<AppSettings_Serialize>;
  exportSettingsJson: () => Promise<string>;
  importSettingsJson: (rawJson: string) => Promise<AppSettings_Serialize>;
  resetSettings: () => Promise<AppSettings_Serialize>;
  refreshRules: () => Promise<RoutingRule_Serialize[]>;
  upsertRule: (rule: RoutingRule_Deserialize) => Promise<RoutingRule_Serialize>;
  deleteRule: (id: string) => Promise<void>;
  reorderRules: (orderedIds: string[]) => Promise<RoutingRule_Serialize[]>;
  restoreBuiltinRules: () => Promise<RoutingRule_Serialize[]>;
  exportRulesJson: () => Promise<string>;
  importRulesJson: (rawJson: string) => Promise<RoutingRule_Serialize[]>;
  refreshCacheStats: () => Promise<CacheStats | null>;
  clearTempCache: () => Promise<CacheStats>;
}

let initInFlight: Promise<void> | null = null;

function syncClientUiPreferences(settings: AppSettings_Serialize) {
  applyThemePreference(settings.theme);
  const targetLocale: SupportedLocale = normalizeLocale(settings.language);
  void setAppLocale(targetLocale);
}

export const useAppStore = create<AppStoreState>((set, get) => ({
  initialized: false,
  libraries: [
    {
      id: "default",
      name: "Personal Downloads",
      rootDir: "",
      isDefault: true,
      createdAt: 0,
      updatedAt: 0,
    },
  ],
  activeLibraryId: "default",
  downloads: [],
  aggregateSpeedBytesPerSec: 0,
  activeConnections: 0,
  activeCount: 0,
  adaptiveThrottleActive: false,
  powerCountdown: null,
  torrentStats: {},
  aggregateSpeedHistory: [],
  downloadSpeedHistory: {},
  downloadSpeedLimits: {},
  settings: INITIAL_SETTINGS,
  rules: [],
  cacheStats: null,
  storageInfo: null,
  storageChecked: false,
  searchQuery: "",
  lastBrowseRoute: "/active",
  addModalOpen: false,
  addModalInitialUrls: [],
  addModalInitialSchedule: false,
  lastError: null,

  setSearchQuery: (query) => {
    set({ searchQuery: query });
  },

  setLastBrowseRoute: (route) => {
    set({ lastBrowseRoute: route });
  },

  openAddModal: (initialUrls = [], schedule = false) => {
    set({
      addModalOpen: true,
      addModalInitialUrls: initialUrls,
      addModalInitialSchedule: schedule,
    });
  },

  closeAddModal: () => {
    set({
      addModalOpen: false,
      addModalInitialUrls: [],
      addModalInitialSchedule: false,
    });
  },

  probeDownloadUrl: async (url, headers) => ipcProbeDownloadUrl(url, headers),

  resolveRoutingPreview: async (
    libraryId,
    url,
    filename,
    totalBytes,
    mimeType,
  ) => ipcResolveRoutingPreview(libraryId, url, filename, totalBytes, mimeType),

  startDownload: async (input) => {
    const created = await ipcStartDownload(input);
    await get().refreshSnapshot();
    return created;
  },

  pickTorrentFile: async () => ipcPickTorrentFile(),

  probeTorrent: async (input) => ipcProbeTorrent(input),

  startTorrent: async (input) => {
    const created = await ipcStartTorrent(input);
    await get().refreshSnapshot();
    return created;
  },

  updateTorrentFiles: async (id, selectedIndices) => {
    const updated = await ipcUpdateTorrentFiles(id, selectedIndices);
    await get().refreshSnapshot();
    return updated;
  },

  exportHistoryReport: async (format) => {
    const libraryId = get().activeLibraryId ?? null;
    const content = await ipcExportHistoryReport(libraryId, format);
    const stamp = new Date().toISOString().slice(0, 10);
    const defaultFilename = `dropdock-history-${stamp}.${format}`;
    const savedPath = await ipcSaveTextExportFile(
      defaultFilename,
      content,
      format,
    );
    return { content, savedPath };
  },

  pickFolder: async (initialDir = null) => ipcPickFolder(initialDir),

  parseUrlsBatch: async (rawText) => ipcParseUrlsBatch(rawText),

  saveExtensionRule: async (filename, category, targetDir) =>
    ipcSaveExtensionRule(filename, category, targetDir),

  getPendingDetectedDownload: async () => ipcGetPendingDetectedDownload(),

  openDetectedMiniWindow: async (url) => ipcOpenDetectedMiniWindow(url),

  dismissMiniWindow: async () => ipcDismissMiniWindow(),

  acceptDetectedDownload: async (input, rememberExtension) => {
    const created = await ipcAcceptDetectedDownload(input, rememberExtension);
    await get().refreshSnapshot();
    return created;
  },

  refreshSnapshot: async () => {
    const snapshot = await ipcGetSnapshot();
    get().applySnapshot(snapshot);
  },

  pauseDownload: async (id) => {
    await ipcPauseDownload(id);
    await get().refreshSnapshot();
  },

  resumeDownload: async (id) => {
    await ipcResumeDownload(id);
    await get().refreshSnapshot();
  },
  scheduleDownload: async (id, scheduledFor) => {
    const updated = await ipcScheduleDownload(id, scheduledFor);
    await get().refreshSnapshot();
    return updated;
  },
  grabPageLinks: async (url, depth = 1, maxPages = 8) => {
    return ipcGrabPageLinks(url, depth, maxPages);
  },

  pauseDownloads: async (ids) => {
    await ipcPauseDownloads(ids);
    await get().refreshSnapshot();
  },

  resumeDownloads: async (ids) => {
    await ipcResumeDownloads(ids);
    await get().refreshSnapshot();
  },

  pauseAllDownloads: async () => {
    await ipcPauseAllDownloads();
    await get().refreshSnapshot();
  },

  resumeAllDownloads: async () => {
    await ipcResumeAllDownloads();
    await get().refreshSnapshot();
  },

  startQueueNow: async () => {
    await ipcStartQueueNow();
    await get().refreshSnapshot();
  },

  removeDownloads: async (ids, deleteFiles, moveToRecycleBin) => {
    const count = await ipcRemoveDownloads(ids, deleteFiles, moveToRecycleBin);
    await get().refreshSnapshot();
    return count;
  },

  clearPausedDownloads: async () => {
    const count = await ipcClearPausedDownloads(get().activeLibraryId);
    await get().refreshSnapshot();
    return count;
  },

  clearCompletedDownloads: async () => {
    const count = await ipcClearCompletedDownloads(get().activeLibraryId);
    await get().refreshSnapshot();
    return count;
  },

  redownloadItem: async (id) => {
    const created = await ipcRedownloadItem(id);
    await get().refreshSnapshot();
    return created;
  },

  detectGalleryDl: () => ipcDetectGalleryDl(),
  probeImageGalleryUrl: (url, useGalleryDl = true, cookiesFromBrowser = null) =>
    ipcProbeImageGalleryUrl(url, useGalleryDl, cookiesFromBrowser),
  detectMediaTools: () => ipcDetectMediaTools(),
  probeMediaUrl: (url, cookiesFromBrowser = null) =>
    ipcProbeMediaUrl(url, cookiesFromBrowser),
  startMediaDownload: async (input) => {
    const created = await ipcStartMediaDownload(input);
    await get().refreshSnapshot();
    return created;
  },
  getDownloadPreviewInfo: (id) => ipcGetDownloadPreviewInfo(id),
  previewRssFeed: (feed) => ipcPreviewRssFeed(feed),
  syncRssFeeds: async () => {
    const count = await ipcSyncRssFeeds();
    await get().refreshSnapshot();
    return count;
  },
  startTorrentViaDebrid: async (libraryId, magnetUrl, saveDir) => {
    const items = await ipcStartTorrentViaDebrid(libraryId, magnetUrl, saveDir);
    await get().refreshSnapshot();
    return items;
  },
  refreshDownloadUrl: async (id, newUrl, resumeNow = true) => {
    const updated = await ipcRefreshDownloadUrl(id, newUrl, resumeNow);
    await get().refreshSnapshot();
    return updated;
  },
  updateDownloadProxy: async (id, proxyOverride) => {
    const updated = await ipcUpdateDownloadProxy(id, proxyOverride);
    await get().refreshSnapshot();
    return updated;
  },
  updateDownloadMirrors: async (id, mirrorUrls) => {
    const updated = await ipcUpdateDownloadMirrors(id, mirrorUrls);
    await get().refreshSnapshot();
    return updated;
  },
  updateDownloadBrowserMode: async (id, browserMode) => {
    const updated = await ipcUpdateDownloadBrowserMode(id, browserMode);
    await get().refreshSnapshot();
    return updated;
  },

  verifyChecksum: async (id, algorithm, expected) => {
    const report = await ipcVerifyDownloadChecksum(id, algorithm, expected);
    await get().refreshSnapshot();
    return report;
  },

  verifyArchive: async (id) => {
    const report = await ipcVerifyDownloadArchive(id);
    await get().refreshSnapshot();
    return report;
  },

  setDownloadPriority: async (id, priority) => {
    await ipcSetDownloadPriority(id, priority);
    await get().refreshSnapshot();
  },

  setDownloadSpeedLimit: async (id, limitKbps) => {
    await ipcSetDownloadSpeedLimit(id, limitKbps);
    set((state) => ({
      downloadSpeedLimits: {
        ...state.downloadSpeedLimits,
        [id]: limitKbps,
      },
    }));
  },

  cancelPowerCountdown: async () => {
    const cancelled = await ipcCancelPowerCountdown();
    set({ powerCountdown: null });
    await get().refreshSnapshot();
    return cancelled;
  },

  openDownloadFile: async (id) => {
    await ipcOpenDownloadFile(id);
  },

  openDownloadFolder: async (opts) => {
    await ipcOpenDownloadFolder({
      ...opts,
      libraryId: get().activeLibraryId,
    });
  },

  openDownloadInMain: async (id) => {
    await ipcOpenDownloadInMain(id);
  },

  updateDownloadDestination: async (id, category, saveDir) => {
    const updated = await ipcUpdateDownloadDestination(id, category, saveDir);
    set((state) => ({
      downloads: state.downloads.map((d) => (d.id === id ? updated : d)),
    }));
    await get().refreshSnapshot();
    return updated;
  },

  getDownloadDetail: async (id) => ipcGetDownloadDetail(id),

  applySnapshot: (snapshot) => {
    set((prev) => {
      const nextAggregateHistory =
        snapshot.activeCount > 0 || snapshot.aggregateSpeedBytesPerSec > 0
          ? [
              ...prev.aggregateSpeedHistory,
              snapshot.aggregateSpeedBytesPerSec,
            ].slice(-60)
          : prev.aggregateSpeedHistory;

      const activeIds = new Set(snapshot.downloads.map((d) => d.id));
      let historyChanged = false;
      const nextDownloadHistory: Record<string, number[]> = {};
      for (const [id, series] of Object.entries(prev.downloadSpeedHistory)) {
        if (activeIds.has(id)) {
          nextDownloadHistory[id] = series;
        } else {
          historyChanged = true;
        }
      }
      for (const item of snapshot.downloads) {
        const isMoving =
          item.status === "downloading" ||
          item.status === "probing" ||
          item.status === "queued" ||
          item.status === "finalizing" ||
          item.status === "verifying";
        if (isMoving || item.speedBytesPerSec > 0) {
          const existing = nextDownloadHistory[item.id] ?? [];
          nextDownloadHistory[item.id] = [
            ...existing,
            item.speedBytesPerSec,
          ].slice(-60);
          historyChanged = true;
        }
      }
      const finalDownloadHistory = historyChanged
        ? nextDownloadHistory
        : prev.downloadSpeedHistory;

      return {
        libraries: snapshot.libraries,
        activeLibraryId: snapshot.activeLibraryId,
        downloads: snapshot.downloads,
        aggregateSpeedBytesPerSec: snapshot.aggregateSpeedBytesPerSec,
        activeConnections: snapshot.activeConnections,
        activeCount: snapshot.activeCount,
        adaptiveThrottleActive: snapshot.adaptiveThrottleActive,
        powerCountdown: snapshot.powerCountdown,
        torrentStats: snapshot.torrentStats ?? {},
        aggregateSpeedHistory: nextAggregateHistory,
        downloadSpeedHistory: finalDownloadHistory,
      };
    });
  },

  refreshStorage: async (pathOverride) => {
    try {
      const state = get();
      const activeLib = state.libraries.find(
        (l) => l.id === state.activeLibraryId,
      );
      const target = pathOverride ?? (activeLib?.rootDir || undefined);
      const info = await fetchStorageInfo(target);
      set({ storageInfo: info, storageChecked: true });
    } catch {
      set({ storageChecked: true });
    }
  },

  initialize: async () => {
    if (get().initialized) return;
    if (initInFlight) return initInFlight;

    initInFlight = (async () => {
      try {
        const [snapshot, settings, rules] = await Promise.all([
          subscribeSnapshot((next) => {
            get().applySnapshot(next);
          }),
          ipcGetSettings(),
          ipcListRules(),
        ]);

        get().applySnapshot(snapshot);
        set({
          settings,
          rules,
          initialized: true,
          lastError: null,
        });
        syncClientUiPreferences(settings);
        await Promise.all([get().refreshStorage(), get().refreshCacheStats()]);
      } catch (err) {
        set({
          initialized: true,
          lastError: err instanceof Error ? err.message : String(err),
        });
      } finally {
        initInFlight = null;
      }
    })();

    return initInFlight;
  },

  selectLibrary: async (id) => {
    const nextSettings = await ipcSetActiveLibrary(id);
    const snapshot = await ipcGetSnapshot();
    get().applySnapshot(snapshot);
    set({ settings: nextSettings, lastError: null });
    await get().refreshStorage();
  },

  createLibrary: async (input) => {
    const created = await ipcCreateLibrary(input);
    const snapshot = await ipcGetSnapshot();
    get().applySnapshot(snapshot);
    return created;
  },

  updateLibrary: async (input) => {
    const updated = await ipcUpdateLibrary(input);
    const snapshot = await ipcGetSnapshot();
    get().applySnapshot(snapshot);
    await get().refreshStorage();
    return updated;
  },

  deleteLibrary: async (id) => {
    await ipcDeleteLibrary(id);
    const [snapshot, nextSettings] = await Promise.all([
      ipcGetSnapshot(),
      ipcGetSettings(),
    ]);
    get().applySnapshot(snapshot);
    set({ settings: nextSettings });
    await get().refreshStorage();
  },

  updateSettings: async (patch) => {
    const merged: AppSettings_Serialize = {
      ...get().settings,
      ...patch,
    };
    set({ settings: merged, lastError: null });
    syncClientUiPreferences(merged);
    const saved = await ipcUpdateSettings(merged);
    set({ settings: saved, lastError: null });
    syncClientUiPreferences(saved);
    return saved;
  },

  exportSettingsJson: async () => ipcExportSettings(),

  importSettingsJson: async (rawJson) => {
    const imported = await ipcImportSettings(rawJson);
    const snapshot = await ipcGetSnapshot();
    get().applySnapshot(snapshot);
    set({ settings: imported, lastError: null });
    syncClientUiPreferences(imported);
    await get().refreshStorage();
    return imported;
  },

  resetSettings: async () => {
    const reset = await ipcResetSettings();
    const snapshot = await ipcGetSnapshot();
    get().applySnapshot(snapshot);
    set({ settings: reset, lastError: null });
    syncClientUiPreferences(reset);
    await get().refreshCacheStats();
    return reset;
  },

  refreshRules: async () => {
    const rules = await ipcListRules();
    set({ rules });
    return rules;
  },

  upsertRule: async (rule) => {
    const saved = await ipcUpsertRule(rule);
    const rules = await ipcListRules();
    set({ rules });
    return saved;
  },

  deleteRule: async (id) => {
    await ipcDeleteRule(id);
    const rules = await ipcListRules();
    set({ rules });
  },

  reorderRules: async (orderedIds) => {
    const rules = await ipcReorderRules(orderedIds);
    set({ rules });
    return rules;
  },

  restoreBuiltinRules: async () => {
    const rules = await ipcRestoreBuiltinRules();
    set({ rules });
    return rules;
  },

  exportRulesJson: async () => ipcExportRules(),

  importRulesJson: async (rawJson) => {
    const rules = await ipcImportRules(rawJson);
    set({ rules });
    return rules;
  },

  refreshCacheStats: async () => {
    try {
      const cacheStats = await ipcGetTempCacheStats();
      set({ cacheStats });
      return cacheStats;
    } catch {
      return null;
    }
  },

  clearTempCache: async () => {
    const cacheStats = await ipcPurgeTempCache();
    set({ cacheStats });
    return cacheStats;
  },
}));
