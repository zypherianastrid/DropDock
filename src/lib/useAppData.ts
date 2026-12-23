import { useEffect } from "react";
import { useShallow } from "zustand/react/shallow";
import { useAppStore } from "../stores/appStore";

export function useInitializeAppData() {
  const initialize = useAppStore((s) => s.initialize);
  useEffect(() => {
    void initialize();
  }, [initialize]);
}

export function useAppLibraries() {
  return useAppStore(
    useShallow((s) => ({
      libraries: s.libraries,
      activeLibraryId: s.activeLibraryId,
      activeLibrary:
        s.libraries.find((l) => l.id === s.activeLibraryId) ?? s.libraries[0],
      selectLibrary: s.selectLibrary,
      createLibrary: s.createLibrary,
      updateLibrary: s.updateLibrary,
      deleteLibrary: s.deleteLibrary,
    })),
  );
}

export function useAppSettings() {
  return useAppStore(
    useShallow((s) => ({
      settings: s.settings,
      updateSettings: s.updateSettings,
      exportSettingsJson: s.exportSettingsJson,
      importSettingsJson: s.importSettingsJson,
      resetSettings: s.resetSettings,
      pickFolder: s.pickFolder,
    })),
  );
}

export function useRoutingRules() {
  return useAppStore(
    useShallow((s) => ({
      rules: s.rules,
      refreshRules: s.refreshRules,
      upsertRule: s.upsertRule,
      deleteRule: s.deleteRule,
      reorderRules: s.reorderRules,
      restoreBuiltinRules: s.restoreBuiltinRules,
      exportRulesJson: s.exportRulesJson,
      importRulesJson: s.importRulesJson,
      pickFolder: s.pickFolder,
    })),
  );
}

export function useCacheStats() {
  return useAppStore(
    useShallow((s) => ({
      cacheStats: s.cacheStats,
      refreshCacheStats: s.refreshCacheStats,
      clearTempCache: s.clearTempCache,
    })),
  );
}

export function useAppStorage() {
  return useAppStore(
    useShallow((s) => ({
      storageInfo: s.storageInfo,
      storageChecked: s.storageChecked,
      aggregateSpeedBytesPerSec: s.aggregateSpeedBytesPerSec,
      aggregateSpeedHistory: s.aggregateSpeedHistory,
      activeConnections: s.activeConnections,
      adaptiveThrottleActive: s.adaptiveThrottleActive,
      settings: s.settings,
      updateSettings: s.updateSettings,
    })),
  );
}

export function useDownloadCounts() {
  return useAppStore(
    useShallow((s) => {
      const downloads = s.downloads;
      let paused = 0;
      let completed = 0;
      let scheduled = 0;
      let documents = 0;
      let media = 0;
      let applications = 0;
      let compressed = 0;
      let others = 0;

      for (const item of downloads) {
        if (item.status === "paused") paused += 1;
        else if (item.status === "completed") completed += 1;
        else if (item.status === "scheduled") scheduled += 1;

        if (item.category === "documents") documents += 1;
        else if (item.category === "media") media += 1;
        else if (item.category === "applications") applications += 1;
        else if (item.category === "compressed") compressed += 1;
        else others += 1;
      }

      return {
        all: downloads.length,
        active: s.activeCount,
        paused,
        completed,
        scheduled,
        documents,
        media,
        applications,
        compressed,
        others,
      };
    }),
  );
}

export function useAppSearch() {
  return useAppStore(
    useShallow((s) => ({
      searchQuery: s.searchQuery,
      setSearchQuery: s.setSearchQuery,
    })),
  );
}

export function useDownloadsData() {
  return useAppStore(
    useShallow((s) => ({
      initialized: s.initialized,
      lastError: s.lastError,
      downloads: s.downloads,
      activeCount: s.activeCount,
      activeConnections: s.activeConnections,
      aggregateSpeedBytesPerSec: s.aggregateSpeedBytesPerSec,
      aggregateSpeedHistory: s.aggregateSpeedHistory,
      downloadSpeedHistory: s.downloadSpeedHistory,
      torrentStats: s.torrentStats,
      adaptiveThrottleActive: s.adaptiveThrottleActive,
      settings: s.settings,
      updateSettings: s.updateSettings,
      refreshSnapshot: s.refreshSnapshot,
      startTorrent: s.startTorrent,
      probeTorrent: s.probeTorrent,
      pickTorrentFile: s.pickTorrentFile,
      updateTorrentFiles: s.updateTorrentFiles,
      exportHistoryReport: s.exportHistoryReport,
      pauseDownload: s.pauseDownload,
      resumeDownload: s.resumeDownload,
      pauseDownloads: s.pauseDownloads,
      resumeDownloads: s.resumeDownloads,
      pauseAllDownloads: s.pauseAllDownloads,
      resumeAllDownloads: s.resumeAllDownloads,
      startQueueNow: s.startQueueNow,
      removeDownloads: s.removeDownloads,
      clearPausedDownloads: s.clearPausedDownloads,
      clearCompletedDownloads: s.clearCompletedDownloads,
      redownloadItem: s.redownloadItem,
      refreshDownloadUrl: s.refreshDownloadUrl,
      verifyChecksum: s.verifyChecksum,
      verifyArchive: s.verifyArchive,
      setDownloadPriority: s.setDownloadPriority,
      setDownloadSpeedLimit: s.setDownloadSpeedLimit,
      downloadSpeedLimits: s.downloadSpeedLimits,
      openDownloadFile: s.openDownloadFile,
      openDownloadFolder: s.openDownloadFolder,
      getDownloadDetail: s.getDownloadDetail,
    })),
  );
}
