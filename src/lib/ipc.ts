import { Channel } from "@tauri-apps/api/core";
import {
  categorySubfolderClient,
  extractExtensionFromFilename,
  extractUrlsFromText,
  inferCategoryFromFilenameClient,
  inferFilenameFromUrlClient,
} from "../features/add-url/urlUtils";
import {
  type AppSettings_Serialize,
  type ArchiveVerifyReport,
  type BrowserId,
  type CacheStats,
  type Category,
  type ChecksumAlgorithm,
  type ChecksumReport_Serialize,
  type CreateLibraryInput,
  commands,
  type DetectedBrowserInfo_Serialize,
  type DetectedDownloadPayload_Serialize,
  type DownloadDetail_Serialize,
  type DownloadHistoryItem_Serialize,
  type DownloadItem_Serialize,
  type DownloadPreviewInfo,
  type EngineSnapshot_Serialize,
  type EnqueueDownloadInput_Deserialize,
  type EnqueueTorrentInput_Deserialize,
  type GalleryProbeResult,
  type GalleryToolsStatus,
  type DiscoveredDevice,
  type DownloadQueue,
  type GoogleDriveResolved,
  type GrabPageResult_Serialize,
  type HandoverRecord,
  type PairedDevice,
  type PairingChallenge,
  type RemoteServerStatus,
  type HistoryExportFormat,
  type HuggingFaceModelPlan,
  type HuggingFaceModelSummary,
  type InstallBrowserExtensionResult_Serialize,
  type Library,
  type McpCliInfo,
  type MediaConvertFormat,
  type MediaDownloadInput,
  type MediaProbeResult,
  type MediaToolResult,
  type MediaToolsStatus,
  type MiniWindowState_Serialize,
  type NativeMessagingStatus,
  type ProbeMetadata_Serialize,
  type ProbeTorrentInput_Deserialize,
  type ProxyOverride,
  type RequestHeaders_Deserialize,
  type RoutingDecision_Serialize,
  type RoutingRule_Deserialize,
  type RoutingRule_Serialize,
  type RssFeedEntry,
  type SegmentItem_Serialize,
  type TorrentFileEntry,
  type TorrentLiveStats,
  type TorrentProbeMetadata,
  type TorrentRssFeed,
  type UpdateCheckStatus_Serialize,
  type UpdateLibraryInput,
} from "./bindings";
import { APP_VERSION } from "./tauri";

const PREVIEW_STATE_KEY = "dropdock-preview-engine-v1";

interface PreviewEngineState {
  libraries: Library[];
  settings: AppSettings_Serialize;
  downloads: DownloadItem_Serialize[];
  segments?: Record<string, SegmentItem_Serialize[]>;
  torrentStats?: Record<string, TorrentLiveStats>;
  rules: RoutingRule_Serialize[];
  history: DownloadHistoryItem_Serialize[];
  pendingDetected?: DetectedDownloadPayload_Serialize | null;
  miniState?: MiniWindowState_Serialize | null;
  cacheBytes?: number;
  cacheFiles?: number;
}

function buildDefaultBuiltinPreviewRules(now: number): RoutingRule_Serialize[] {
  const specs: Array<
    Omit<RoutingRule_Serialize, "priority" | "createdAt" | "updatedAt">
  > = [
    {
      id: "builtin-disk-images",
      name: "Disk Images & ISOs",
      enabled: true,
      conditionType: "extension",
      pattern: ".iso,.img,.vhd,.vhdx,.dmg,.bin",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "applications",
      targetDir: "",
    },
    {
      id: "builtin-windows-installers",
      name: "Windows Installers & Tools",
      enabled: true,
      conditionType: "extension",
      pattern: ".exe,.msi,.msix,.appx,.bat,.cmd,.ps1",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "applications",
      targetDir: "",
    },
    {
      id: "builtin-mobile-packages",
      name: "Android & Mobile Packages",
      enabled: true,
      conditionType: "extension",
      pattern: ".apk,.apks,.xapk,.ipa,.aab",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "applications",
      targetDir: "",
    },
    {
      id: "builtin-archives",
      name: "Compressed Archives & Backups",
      enabled: true,
      conditionType: "extension",
      pattern: ".zip,.rar,.7z,.tar,.gz,.tgz,.bz2,.xz,.zst,.cab",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "compressed",
      targetDir: "",
    },
    {
      id: "builtin-documents",
      name: "Documents, PDFs & Spreadsheets",
      enabled: true,
      conditionType: "extension",
      pattern:
        ".pdf,.doc,.docx,.xls,.xlsx,.ppt,.pptx,.odt,.ods,.odp,.csv,.rtf,.epub",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "documents",
      targetDir: "",
    },
    {
      id: "builtin-videos",
      name: "Videos & Recordings",
      enabled: true,
      conditionType: "extension",
      pattern: ".mp4,.mkv,.mov,.avi,.webm,.flv,.wmv,.m4v,.ts",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "media",
      targetDir: "",
    },
    {
      id: "builtin-audio",
      name: "Music & Lossless Audio",
      enabled: true,
      conditionType: "extension",
      pattern: ".mp3,.flac,.wav,.aac,.ogg,.m4a,.opus,.wma",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "media",
      targetDir: "",
    },
    {
      id: "builtin-images-design",
      name: "Images, Vectors & Design Files",
      enabled: true,
      conditionType: "extension",
      pattern: ".png,.jpg,.jpeg,.webp,.gif,.svg,.psd,.fig,.ai,.tiff",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "media",
      targetDir: "",
    },
    {
      id: "builtin-fonts-subtitles",
      name: "Fonts & Video Subtitles",
      enabled: true,
      conditionType: "extension",
      pattern: ".ttf,.otf,.woff,.woff2,.srt,.ass,.vtt",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "documents",
      targetDir: "",
    },
    {
      id: "builtin-github-releases",
      name: "GitHub Releases & Artifacts",
      enabled: true,
      conditionType: "domain",
      pattern:
        "github.com,githubusercontent.com,release-assets.githubusercontent.com",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "applications",
      targetDir: "",
    },
    {
      id: "builtin-driver-mirrors",
      name: "Hardware Drivers & SDK Mirrors",
      enabled: true,
      conditionType: "domain",
      pattern: "nvidia.com,amd.com,intel.com,microsoft.com",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "applications",
      targetDir: "",
    },
    {
      id: "builtin-git-tarballs",
      name: "Source Code Release Tarballs (Regex)",
      enabled: false,
      conditionType: "urlRegex",
      pattern: "/archive/(refs/(heads|tags)/|v?\\d).*\\.(tar\\.gz|zip)$",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "compressed",
      targetDir: "",
    },
    {
      id: "builtin-media-streams",
      name: "Streaming Video & Audio MIME",
      enabled: false,
      conditionType: "mimeType",
      pattern: "video/*,audio/*,application/x-iso9660-image",
      minSizeBytes: null,
      maxSizeBytes: null,
      targetCategory: "media",
      targetDir: "",
    },
    {
      id: "builtin-large-files",
      name: "Large Downloads (>= 500 MB)",
      enabled: false,
      conditionType: "sizeRange",
      pattern: "",
      minSizeBytes: 500 * 1024 * 1024,
      maxSizeBytes: null,
      targetCategory: "others",
      targetDir: "",
    },
  ];
  return specs.map((spec, idx) => ({
    ...spec,
    priority: idx,
    createdAt: now + idx,
    updatedAt: now + idx,
  }));
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function baseDefaultPreviewSettings(): AppSettings_Serialize {
  return {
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
    tempCachePath: "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\cache",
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
    torrentPauseOnMetered: true,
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
}

function defaultPreviewSettings(): AppSettings_Serialize {
  const defaults = baseDefaultPreviewSettings();
  if (typeof window !== "undefined") {
    try {
      const storedTheme = window.localStorage.getItem("dropdock-theme");
      if (
        storedTheme === "light" ||
        storedTheme === "dark" ||
        storedTheme === "system"
      ) {
        defaults.theme = storedTheme;
      }
      const storedLocale = window.localStorage.getItem("dropdock-locale");
      const allowedLocales = [
        "en-US",
        "id-ID",
        "es-ES",
        "de-DE",
        "fr-FR",
        "pt-BR",
        "ru-RU",
        "ja-JP",
        "zh-CN",
        "ar-SA",
      ];
      if (storedLocale && allowedLocales.includes(storedLocale)) {
        defaults.language = storedLocale;
      }
    } catch {
      // Ignore storage access errors
    }
  }
  return defaults;
}

function defaultPreviewState(): PreviewEngineState {
  const now = Date.now();
  return {
    libraries: [
      {
        id: "default",
        name: "Personal Downloads",
        rootDir: "C:\\Users\\DropDock\\Downloads",
        isDefault: true,
        createdAt: now,
        updatedAt: now,
      },
    ],
    settings: defaultPreviewSettings(),
    downloads: [],
    rules: buildDefaultBuiltinPreviewRules(now),
    history: [],
  };
}

function readPreviewState(): PreviewEngineState {
  if (typeof window === "undefined") return defaultPreviewState();
  try {
    const raw = window.localStorage.getItem(PREVIEW_STATE_KEY);
    if (!raw) return defaultPreviewState();
    const parsed = JSON.parse(raw) as Partial<PreviewEngineState>;
    const defaults = defaultPreviewState();
    const libraries =
      Array.isArray(parsed.libraries) && parsed.libraries.length > 0
        ? parsed.libraries
        : defaults.libraries;
    const settings: AppSettings_Serialize = {
      ...defaults.settings,
      ...(parsed.settings ?? {}),
    };
    if (!libraries.some((lib) => lib.id === settings.activeLibraryId)) {
      settings.activeLibraryId = libraries[0]?.id ?? "default";
    }
    return {
      libraries,
      settings,
      downloads: Array.isArray(parsed.downloads) ? parsed.downloads : [],
      segments:
        parsed.segments && typeof parsed.segments === "object"
          ? parsed.segments
          : undefined,
      torrentStats:
        parsed.torrentStats && typeof parsed.torrentStats === "object"
          ? parsed.torrentStats
          : undefined,
      rules: Array.isArray(parsed.rules) ? parsed.rules : [],
      history: Array.isArray(parsed.history) ? parsed.history : [],
      pendingDetected: parsed.pendingDetected ?? null,
      miniState: parsed.miniState ?? null,
      cacheBytes:
        typeof parsed.cacheBytes === "number" ? parsed.cacheBytes : 4_194_304,
      cacheFiles: typeof parsed.cacheFiles === "number" ? parsed.cacheFiles : 3,
    };
  } catch {
    return defaultPreviewState();
  }
}

function writePreviewState(state: PreviewEngineState): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(PREVIEW_STATE_KEY, JSON.stringify(state));
  } catch {
    // Ignore storage quota issues in restricted environments
  }
}

function buildPreviewSnapshot(
  state: PreviewEngineState,
): EngineSnapshot_Serialize {
  const activeLibraryId = state.settings.activeLibraryId;
  const downloads = state.downloads.filter(
    (d) => d.libraryId === activeLibraryId,
  );
  const activeDownloads = downloads.filter(
    (d) =>
      d.status === "queued" ||
      d.status === "probing" ||
      d.status === "downloading" ||
      d.status === "finalizing" ||
      d.status === "verifying",
  );
  const activeConnections = activeDownloads.reduce((sum, item) => {
    if (item.status !== "downloading") return sum;
    const itemSegs = state.segments?.[item.id];
    const activeSegCount = itemSegs
      ? itemSegs.filter((s) => s.status === "active").length
      : item.maxConnections;
    return sum + activeSegCount;
  }, 0);
  return {
    libraries: state.libraries,
    activeLibraryId,
    downloads,
    aggregateSpeedBytesPerSec: activeDownloads.reduce(
      (sum, d) => sum + d.speedBytesPerSec,
      0,
    ),
    activeConnections,
    activeCount: activeDownloads.length,
    adaptiveThrottleActive: false,
    powerCountdown: null,
    torrentStats: state.torrentStats ?? {},
  };
}

function isValidTime24(value: string): boolean {
  return /^([01]\d|2[0-3]):[0-5]\d$/.test(value);
}

function validatePreviewSettings(settings: AppSettings_Serialize): void {
  if (!settings.activeLibraryId.trim()) {
    throw new Error("activeLibraryId cannot be empty");
  }
  const supportedLocales = [
    "en-US",
    "id-ID",
    "es-ES",
    "de-DE",
    "fr-FR",
    "pt-BR",
    "ru-RU",
    "ja-JP",
    "zh-CN",
    "ar-SA",
  ];
  if (!supportedLocales.includes(settings.language)) {
    throw new Error(`Unsupported language '${settings.language}'`);
  }
  if (settings.speedLimitKbps !== null && settings.speedLimitKbps <= 0) {
    throw new Error("speedLimitKbps must be greater than 0");
  }
  if (
    settings.adaptiveThrottlePercent < 5 ||
    settings.adaptiveThrottlePercent > 90
  ) {
    throw new Error("adaptiveThrottlePercent must be between 5 and 90");
  }
  if (
    settings.connectionsPerDownload < 1 ||
    settings.connectionsPerDownload > 32
  ) {
    throw new Error("connectionsPerDownload must be between 1 and 32");
  }
  if (
    settings.simultaneousDownloads < 1 ||
    settings.simultaneousDownloads > 20
  ) {
    throw new Error("simultaneousDownloads must be between 1 and 20");
  }
  if (settings.totalConnections < 1 || settings.totalConnections > 128) {
    throw new Error("totalConnections must be between 1 and 128");
  }
  if (settings.proxyMode === "http" || settings.proxyMode === "socks5") {
    if (!settings.proxyHost.trim()) {
      throw new Error("Proxy host is required for manual proxy mode");
    }
    if (settings.proxyPort < 1 || settings.proxyPort > 65535) {
      throw new Error("Proxy port must be between 1 and 65535");
    }
  }
  if (!isValidTime24(settings.scheduleStartTime)) {
    throw new Error("scheduleStartTime must be formatted as HH:MM");
  }
  if (!isValidTime24(settings.scheduleStopTime)) {
    throw new Error("scheduleStopTime must be formatted as HH:MM");
  }
  if (settings.scheduleActiveDays.length === 0) {
    throw new Error("At least one active schedule day must be selected");
  }
  if (settings.minimumInterceptSizeKb > 10_485_760) {
    throw new Error("minimumInterceptSizeKb is unreasonably large");
  }
  if (settings.tempCachePath.includes("..")) {
    throw new Error("tempCachePath cannot contain parent directory segments");
  }
  if (
    settings.torrentUploadLimitKbps !== null &&
    settings.torrentUploadLimitKbps !== undefined &&
    settings.torrentUploadLimitKbps <= 0
  ) {
    throw new Error("torrentUploadLimitKbps must be greater than 0");
  }
}

function makePreviewId(): string {
  if (
    typeof crypto !== "undefined" &&
    typeof crypto.randomUUID === "function"
  ) {
    return crypto.randomUUID();
  }
  return `lib-${Date.now()}-${Math.floor(Math.random() * 10000)}`;
}

export async function subscribeSnapshot(
  onSnapshot: (snapshot: EngineSnapshot_Serialize) => void,
): Promise<EngineSnapshot_Serialize> {
  if (isTauriRuntime()) {
    const channel = new Channel<EngineSnapshot_Serialize>();
    channel.onmessage = onSnapshot;
    return commands.subscribeEngineSnapshot(channel);
  }
  const snapshot = buildPreviewSnapshot(readPreviewState());
  onSnapshot(snapshot);
  return snapshot;
}

export async function ipcCreateLibrary(
  input: CreateLibraryInput,
): Promise<Library> {
  if (isTauriRuntime()) {
    return commands.createLibrary(input);
  }
  const name = input.name.trim();
  const rootDir = input.rootDir.trim();
  if (!name) throw new Error("Library name cannot be empty");
  if (!rootDir || rootDir.includes("..")) {
    throw new Error("Invalid library root folder");
  }
  const state = readPreviewState();
  const now = Date.now();
  const created: Library = {
    id: makePreviewId(),
    name,
    rootDir,
    isDefault: false,
    createdAt: now,
    updatedAt: now,
  };
  state.libraries = [...state.libraries, created];
  writePreviewState(state);
  return created;
}

export async function ipcUpdateLibrary(
  input: UpdateLibraryInput,
): Promise<Library> {
  if (isTauriRuntime()) {
    return commands.updateLibrary(input);
  }
  const name = input.name.trim();
  const rootDir = input.rootDir.trim();
  if (!name) throw new Error("Library name cannot be empty");
  if (!rootDir || rootDir.includes("..")) {
    throw new Error("Invalid library root folder");
  }
  const state = readPreviewState();
  const existing = state.libraries.find((l) => l.id === input.id);
  if (!existing) throw new Error("Library not found");
  const updated: Library = {
    ...existing,
    name,
    rootDir,
    updatedAt: Date.now(),
  };
  state.libraries = state.libraries.map((l) =>
    l.id === input.id ? updated : l,
  );
  writePreviewState(state);
  return updated;
}

export async function ipcDeleteLibrary(id: string): Promise<void> {
  if (isTauriRuntime()) {
    await commands.deleteLibrary(id);
    return;
  }
  const state = readPreviewState();
  if (state.libraries.length <= 1) {
    throw new Error("Cannot delete the last remaining library");
  }
  if (!state.libraries.some((l) => l.id === id)) {
    throw new Error("Library not found");
  }
  if (
    state.downloads.some((d) => d.libraryId === id && d.status !== "completed")
  ) {
    throw new Error(
      "Active or paused transfers in this library must be completed or removed first",
    );
  }
  state.libraries = state.libraries.filter((l) => l.id !== id);
  if (state.settings.activeLibraryId === id) {
    state.settings.activeLibraryId = state.libraries[0]?.id ?? "default";
  }
  writePreviewState(state);
}

export async function ipcSetActiveLibrary(
  id: string,
): Promise<AppSettings_Serialize> {
  if (isTauriRuntime()) {
    return commands.setActiveLibrary(id);
  }
  const state = readPreviewState();
  if (!state.libraries.some((l) => l.id === id)) {
    throw new Error("Library not found");
  }
  state.settings = { ...state.settings, activeLibraryId: id };
  writePreviewState(state);
  return state.settings;
}

export async function ipcGetSettings(): Promise<AppSettings_Serialize> {
  if (isTauriRuntime()) {
    return commands.getSettings();
  }
  return readPreviewState().settings;
}

export async function ipcUpdateSettings(
  settings: AppSettings_Serialize,
): Promise<AppSettings_Serialize> {
  if (isTauriRuntime()) {
    return commands.updateSettings(settings);
  }
  validatePreviewSettings(settings);
  const state = readPreviewState();
  state.settings = settings;
  writePreviewState(state);
  return settings;
}

export async function ipcExportSettings(): Promise<string> {
  if (isTauriRuntime()) {
    return commands.exportSettings();
  }
  const state = readPreviewState();
  return JSON.stringify({ version: 1, settings: state.settings }, null, 2);
}

export async function ipcImportSettings(
  rawJson: string,
): Promise<AppSettings_Serialize> {
  if (isTauriRuntime()) {
    return commands.importSettings(rawJson);
  }
  const parsed = JSON.parse(rawJson) as {
    version?: number;
    settings?: Partial<AppSettings_Serialize>;
  };
  if (parsed.version !== 1 || !parsed.settings) {
    throw new Error("Invalid or unsupported settings export format");
  }
  const state = readPreviewState();
  const merged: AppSettings_Serialize = {
    ...baseDefaultPreviewSettings(),
    ...parsed.settings,
  };
  if (!state.libraries.some((l) => l.id === merged.activeLibraryId)) {
    merged.activeLibraryId = state.libraries[0]?.id ?? "default";
  }
  validatePreviewSettings(merged);
  state.settings = merged;
  writePreviewState(state);
  return merged;
}

export async function ipcResetSettings(): Promise<AppSettings_Serialize> {
  if (isTauriRuntime()) {
    return commands.resetSettings();
  }
  const state = readPreviewState();
  const reset: AppSettings_Serialize = {
    ...baseDefaultPreviewSettings(),
    activeLibraryId: state.settings.activeLibraryId,
  };
  state.settings = reset;
  writePreviewState(state);
  return reset;
}

export async function ipcGetSnapshot(): Promise<EngineSnapshot_Serialize> {
  if (isTauriRuntime()) {
    return commands.getSnapshot();
  }
  return buildPreviewSnapshot(readPreviewState());
}

export async function ipcGetDownloadDetail(
  id: string,
): Promise<DownloadDetail_Serialize | null> {
  if (isTauriRuntime()) {
    return commands.getDownloadDetail(id);
  }
  const state = readPreviewState();
  const item = state.downloads.find((d) => d.id === id);
  if (!item) return null;
  let parsedFiles: TorrentFileEntry[] = [];
  if (item.torrentFilesJson) {
    try {
      const raw = JSON.parse(item.torrentFilesJson);
      if (Array.isArray(raw)) parsedFiles = raw;
    } catch {
      parsedFiles = [];
    }
  }
  const stats = state.torrentStats?.[id] ?? null;
  return {
    item,
    segments: state.segments?.[id] ?? [],
    torrentStats: stats,
    torrentFiles: stats?.files?.length ? stats.files : parsedFiles,
  };
}

export async function ipcPauseDownload(id: string): Promise<void> {
  if (isTauriRuntime()) {
    await commands.pauseDownload(id);
    return;
  }
  await ipcPauseDownloads([id]);
}

export async function ipcResumeDownload(id: string): Promise<void> {
  if (isTauriRuntime()) {
    await commands.resumeDownload(id);
    return;
  }
  await ipcResumeDownloads([id]);
}

export async function ipcScheduleDownload(
  id: string,
  scheduledFor?: number | null,
): Promise<DownloadItem_Serialize> {
  if (isTauriRuntime()) {
    return commands.scheduleDownload(id, scheduledFor ?? null);
  }
  const state = readPreviewState();
  const idx = state.downloads.findIndex((d) => d.id === id);
  const existing = idx >= 0 ? state.downloads[idx] : undefined;
  if (!existing) {
    throw new Error(`Download '${id}' was not found`);
  }
  const nextScheduledFor = scheduledFor ?? Date.now() + 3_600_000;
  const updated: DownloadItem_Serialize = {
    ...existing,
    status: "scheduled",
    speedBytesPerSec: 0,
    scheduledFor: nextScheduledFor,
    updatedAt: Date.now(),
  };
  state.downloads[idx] = updated;
  writePreviewState(state);
  return updated;
}

export async function ipcResolveGoogleDriveUrl(
  url: string,
): Promise<GoogleDriveResolved | null> {
  if (isTauriRuntime()) {
    return commands.resolveGoogleDriveUrl(url);
  }
  try {
    const parsed = new URL(url.trim());
    if (
      parsed.hostname !== "drive.google.com" &&
      parsed.hostname !== "docs.google.com" &&
      parsed.hostname !== "drive.usercontent.google.com"
    ) {
      return null;
    }
    const match = parsed.pathname.match(/\/file\/d\/([a-zA-Z0-9_-]+)/);
    const fileId = match?.[1] ?? parsed.searchParams.get("id")?.trim();
    if (!fileId) return null;
    return {
      fileId,
      directUrl: `https://drive.usercontent.google.com/download?id=${fileId}&export=download&confirm=t`,
      filename: null,
    };
  } catch {
    return null;
  }
}

export async function ipcGrabPageLinks(
  url: string,
  depth = 1,
  maxPages: number | null = 8,
): Promise<GrabPageResult_Serialize> {
  if (isTauriRuntime()) {
    return commands.grabPageLinks(url, depth, maxPages);
  }
  const normalized = /^(https?|ftps?):\/\//i.test(url.trim())
    ? url.trim()
    : `https://${url.trim()}`;
  const parsed = new URL(normalized);
  return {
    rootUrl: normalized,
    pageTitle: `Preview Index — ${parsed.hostname}`,
    pagesScanned: depth > 1 ? 2 : 1,
    links: [
      {
        url: new URL(
          "releases/v1.3.1/dropdock-installer-win64.exe",
          normalized,
        ).toString(),
        filename: "dropdock-installer-win64.exe",
        extension: "exe",
        category: "applications",
        sourceKind: "link",
        label: "Windows x64 Installer",
        pageUrl: normalized,
        isDirectFile: true,
        relativePath: "releases/v1.3.1/dropdock-installer-win64.exe",
        packageName: "DropDock v1.3.1",
        expectedSha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
      },
      {
        url: new URL(
          "downloads/release-assets-bundle.zip",
          normalized,
        ).toString(),
        filename: "release-assets-bundle.zip",
        extension: "zip",
        category: "compressed",
        sourceKind: "link",
        label: "Release Assets Archive",
        pageUrl: normalized,
        isDirectFile: true,
        relativePath: "releases/v1.3.1/release-assets-bundle.zip",
        packageName: "DropDock v1.3.1",
        expectedSha256: "8f434346648f6b96df89dda901c5176b10a6d83961dd3c1ac88b59b2dc327aa4",
      },
      {
        url: new URL(
          "media/walkthrough-demo-1080p.mp4",
          normalized,
        ).toString(),
        filename: "walkthrough-demo-1080p.mp4",
        extension: "mp4",
        category: "media",
        sourceKind: "media",
        label: "Walkthrough Demo Video",
        pageUrl: normalized,
        isDirectFile: true,
        relativePath: "media/walkthrough-demo-1080p.mp4",
        packageName: "Media Pack",
        expectedSha256: null,
      },
      ...(typeof window !== "undefined" &&
      window.localStorage?.getItem("dropdock_preview_expand") === "1"
        ? Array.from({ length: 12 }, (_, idx) => ({
            url: new URL(`downloads/pack-part-${idx + 1}.bin`, normalized).toString(),
            filename: `pack-part-${idx + 1}.bin`,
            extension: "bin",
            category: "others" as const,
            sourceKind: "link" as const,
            label: `Archive Part ${idx + 1}`,
            pageUrl: normalized,
            isDirectFile: true,
            relativePath: `releases/parts/pack-part-${idx + 1}.bin`,
            packageName: "Split Archive Parts",
            expectedSha256: null,
          }))
        : []),
    ],
    warnings: [],
  };
}

export async function ipcPauseDownloads(ids: string[]): Promise<void> {
  if (isTauriRuntime()) {
    await commands.pauseDownloads(ids);
    return;
  }
  const idSet = new Set(ids);
  const state = readPreviewState();
  const now = Date.now();
  state.downloads = state.downloads.map((item) =>
    idSet.has(item.id) &&
    item.status !== "completed" &&
    item.status !== "failed"
      ? {
          ...item,
          status: "paused",
          speedBytesPerSec: 0,
          updatedAt: now,
        }
      : item,
  );
  if (state.segments) {
    for (const id of idSet) {
      const segs = state.segments[id];
      if (segs) {
        state.segments[id] = segs.map((seg) =>
          seg.status === "completed"
            ? seg
            : { ...seg, status: "paused", speedBytesPerSec: 0 },
        );
      }
    }
  }
  writePreviewState(state);
}

export async function ipcResumeDownloads(ids: string[]): Promise<void> {
  if (isTauriRuntime()) {
    await commands.resumeDownloads(ids);
    return;
  }
  const idSet = new Set(ids);
  const state = readPreviewState();
  const now = Date.now();
  state.downloads = state.downloads.map((item) =>
    idSet.has(item.id) && item.status !== "completed"
      ? {
          ...item,
          status: "downloading",
          errorMessage: null,
          updatedAt: now,
        }
      : item,
  );
  if (state.segments) {
    for (const id of idSet) {
      const segs = state.segments[id];
      if (segs) {
        state.segments[id] = segs.map((seg) =>
          seg.status === "completed"
            ? seg
            : { ...seg, status: "active", errorMessage: null },
        );
      }
    }
  }
  writePreviewState(state);
}

export async function ipcPauseAllDownloads(): Promise<void> {
  if (isTauriRuntime()) {
    await commands.pauseAllDownloads();
    return;
  }
  const state = readPreviewState();
  const activeIds = state.downloads
    .filter(
      (d) =>
        d.libraryId === state.settings.activeLibraryId &&
        (d.status === "queued" ||
          d.status === "probing" ||
          d.status === "downloading" ||
          d.status === "finalizing" ||
          d.status === "verifying"),
    )
    .map((d) => d.id);
  await ipcPauseDownloads(activeIds);
}

export async function ipcResumeAllDownloads(): Promise<void> {
  if (isTauriRuntime()) {
    await commands.resumeAllDownloads();
    return;
  }
  const state = readPreviewState();
  const pausedIds = state.downloads
    .filter(
      (d) =>
        d.libraryId === state.settings.activeLibraryId && d.status === "paused",
    )
    .map((d) => d.id);
  await ipcResumeDownloads(pausedIds);
}

export async function ipcStartQueueNow(): Promise<void> {
  if (isTauriRuntime()) {
    await commands.startQueueNow();
    return;
  }
  const state = readPreviewState();
  const scheduledIds = state.downloads
    .filter(
      (d) =>
        d.libraryId === state.settings.activeLibraryId &&
        d.status === "scheduled",
    )
    .map((d) => d.id);
  await ipcResumeDownloads(scheduledIds);
}

export async function ipcRemoveDownloads(
  ids: string[],
  deleteFiles: boolean,
  moveToRecycleBin: boolean,
): Promise<number> {
  if (isTauriRuntime()) {
    return commands.removeDownloads(ids, deleteFiles, moveToRecycleBin);
  }
  const idSet = new Set(ids);
  const state = readPreviewState();
  const before = state.downloads.length;
  state.downloads = state.downloads.filter((item) => !idSet.has(item.id));
  if (state.segments) {
    for (const id of idSet) {
      delete state.segments[id];
    }
  }
  writePreviewState(state);
  return before - state.downloads.length;
}

export async function ipcClearPausedDownloads(
  libraryId: string | null,
): Promise<number> {
  if (isTauriRuntime()) {
    return commands.clearPausedDownloads(libraryId);
  }
  const state = readPreviewState();
  const targetIds = state.downloads
    .filter(
      (d) => d.status === "paused" && (!libraryId || d.libraryId === libraryId),
    )
    .map((d) => d.id);
  return ipcRemoveDownloads(targetIds, false, false);
}

export async function ipcClearCompletedDownloads(
  libraryId: string | null,
): Promise<number> {
  if (isTauriRuntime()) {
    return commands.clearCompletedDownloads(libraryId);
  }
  const state = readPreviewState();
  const targetIds = state.downloads
    .filter(
      (d) =>
        d.status === "completed" && (!libraryId || d.libraryId === libraryId),
    )
    .map((d) => d.id);
  state.history = state.history.filter(
    (h) => libraryId !== null && h.libraryId !== libraryId,
  );
  writePreviewState(state);
  return ipcRemoveDownloads(targetIds, false, false);
}

export async function ipcRedownloadItem(
  id: string,
): Promise<DownloadItem_Serialize> {
  if (isTauriRuntime()) {
    return commands.redownloadItem(id);
  }
  const state = readPreviewState();
  const existing = state.downloads.find((d) => d.id === id);
  if (!existing) throw new Error("Download not found");
  const now = Date.now();
  const cloned: DownloadItem_Serialize = {
    ...existing,
    id: makePreviewId(),
    status: "downloading",
    downloadedBytes: 0,
    speedBytesPerSec: 0,
    integrityStatus: "none",
    verifiedHash: null,
    errorMessage: null,
    completedAt: null,
    createdAt: now,
    updatedAt: now,
  };
  state.downloads = [cloned, ...state.downloads];
  writePreviewState(state);
  return cloned;
}

export async function ipcUpdateDownloadProxy(
  id: string,
  proxyOverride: ProxyOverride | null,
): Promise<DownloadItem_Serialize> {
  if (isTauriRuntime()) {
    return commands.updateDownloadProxy(id, proxyOverride);
  }
  const state = readPreviewState();
  const idx = state.downloads.findIndex((d) => d.id === id);
  if (idx === -1) throw new Error("Download not found");
  const existing = state.downloads[idx];
  if (!existing) throw new Error("Download not found");
  const updated: DownloadItem_Serialize = {
    ...existing,
    proxyOverride: proxyOverride
      ? {
          mode: proxyOverride.mode,
          host: proxyOverride.host ?? "",
          port: proxyOverride.port ?? 8080,
          username: proxyOverride.username ?? null,
          password: proxyOverride.password ?? null,
        }
      : null,
    updatedAt: Date.now(),
  };
  state.downloads[idx] = updated;
  writePreviewState(state);
  return updated;
}

export async function ipcUpdateDownloadMirrors(
  id: string,
  mirrorUrls: string[],
): Promise<DownloadItem_Serialize> {
  if (isTauriRuntime()) {
    return commands.updateDownloadMirrors(id, mirrorUrls);
  }
  const state = readPreviewState();
  const idx = state.downloads.findIndex((d) => d.id === id);
  if (idx === -1) throw new Error("Download not found");
  const existing = state.downloads[idx];
  if (!existing) throw new Error("Download not found");
  const updated: DownloadItem_Serialize = {
    ...existing,
    mirrorUrls: mirrorUrls.map((u) => u.trim()).filter(Boolean),
    updatedAt: Date.now(),
  };
  state.downloads[idx] = updated;
  writePreviewState(state);
  return updated;
}

export async function ipcUpdateDownloadBrowserMode(
  id: string,
  browserMode: boolean,
): Promise<DownloadItem_Serialize> {
  if (isTauriRuntime()) {
    return commands.updateDownloadBrowserMode(id, browserMode);
  }
  const state = readPreviewState();
  const idx = state.downloads.findIndex((d) => d.id === id);
  if (idx === -1) throw new Error("Download not found");
  const existing = state.downloads[idx];
  if (!existing) throw new Error("Download not found");
  const updated: DownloadItem_Serialize = {
    ...existing,
    browserMode,
    updatedAt: Date.now(),
  };
  state.downloads[idx] = updated;
  writePreviewState(state);
  return updated;
}

export async function ipcDetectGalleryDl(): Promise<GalleryToolsStatus> {
  if (isTauriRuntime()) {
    return commands.detectGalleryDl();
  }
  return {
    galleryDlAvailable: true,
    galleryDlPath: "gallery-dl",
  };
}

export async function ipcProbeImageGalleryUrl(
  url: string,
  useGalleryDl = true,
  cookiesFromBrowser: string | null = null,
): Promise<GalleryProbeResult> {
  if (isTauriRuntime()) {
    return commands.probeImageGalleryUrl(url, useGalleryDl, cookiesFromBrowser);
  }
  const trimmed = url.trim();
  const lower = trimmed.toLowerCase();
  const provider = lower.includes("flickr")
    ? "flickr"
    : lower.includes("imgur")
      ? "imgur"
      : lower.includes("deviantart")
        ? "deviantart"
        : "web";
  return {
    rootUrl: trimmed,
    provider,
    usedGalleryDl: useGalleryDl,
    images: [
      {
        url: "https://images.example.org/gallery/landscape-4k.jpg",
        filename: "landscape-4k.jpg",
        imageType: "jpg",
        width: 3840,
        height: 2160,
        sizeBytes: 2_621_440,
        title: "4K Landscape Photo",
        source: useGalleryDl ? "gallery-dl" : "html-highres",
      },
      {
        url: "https://images.example.org/gallery/artwork-hd.png",
        filename: "artwork-hd.png",
        imageType: "png",
        width: 1920,
        height: 1080,
        sizeBytes: 1_258_291,
        title: "HD Artwork",
        source: useGalleryDl ? "gallery-dl" : "html-highres",
      },
      {
        url: "https://images.example.org/gallery/icon-preview.webp",
        filename: "icon-preview.webp",
        imageType: "webp",
        width: 480,
        height: 360,
        sizeBytes: 45_000,
        title: "Small WebP Thumbnail",
        source: "html-highres",
      },
    ],
    warnings: [],
  };
}

export async function ipcDetectMediaTools(): Promise<MediaToolsStatus> {
  if (isTauriRuntime()) {
    return commands.detectMediaTools();
  }
  return {
    ytDlpAvailable: true,
    ytDlpPath: "yt-dlp",
    ffmpegAvailable: true,
    ffmpegPath: "ffmpeg",
  };
}

export async function ipcProbeMediaUrl(
  url: string,
  cookiesFromBrowser: string | null = null,
): Promise<MediaProbeResult> {
  if (isTauriRuntime()) {
    return commands.probeMediaUrl(url, cookiesFromBrowser);
  }
  const trimmed = url.trim();
  const isPlaylist = trimmed.includes("playlist") || trimmed.includes("list=");
  const isChannel =
    trimmed.includes("/@") ||
    trimmed.includes("/channel/") ||
    trimmed.includes("/videos");
  return {
    url: trimmed,
    title: isChannel
      ? "Preview Channel Videos"
      : isPlaylist
        ? "Preview YouTube Playlist"
        : "Preview Web Video",
    extractor: "Youtube",
    isPlaylist: isPlaylist || isChannel,
    isChannel,
    durationSecs: 245,
    thumbnail: null,
    formats: [
      {
        formatId: "137",
        label: "1080p60 · MP4 (Video)",
        ext: "mp4",
        height: 1080,
        fps: 60,
        hasVideo: true,
        hasAudio: false,
        filesizeBytes: 52_428_800,
      },
      {
        formatId: "22",
        label: "720p · MP4 (Video+Audio)",
        ext: "mp4",
        height: 720,
        fps: 30,
        hasVideo: true,
        hasAudio: true,
        filesizeBytes: 26_214_400,
      },
      {
        formatId: "251",
        label: "160kbps · WEBM (Audio)",
        ext: "webm",
        height: null,
        fps: null,
        hasVideo: false,
        hasAudio: true,
        filesizeBytes: 4_194_304,
      },
    ],
    subtitleLangs: ["en", "id"],
    entries:
      isPlaylist || isChannel
        ? [
            {
              index: 1,
              id: "vid1",
              title: "Episode 1 — Introduction",
              url: "https://www.youtube.com/watch?v=vid1",
              durationSecs: 180,
            },
            {
              index: 2,
              id: "vid2",
              title: "Episode 2 — Deep Dive",
              url: "https://www.youtube.com/watch?v=vid2",
              durationSecs: 310,
            },
          ]
        : [],
  };
}

export async function ipcStartMediaDownload(
  input: MediaDownloadInput,
): Promise<DownloadItem_Serialize> {
  if (isTauriRuntime()) {
    return commands.startMediaDownload(input);
  }
  const state = readPreviewState();
  const now = Date.now();
  const ext = input.audioOnly
    ? input.audioFormat === "original"
      ? "m4a"
      : input.audioFormat
    : "mp4";
  const baseName = input.titleOverride?.trim() || `media-${now}`;
  const filename = baseName.toLowerCase().endsWith(`.${ext}`)
    ? baseName
    : `${baseName}.${ext}`;
  const created: DownloadItem_Serialize = {
    id: `media-${now}`,
    libraryId: input.libraryId,
    url: input.url,
    finalUrl: input.url,
    filename,
    savePath: `${input.saveDir}\\${filename}`,
    tempPath: `${input.saveDir}\\${filename}.part`,
    category: "media",
    status: input.startPaused ? "paused" : "downloading",
    totalBytes: 100,
    downloadedBytes: 25,
    speedBytesPerSec: 0,
    resumable: false,
    etag: null,
    lastModified: null,
    mimeType: null,
    referrer: null,
    userAgent: null,
    headersJson: "{}",
    expectedSha256: null,
    verifiedHash: null,
    integrityStatus: "none",
    errorMessage: null,
    priority: 0,
    maxConnections: 1,
    scheduledFor: null,
    completedAt: null,
    createdAt: now,
    updatedAt: now,
    sourceKind: "http",
    torrentInfoHash: null,
    torrentFilesJson: null,
    mirrorUrls: [],
    proxyOverride: null,
    browserMode: true,
  };
  state.downloads = [created, ...state.downloads];
  writePreviewState(state);
  return created;
}

export async function ipcPreviewRssFeed(
  feed: TorrentRssFeed,
): Promise<RssFeedEntry[]> {
  if (isTauriRuntime()) {
    return commands.previewRssFeed(feed);
  }
  return [
    {
      guid: "rss-1",
      title: "Ubuntu 24.04.1 LTS x64 Desktop",
      link: feed.url,
      torrentUrl: "magnet:?xt=urn:btih:1111111111111111111111111111111111111111",
      sizeBytes: 5_368_709_120,
      publishedAt: new Date().toISOString(),
      matchedFilter: true,
    },
  ];
}

export async function ipcSyncRssFeeds(): Promise<number> {
  if (isTauriRuntime()) {
    return commands.syncRssFeeds();
  }
  return 0;
}

export async function ipcStartTorrentViaDebrid(
  libraryId: string,
  magnetUrl: string,
  saveDir: string,
): Promise<DownloadItem_Serialize[]> {
  if (isTauriRuntime()) {
    return commands.startTorrentViaDebrid(libraryId, magnetUrl, saveDir);
  }
  const state = readPreviewState();
  const now = Date.now();
  const created: DownloadItem_Serialize = {
    id: `debrid-${now}`,
    libraryId,
    url: magnetUrl,
    finalUrl: "https://debrid.example.org/direct/ubuntu.iso",
    filename: "debrid-transfer.iso",
    savePath: `${saveDir}\\debrid-transfer.iso`,
    tempPath: null,
    category: "others",
    status: "downloading",
    totalBytes: 1_048_576_000,
    downloadedBytes: 0,
    speedBytesPerSec: 0,
    resumable: true,
    etag: null,
    lastModified: null,
    mimeType: null,
    referrer: null,
    userAgent: null,
    headersJson: "{}",
    expectedSha256: null,
    verifiedHash: null,
    integrityStatus: "none",
    errorMessage: null,
    priority: 0,
    maxConnections: 8,
    scheduledFor: null,
    completedAt: null,
    createdAt: now,
    updatedAt: now,
    sourceKind: "http",
    torrentInfoHash: null,
    torrentFilesJson: null,
    mirrorUrls: [],
    proxyOverride: null,
    browserMode: false,
  };
  state.downloads = [created, ...state.downloads];
  writePreviewState(state);
  return [created];
}

export async function ipcGetDownloadPreviewInfo(
  id: string,
): Promise<DownloadPreviewInfo> {
  if (isTauriRuntime()) {
    return commands.getDownloadPreviewInfo(id);
  }
  const state = readPreviewState();
  const item = state.downloads.find((d) => d.id === id);
  if (!item) throw new Error("Download not found");
  return {
    path: item.tempPath ?? item.savePath,
    isPartial: item.status !== "completed",
    downloadedBytes: item.downloadedBytes,
    totalBytes: item.totalBytes ?? null,
    mimeHint: "video/mp4",
  };
}

export async function ipcRefreshDownloadUrl(
  id: string,
  newUrl: string,
  resumeNow: boolean,
): Promise<DownloadItem_Serialize> {
  if (isTauriRuntime()) {
    return commands.refreshDownloadUrl(id, newUrl, resumeNow);
  }
  let parsed: URL;
  try {
    parsed = new URL(newUrl.trim());
  } catch {
    throw new Error("Enter a valid http:// or https:// URL");
  }
  if (
    parsed.protocol !== "http:" &&
    parsed.protocol !== "https:" &&
    parsed.protocol !== "ftp:" &&
    parsed.protocol !== "ftps:"
  ) {
    throw new Error("Only http://, https://, ftp://, and ftps:// URLs are supported");
  }
  const state = readPreviewState();
  const idx = state.downloads.findIndex((d) => d.id === id);
  if (idx === -1) throw new Error("Download not found");
  const existing = state.downloads[idx];
  if (!existing) throw new Error("Download not found");
  if (existing.status === "completed") {
    throw new Error("Cannot refresh URL of a completed download");
  }
  const now = Date.now();
  const updated: DownloadItem_Serialize = {
    ...existing,
    url: parsed.toString(),
    finalUrl: null,
    errorMessage: null,
    speedBytesPerSec: 0,
    status: resumeNow ? "downloading" : "paused",
    updatedAt: now,
  };
  state.downloads[idx] = updated;
  writePreviewState(state);
  return updated;
}

export async function ipcVerifyDownloadChecksum(
  id: string,
  algorithm: ChecksumAlgorithm,
  expected: string | null,
): Promise<ChecksumReport_Serialize> {
  if (isTauriRuntime()) {
    return commands.verifyDownloadChecksum(id, algorithm, expected);
  }
  const state = readPreviewState();
  const idx = state.downloads.findIndex((d) => d.id === id);
  if (idx === -1) throw new Error("Download not found");
  const existing = state.downloads[idx];
  if (!existing) throw new Error("Download not found");
  const sampleDigest =
    existing.verifiedHash ??
    existing.expectedSha256 ??
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
  const normalizedExpected = expected?.trim().toLowerCase() || null;
  const matches =
    normalizedExpected !== null
      ? normalizedExpected === sampleDigest.toLowerCase()
      : existing.expectedSha256
        ? existing.expectedSha256.toLowerCase() === sampleDigest.toLowerCase()
        : null;
  const nextStatus =
    matches === false
      ? "hashMismatch"
      : algorithm === "sha256" || matches === true
        ? "sha256Verified"
        : "completed";
  state.downloads[idx] = {
    ...existing,
    verifiedHash: sampleDigest,
    integrityStatus: nextStatus,
    updatedAt: Date.now(),
  };
  writePreviewState(state);
  return {
    algorithm,
    computedHex: sampleDigest,
    expectedHex: normalizedExpected,
    matches,
    integrityStatus: nextStatus,
  };
}

export async function ipcVerifyDownloadArchive(
  id: string,
): Promise<ArchiveVerifyReport> {
  if (isTauriRuntime()) {
    return commands.verifyDownloadArchive(id);
  }
  const state = readPreviewState();
  const idx = state.downloads.findIndex((d) => d.id === id);
  if (idx === -1) throw new Error("Download not found");
  const existing = state.downloads[idx];
  if (!existing) throw new Error("Download not found");
  state.downloads[idx] = {
    ...existing,
    integrityStatus: "archiveVerified",
    updatedAt: Date.now(),
  };
  writePreviewState(state);
  return {
    entryCount: 1,
    valid: true,
    integrityStatus: "archiveVerified",
    detail: "Verified 1 archive entry",
  };
}

export async function ipcSetDownloadPriority(
  id: string,
  priority: number,
): Promise<void> {
  if (isTauriRuntime()) {
    await commands.setDownloadPriority(id, priority);
    return;
  }
  const state = readPreviewState();
  state.downloads = state.downloads.map((d) =>
    d.id === id ? { ...d, priority, updatedAt: Date.now() } : d,
  );
  writePreviewState(state);
}

export async function ipcSetDownloadSpeedLimit(
  id: string,
  limitKbps: number | null,
): Promise<void> {
  if (isTauriRuntime()) {
    await commands.setDownloadSpeedLimit(id, limitKbps);
  }
}

export async function ipcCancelPowerCountdown(): Promise<boolean> {
  if (isTauriRuntime()) {
    return commands.cancelPowerCountdown();
  }
  return true;
}

export async function ipcOpenDownloadInMain(id?: string | null): Promise<void> {
  if (isTauriRuntime()) {
    await commands.openDownloadInMain(id ?? null);
    return;
  }
  window.location.hash = id ? `#/downloads/${id}` : "#/active";
}

export async function ipcUpdateDownloadDestination(
  id: string,
  category: Category,
  saveDir: string,
): Promise<DownloadItem_Serialize> {
  if (isTauriRuntime()) {
    return commands.updateDownloadDestination(id, category, saveDir);
  }
  const state = readPreviewState();
  const idx = state.downloads.findIndex((d) => d.id === id);
  if (idx === -1) throw new Error("Download not found");
  const existing = state.downloads[idx];
  if (!existing) throw new Error("Download not found");
  const cleanDir = saveDir.trim().replace(/[\\/]+$/, "");
  const sep = cleanDir.includes("/") && !cleanDir.includes("\\") ? "/" : "\\";
  const nextSavePath = cleanDir
    ? `${cleanDir}${sep}${existing.filename}`
    : existing.savePath;
  const updated: DownloadItem_Serialize = {
    ...existing,
    category,
    savePath: nextSavePath,
    updatedAt: Date.now(),
  };
  state.downloads[idx] = updated;
  if (state.miniState?.downloadId === id) {
    state.miniState = {
      ...state.miniState,
      download: updated,
    };
  }
  writePreviewState(state);
  return updated;
}

export async function ipcOpenDownloadFile(id: string): Promise<void> {
  if (isTauriRuntime()) {
    await commands.openDownloadFile(id);
    return;
  }
  const detail = await ipcGetDownloadDetail(id);
  if (!detail) throw new Error("Download not found");
}

export async function ipcOpenDownloadFolder(opts: {
  id?: string | null;
  category?: Category | null;
  libraryId?: string | null;
}): Promise<void> {
  if (isTauriRuntime()) {
    await commands.openDownloadFolder(
      opts.id ?? null,
      opts.category ?? null,
      opts.libraryId ?? null,
    );
  }
}

export async function ipcConsumePendingCliUrls(): Promise<string[]> {
  if (isTauriRuntime()) {
    return commands.consumePendingCliUrls();
  }
  return [];
}

export async function ipcPickFolder(
  initialDir: string | null,
): Promise<string | null> {
  if (isTauriRuntime()) {
    return commands.pickFolder(initialDir);
  }
  return null;
}

export async function ipcParseUrlsBatch(rawText: string): Promise<string[]> {
  if (isTauriRuntime()) {
    return commands.parseUrlsBatch(rawText);
  }
  return extractUrlsFromText(rawText);
}

export async function ipcProbeDownloadUrl(
  url: string,
  headers?: RequestHeaders_Deserialize | null,
): Promise<ProbeMetadata_Serialize> {
  if (isTauriRuntime()) {
    return commands.probeDownloadUrl(url, headers ?? null);
  }
  const filename = inferFilenameFromUrlClient(url);
  return {
    finalUrl: url.trim(),
    filename,
    totalBytes: null,
    resumable: true,
    etag: null,
    lastModified: null,
    contentType: null,
    headerSha256: null,
    warning: null,
  };
}

function previewResolveRouting(
  state: PreviewEngineState,
  libraryId: string,
  url: string,
  filename: string,
  totalBytes: number | null,
  mimeType: string | null,
): RoutingDecision_Serialize {
  const lib =
    state.libraries.find((l) => l.id === libraryId) ?? state.libraries[0];
  const rootDir = lib?.rootDir || "C:\\Users\\DropDock\\Downloads";
  const ext = extractExtensionFromFilename(filename);

  const sortedRules = [...state.rules]
    .filter((r) => r.enabled)
    .sort((a, b) => a.priority - b.priority || a.createdAt - b.createdAt);

  for (const rule of sortedRules) {
    let matched = false;
    if (rule.conditionType === "extension" && ext) {
      matched = rule.pattern
        .split(/[,;\s]+/)
        .map((p) => p.trim().replace(/^\./, "").toLowerCase())
        .some((p) => p === ext);
    } else if (rule.conditionType === "domain") {
      try {
        const host = new URL(url).hostname.toLowerCase();
        matched = rule.pattern
          .split(/[,;\s]+/)
          .map((d) => d.trim().toLowerCase())
          .some((d) => host === d || host.endsWith(`.${d}`));
      } catch {
        matched = false;
      }
    } else if (rule.conditionType === "sizeRange" && totalBytes !== null) {
      const minOk =
        rule.minSizeBytes === null || totalBytes >= rule.minSizeBytes;
      const maxOk =
        rule.maxSizeBytes === null || totalBytes <= rule.maxSizeBytes;
      matched = minOk && maxOk;
    } else if (rule.conditionType === "mimeType" && mimeType) {
      const actual = (mimeType.split(";")[0] ?? "").trim().toLowerCase();
      matched = rule.pattern
        .split(/[,;]+/)
        .map((p) => p.trim().toLowerCase())
        .some((pat) =>
          pat.endsWith("/*")
            ? actual.startsWith(`${pat.slice(0, -2)}/`)
            : actual === pat,
        );
    }

    if (matched) {
      const sep = rootDir.includes("/") ? "/" : "\\";
      return {
        category: rule.targetCategory,
        targetDir:
          rule.targetDir.trim() ||
          `${rootDir}${sep}${categorySubfolderClient(rule.targetCategory)}`,
        matchedRuleId: rule.id,
        matchedRuleName: rule.name,
      };
    }
  }

  const category = inferCategoryFromFilenameClient(filename);
  const sep = rootDir.includes("/") ? "/" : "\\";
  return {
    category,
    targetDir: `${rootDir}${sep}${categorySubfolderClient(category)}`,
    matchedRuleId: null,
    matchedRuleName: null,
  };
}

export async function ipcResolveRoutingPreview(
  libraryId: string,
  url: string,
  filename: string,
  totalBytes: number | null,
  mimeType: string | null,
): Promise<RoutingDecision_Serialize> {
  if (isTauriRuntime()) {
    return commands.resolveRoutingPreview(
      libraryId,
      url,
      filename,
      totalBytes,
      mimeType,
    );
  }
  return previewResolveRouting(
    readPreviewState(),
    libraryId,
    url,
    filename,
    totalBytes,
    mimeType,
  );
}

export async function ipcStartDownload(
  input: EnqueueDownloadInput_Deserialize,
): Promise<DownloadItem_Serialize> {
  if (isTauriRuntime()) {
    return commands.startDownload(input);
  }
  const state = readPreviewState();
  const validUrls = extractUrlsFromText(input.url);
  const cleanUrl = validUrls[0];
  if (!cleanUrl) {
    throw new Error("Only http:// and https:// URLs are supported");
  }
  const now = Date.now();
  const fname =
    input.filenameOverride?.trim() || inferFilenameFromUrlClient(cleanUrl);
  const resolved = input.applyRouting
    ? previewResolveRouting(state, input.libraryId, cleanUrl, fname, null, null)
    : null;
  const targetDir =
    resolved?.targetDir ||
    input.saveDir.trim() ||
    "C:\\Users\\DropDock\\Downloads";
  const category =
    input.category ??
    resolved?.category ??
    inferCategoryFromFilenameClient(fname);
  const sep = targetDir.includes("/") ? "/" : "\\";
  const savePath = `${targetDir.replace(/[\\/]+$/, "")}${sep}${fname}`;

  const item: DownloadItem_Serialize = {
    id: makePreviewId(),
    libraryId: input.libraryId,
    url: cleanUrl,
    finalUrl: null,
    filename: fname,
    savePath,
    tempPath: null,
    category,
    status: input.startPaused
      ? "paused"
      : input.scheduleForNextWindow || input.scheduledFor
        ? "scheduled"
        : "downloading",
    totalBytes: null,
    downloadedBytes: 0,
    speedBytesPerSec: 0,
    resumable: true,
    etag: null,
    lastModified: null,
    mimeType: null,
    referrer: input.referrer ?? null,
    userAgent: input.userAgent ?? null,
    headersJson: "{}",
    expectedSha256: input.expectedSha256 ?? null,
    verifiedHash: null,
    integrityStatus: "none",
    errorMessage: null,
    priority: input.priority ?? 0,
    maxConnections: input.maxConnections ?? 8,
    scheduledFor: input.scheduledFor ?? null,
    completedAt: null,
    createdAt: now,
    updatedAt: now,
  };
  state.downloads = [item, ...state.downloads];
  writePreviewState(state);
  return item;
}

export async function ipcSaveExtensionRule(
  filename: string,
  category: Category,
  targetDir: string,
): Promise<RoutingRule_Serialize | null> {
  if (isTauriRuntime()) {
    return commands.saveExtensionRule(filename, category, targetDir);
  }
  const ext = extractExtensionFromFilename(filename);
  if (!ext) return null;
  const state = readPreviewState();
  const now = Date.now();
  const existing = state.rules.find(
    (r) =>
      r.conditionType === "extension" &&
      r.pattern.trim().replace(/^\./, "").toLowerCase() === ext,
  );
  if (existing) {
    const updated: RoutingRule_Serialize = {
      ...existing,
      enabled: true,
      targetCategory: category,
      targetDir,
      updatedAt: now,
    };
    state.rules = state.rules.map((r) => (r.id === existing.id ? updated : r));
    writePreviewState(state);
    return updated;
  }
  const created: RoutingRule_Serialize = {
    id: makePreviewId(),
    name: `Remember .${ext}`,
    enabled: true,
    priority: 0,
    conditionType: "extension",
    pattern: `.${ext}`,
    minSizeBytes: null,
    maxSizeBytes: null,
    targetCategory: category,
    targetDir,
    createdAt: now,
    updatedAt: now,
  };
  state.rules = [...state.rules, created];
  writePreviewState(state);
  return created;
}

function validatePreviewRule(rule: RoutingRule_Deserialize): void {
  if (!rule.name.trim()) {
    throw new Error("Rule name cannot be empty");
  }
  if (rule.conditionType !== "sizeRange" && !rule.pattern.trim()) {
    throw new Error("Rule pattern cannot be empty");
  }
  if (rule.conditionType === "urlRegex") {
    try {
      new RegExp(rule.pattern);
    } catch (err) {
      throw new Error(
        `Invalid regular expression: ${err instanceof Error ? err.message : String(err)}`,
      );
    }
  }
  if (
    rule.minSizeBytes != null &&
    rule.maxSizeBytes != null &&
    rule.minSizeBytes > rule.maxSizeBytes
  ) {
    throw new Error("Minimum file size cannot exceed maximum file size");
  }
  if (rule.targetDir.includes("..")) {
    throw new Error(
      "Target directory cannot contain parent directory traversal",
    );
  }
}

function sortRules(rules: RoutingRule_Serialize[]): RoutingRule_Serialize[] {
  return [...rules].sort(
    (a, b) => a.priority - b.priority || a.createdAt - b.createdAt,
  );
}

export async function ipcListRules(): Promise<RoutingRule_Serialize[]> {
  if (isTauriRuntime()) {
    return commands.listRules();
  }
  return sortRules(readPreviewState().rules);
}

export async function ipcUpsertRule(
  rule: RoutingRule_Deserialize,
): Promise<RoutingRule_Serialize> {
  if (isTauriRuntime()) {
    return commands.upsertRule(rule);
  }
  validatePreviewRule(rule);
  const state = readPreviewState();
  const now = Date.now();
  const id = rule.id.trim() || makePreviewId();
  const existing = state.rules.find((r) => r.id === id);
  const normalized: RoutingRule_Serialize = {
    id,
    name: rule.name.trim(),
    enabled: rule.enabled,
    priority: existing
      ? rule.priority
      : state.rules.reduce((max, r) => Math.max(max, r.priority + 1), 0),
    conditionType: rule.conditionType,
    pattern: rule.pattern.trim(),
    minSizeBytes: rule.minSizeBytes ?? null,
    maxSizeBytes: rule.maxSizeBytes ?? null,
    targetCategory: rule.targetCategory,
    targetDir: rule.targetDir.trim(),
    createdAt: existing ? existing.createdAt : rule.createdAt || now,
    updatedAt: now,
  };
  state.rules = existing
    ? state.rules.map((r) => (r.id === id ? normalized : r))
    : [...state.rules, normalized];
  writePreviewState(state);
  return normalized;
}

export async function ipcDeleteRule(id: string): Promise<void> {
  if (isTauriRuntime()) {
    await commands.deleteRule(id);
    return;
  }
  const state = readPreviewState();
  state.rules = state.rules.filter((r) => r.id !== id);
  writePreviewState(state);
}

export async function ipcReorderRules(
  orderedIds: string[],
): Promise<RoutingRule_Serialize[]> {
  if (isTauriRuntime()) {
    return commands.reorderRules(orderedIds);
  }
  const state = readPreviewState();
  const orderIndex = new Map(orderedIds.map((id, idx) => [id, idx]));
  const tailOffset = orderedIds.length;
  state.rules = state.rules.map((rule, idx) => ({
    ...rule,
    priority: orderIndex.has(rule.id)
      ? (orderIndex.get(rule.id) ?? idx)
      : tailOffset + idx,
    updatedAt: Date.now(),
  }));
  const sorted = sortRules(state.rules);
  state.rules = sorted;
  writePreviewState(state);
  return sorted;
}

export async function ipcRestoreBuiltinRules(): Promise<
  RoutingRule_Serialize[]
> {
  if (isTauriRuntime()) {
    return commands.restoreBuiltinRules();
  }
  const state = readPreviewState();
  const existingIds = new Set(state.rules.map((r) => r.id));
  const now = Date.now();
  let nextPrio =
    state.rules.reduce((max, r) => Math.max(max, r.priority), -1) + 1;
  const builtins = buildDefaultBuiltinPreviewRules(now).filter(
    (r) => !existingIds.has(r.id),
  );
  for (const b of builtins) {
    state.rules.push({ ...b, priority: nextPrio++ });
  }
  const sorted = sortRules(state.rules);
  state.rules = sorted;
  writePreviewState(state);
  return sorted;
}

export async function ipcExportRules(): Promise<string> {
  if (isTauriRuntime()) {
    return commands.exportRules();
  }
  const rules = sortRules(readPreviewState().rules);
  return JSON.stringify({ version: 1, rules }, null, 2);
}

export async function ipcImportRules(
  rawJson: string,
): Promise<RoutingRule_Serialize[]> {
  if (isTauriRuntime()) {
    return commands.importRules(rawJson);
  }
  const parsed = JSON.parse(rawJson) as {
    version?: number;
    rules?: RoutingRule_Deserialize[];
  };
  if (parsed.version !== 1 || !Array.isArray(parsed.rules)) {
    throw new Error("Invalid or unsupported routing rules export format");
  }
  for (const r of parsed.rules) {
    validatePreviewRule(r);
  }
  const state = readPreviewState();
  const now = Date.now();
  const existingMap = new Map(state.rules.map((r) => [r.id, r]));
  for (const incoming of parsed.rules) {
    const id = incoming.id.trim() || makePreviewId();
    const normalized: RoutingRule_Serialize = {
      id,
      name: incoming.name.trim(),
      enabled: incoming.enabled,
      priority: incoming.priority,
      conditionType: incoming.conditionType,
      pattern: incoming.pattern.trim(),
      minSizeBytes: incoming.minSizeBytes ?? null,
      maxSizeBytes: incoming.maxSizeBytes ?? null,
      targetCategory: incoming.targetCategory,
      targetDir: incoming.targetDir.trim(),
      createdAt: incoming.createdAt || now,
      updatedAt: now,
    };
    existingMap.set(id, normalized);
  }
  state.rules = sortRules(Array.from(existingMap.values()));
  writePreviewState(state);
  return state.rules;
}

export async function ipcGetTempCacheStats(): Promise<CacheStats> {
  if (isTauriRuntime()) {
    return commands.getTempCacheStats();
  }
  const state = readPreviewState();
  const clearableBytes = state.cacheBytes ?? 4_194_304;
  const activeCount = state.downloads.filter(
    (d) =>
      d.status === "downloading" ||
      d.status === "paused" ||
      d.status === "probing" ||
      d.status === "finalizing",
  ).length;
  const protectedBytes = activeCount * 262_144;
  return {
    path: state.settings.tempCachePath,
    totalBytes: clearableBytes + protectedBytes,
    clearableBytes,
    fileCount: (state.cacheFiles ?? 3) + activeCount,
  };
}

export async function ipcPurgeTempCache(): Promise<CacheStats> {
  if (isTauriRuntime()) {
    return commands.purgeTempCache();
  }
  const state = readPreviewState();
  state.cacheBytes = 0;
  state.cacheFiles = 0;
  writePreviewState(state);
  return ipcGetTempCacheStats();
}

export async function ipcGetPendingDetectedDownload(): Promise<DetectedDownloadPayload_Serialize | null> {
  if (isTauriRuntime()) {
    return commands.getPendingDetectedDownload();
  }
  const state = readPreviewState();
  return state.pendingDetected ?? null;
}

export async function ipcGetMiniWindowState(): Promise<MiniWindowState_Serialize | null> {
  if (isTauriRuntime()) {
    return commands.getMiniWindowState();
  }
  const state = readPreviewState();
  if (state.miniState) {
    if (
      state.miniState.downloadId &&
      (state.miniState.mode === "progress" ||
        state.miniState.mode === "completed")
    ) {
      const latest = state.downloads.find(
        (d) => d.id === state.miniState?.downloadId,
      );
      if (latest) {
        return {
          ...state.miniState,
          mode: latest.status === "completed" ? "completed" : "progress",
          download: latest,
          segments:
            state.segments?.[latest.id] ?? state.miniState.segments ?? [],
        };
      }
    }
    return {
      ...state.miniState,
      segments: state.miniState.segments ?? [],
    };
  }
  if (state.pendingDetected) {
    return {
      mode: "detected",
      detected: state.pendingDetected,
      downloadId: null,
      download: null,
      segments: [],
    };
  }
  return null;
}

export async function ipcFocusMainWindow(): Promise<void> {
  if (isTauriRuntime()) {
    await commands.focusMainWindow();
  }
}

export async function ipcOpenDetectedMiniWindow(url: string): Promise<void> {
  if (isTauriRuntime()) {
    await commands.openDetectedMiniWindow(url);
    return;
  }
  const state = readPreviewState();
  const fname = inferFilenameFromUrlClient(url);
  const routing = previewResolveRouting(
    state,
    state.settings.activeLibraryId,
    url,
    fname,
    null,
    null,
  );
  state.pendingDetected = {
    url,
    filename: fname,
    totalBytes: null,
    resumable: true,
    contentType: null,
    etag: null,
    headerSha256: null,
    category: routing.category,
    saveDir: routing.targetDir,
    matchedRuleId: routing.matchedRuleId,
    matchedRuleName: routing.matchedRuleName,
    probing: false,
    source: "clipboard",
    detectedAt: Date.now(),
    isVideoPage: false,
    qualityOptions: [],
  };
  writePreviewState(state);
}

export async function ipcResizeMiniWindowHeight(height: number): Promise<void> {
  if (isTauriRuntime()) {
    await commands.resizeMiniWindowHeight(height);
  }
}

export async function ipcDismissMiniWindow(): Promise<void> {
  if (isTauriRuntime()) {
    await commands.dismissMiniWindow();
    return;
  }
  const state = readPreviewState();
  state.pendingDetected = null;
  state.miniState = null;
  writePreviewState(state);
}

export async function ipcAcceptDetectedDownload(
  input: EnqueueDownloadInput_Deserialize,
  rememberExtension: boolean,
): Promise<DownloadItem_Serialize> {
  if (isTauriRuntime()) {
    return commands.acceptDetectedDownload(input, rememberExtension);
  }
  if (rememberExtension) {
    const filename =
      input.filenameOverride?.trim() || inferFilenameFromUrlClient(input.url);
    await ipcSaveExtensionRule(
      filename,
      input.category ?? "others",
      input.saveDir,
    );
  }
  const created = await ipcStartDownload(input);
  const shouldOpenProgress =
    !input.startPaused && !input.scheduleForNextWindow && !input.scheduledFor;
  if (shouldOpenProgress) {
    const state = readPreviewState();
    state.pendingDetected = null;
    state.miniState = {
      mode: created.status === "completed" ? "completed" : "progress",
      detected: null,
      downloadId: created.id,
      download: created,
      segments: state.segments?.[created.id] ?? [],
    };
    writePreviewState(state);
  } else {
    await ipcDismissMiniWindow();
  }
  return created;
}

export async function ipcGetNativeMessagingStatus(): Promise<NativeMessagingStatus> {
  if (isTauriRuntime()) {
    return commands.getNativeMessagingStatus();
  }
  return {
    hostName: "com.dropdock.host",
    chromiumExtensionId: "ffdpjpdblnadfdbgdmmmlhkkjmoldegn",
    firefoxExtensionId: "dropdock@dropdock.app",
    chromiumManifestPath:
      "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\NativeMessaging\\com.dropdock.host.chromium.json",
    firefoxManifestPath:
      "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\NativeMessaging\\com.dropdock.host.firefox.json",
    chromeRegistered: true,
    edgeRegistered: true,
    braveRegistered: true,
    firefoxRegistered: true,
    extensionBundleDir:
      "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\Extensions",
    chromiumExtensionDir:
      "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\Extensions\\chromium",
    firefoxExtensionPath:
      "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\Extensions\\firefox\\dropdock@dropdock.app.xpi",
    extensionFilesReady: true,
    externalExtensionRegistered: true,
  };
}

export async function ipcRepairBrowserIntegration(): Promise<NativeMessagingStatus> {
  if (isTauriRuntime()) {
    return commands.repairBrowserIntegration();
  }
  return ipcGetNativeMessagingStatus();
}

export async function ipcOpenExtensionFolder(
  browser: "chromium" | "firefox" | null = null,
): Promise<void> {
  if (isTauriRuntime()) {
    await commands.openExtensionFolder(browser);
  }
}

export async function ipcDetectInstalledBrowsers(): Promise<
  DetectedBrowserInfo_Serialize[]
> {
  if (isTauriRuntime()) {
    return commands.detectInstalledBrowsers();
  }
  return [
    {
      id: "chrome",
      name: "Google Chrome",
      installed: true,
      executablePath:
        "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
      profileDir:
        "C:\\Users\\DropDock\\AppData\\Local\\Google\\Chrome\\User Data",
      nativeHostRegistered: true,
      externalKeyRegistered: false,
      extensionInstalledInBrowser: false,
      extensionConnected: false,
      connectedVersion: null,
      storePublished: false,
      storeUrl: null,
      extensionSourcePath:
        "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\Extensions\\chromium",
      managementUrl: "chrome://extensions",
    },
    {
      id: "firefox",
      name: "Mozilla Firefox",
      installed: true,
      executablePath: "C:\\Program Files\\Mozilla Firefox\\firefox.exe",
      profileDir:
        "C:\\Users\\DropDock\\AppData\\Roaming\\Mozilla\\Firefox\\Profiles",
      nativeHostRegistered: true,
      externalKeyRegistered: false,
      extensionInstalledInBrowser: false,
      extensionConnected: false,
      connectedVersion: null,
      storePublished: false,
      storeUrl: null,
      extensionSourcePath:
        "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\Extensions\\firefox",
      managementUrl: "about:debugging#/runtime/this-firefox",
    },
    {
      id: "edge",
      name: "Microsoft Edge",
      installed: true,
      executablePath:
        "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
      profileDir:
        "C:\\Users\\DropDock\\AppData\\Local\\Microsoft\\Edge\\User Data",
      nativeHostRegistered: true,
      externalKeyRegistered: false,
      extensionInstalledInBrowser: false,
      extensionConnected: false,
      connectedVersion: null,
      storePublished: false,
      storeUrl: null,
      extensionSourcePath:
        "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\Extensions\\chromium",
      managementUrl: "edge://extensions",
    },
    {
      id: "brave",
      name: "Brave Browser",
      installed: false,
      executablePath: null,
      profileDir: null,
      nativeHostRegistered: false,
      externalKeyRegistered: false,
      extensionInstalledInBrowser: false,
      extensionConnected: false,
      connectedVersion: null,
      storePublished: false,
      storeUrl: null,
      extensionSourcePath:
        "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\Extensions\\chromium",
      managementUrl: "brave://extensions",
    },
    {
      id: "chromium",
      name: "Chromium",
      installed: false,
      executablePath: null,
      profileDir: null,
      nativeHostRegistered: false,
      externalKeyRegistered: false,
      extensionInstalledInBrowser: false,
      extensionConnected: false,
      connectedVersion: null,
      storePublished: false,
      storeUrl: null,
      extensionSourcePath:
        "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\Extensions\\chromium",
      managementUrl: "chrome://extensions",
    },
    {
      id: "vivaldi",
      name: "Vivaldi",
      installed: false,
      executablePath: null,
      profileDir: null,
      nativeHostRegistered: false,
      externalKeyRegistered: false,
      extensionInstalledInBrowser: false,
      extensionConnected: false,
      connectedVersion: null,
      storePublished: false,
      storeUrl: null,
      extensionSourcePath:
        "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\Extensions\\chromium",
      managementUrl: "vivaldi://extensions",
    },
    {
      id: "opera",
      name: "Opera",
      installed: false,
      executablePath: null,
      profileDir: null,
      nativeHostRegistered: false,
      externalKeyRegistered: false,
      extensionInstalledInBrowser: false,
      extensionConnected: false,
      connectedVersion: null,
      storePublished: false,
      storeUrl: null,
      extensionSourcePath:
        "C:\\Users\\DropDock\\AppData\\Local\\DropDock\\Extensions\\chromium",
      managementUrl: "opera://extensions",
    },
  ];
}

export async function ipcInstallBrowserExtension(
  browser: BrowserId,
): Promise<InstallBrowserExtensionResult_Serialize> {
  if (isTauriRuntime()) {
    return commands.installBrowserExtension(browser);
  }
  const browsers = await ipcDetectInstalledBrowsers();
  const target = browsers.find((b) => b.id === browser) ?? browsers[0];
  if (!target) {
    throw new Error("Browser not found");
  }
  const updated: DetectedBrowserInfo_Serialize = {
    ...target,
    nativeHostRegistered: true,
  };
  return {
    browser: updated,
    nativeHostRegistered: true,
    externalKeyRegistered: updated.externalKeyRegistered,
    launchedBrowser: target.installed,
    openedTarget: target.storeUrl ?? target.managementUrl,
    copiedPathToClipboard: true,
    firefoxXpiStaged: target.id === "firefox",
    statusMessage: `Native host registered for ${target.name}. Opened ${target.managementUrl} and copied extension folder path (${target.extensionSourcePath}) to clipboard.`,
  };
}

export async function ipcCheckForUpdates(): Promise<UpdateCheckStatus_Serialize> {
  if (isTauriRuntime()) {
    return commands.checkForUpdates();
  }
  return {
    status: "upToDate",
    currentVersion: APP_VERSION,
    latestVersion: null,
    notes: null,
    error: null,
  };
}

export async function ipcGetLastUpdateStatus(): Promise<UpdateCheckStatus_Serialize | null> {
  if (isTauriRuntime()) {
    return commands.getLastUpdateStatus();
  }
  return null;
}

export async function ipcInstallUpdate(): Promise<boolean> {
  if (isTauriRuntime()) {
    return commands.installUpdate();
  }
  return false;
}

export async function ipcPickTorrentFile(): Promise<string | null> {
  if (isTauriRuntime()) {
    return commands.pickTorrentFile();
  }
  return null;
}

function buildPreviewTorrentProbe(
  input: ProbeTorrentInput_Deserialize,
): TorrentProbeMetadata {
  const source = input.source.trim();
  const isMagnet = source.toLowerCase().startsWith("magnet:?");
  let name = "ubuntu-24.04-desktop";
  let infoHash = "cab507494d02ebb1178b38f2e9d7be299c86b862";

  if (isMagnet) {
    try {
      const params = new URLSearchParams(source.slice("magnet:?".length));
      const dn = params.get("dn")?.trim();
      if (dn) name = dn;
      const xt = params.get("xt")?.trim() ?? "";
      const m = /urn:btih:([a-fA-F0-9]{40}|[A-Z2-7]{32})/i.exec(xt);
      if (m?.[1]) infoHash = m[1].toLowerCase();
    } catch {
      // keep fallback metadata
    }
  } else if (source) {
    const cleanTail = source.split(/[\\/]/).pop() ?? source;
    const stripped = cleanTail.replace(/\.torrent$/i, "");
    if (stripped) name = stripped;
  }

  const files: TorrentFileEntry[] =
    isMagnet && !input.torrentBytesBase64
      ? []
      : [
          {
            index: 0,
            path: `${name}.iso`,
            sizeBytes: 1_572_864_000,
            selected: true,
          },
          {
            index: 1,
            path: "SHA256SUMS",
            sizeBytes: 2_048,
            selected: true,
          },
          {
            index: 2,
            path: "README.txt",
            sizeBytes: 4_096,
            selected: true,
          },
        ];
  const totalBytes = files.reduce((sum, f) => sum + f.sizeBytes, 0);
  return {
    name,
    infoHash,
    totalBytes,
    files,
    suggestedCategory: inferCategoryFromFilenameClient(files[0]?.path ?? name),
    isMagnet,
  };
}

export async function ipcProbeTorrent(
  input: ProbeTorrentInput_Deserialize,
): Promise<TorrentProbeMetadata> {
  if (isTauriRuntime()) {
    return commands.probeTorrent(input);
  }
  return buildPreviewTorrentProbe(input);
}

export async function ipcStartTorrent(
  input: EnqueueTorrentInput_Deserialize,
): Promise<DownloadItem_Serialize> {
  if (isTauriRuntime()) {
    return commands.startTorrent(input);
  }
  const state = readPreviewState();
  const probe = buildPreviewTorrentProbe({
    source: input.source,
    torrentBytesBase64: input.torrentBytesBase64 ?? null,
  });
  const selectedSet =
    input.selectedFileIndices && input.selectedFileIndices.length > 0
      ? new Set(input.selectedFileIndices)
      : null;
  const files: TorrentFileEntry[] = probe.files.map((f) => ({
    ...f,
    selected: selectedSet ? selectedSet.has(f.index) : f.selected,
  }));
  const selectedTotal = files
    .filter((f) => f.selected)
    .reduce((sum, f) => sum + f.sizeBytes, 0);
  const now = Date.now();
  const id = makePreviewId();
  const sep = input.saveDir.includes("/") ? "/" : "\\";
  const savePath = `${input.saveDir.replace(/[\\/]+$/, "")}${sep}${probe.name}`;
  const item: DownloadItem_Serialize = {
    id,
    libraryId: input.libraryId,
    url: input.source.trim(),
    finalUrl: null,
    filename: probe.name,
    savePath,
    tempPath: null,
    category: probe.suggestedCategory,
    status: input.startPaused ? "paused" : "downloading",
    totalBytes: selectedTotal > 0 ? selectedTotal : probe.totalBytes || null,
    downloadedBytes: 0,
    speedBytesPerSec: input.startPaused ? 0 : 2_621_440,
    resumable: true,
    etag: null,
    lastModified: null,
    mimeType: "application/x-bittorrent",
    referrer: null,
    userAgent: null,
    headersJson: "{}",
    expectedSha256: null,
    verifiedHash: null,
    integrityStatus: "none",
    errorMessage: null,
    priority: input.priority ?? 0,
    maxConnections: state.settings.connectionsPerDownload,
    scheduledFor: null,
    completedAt: null,
    createdAt: now,
    updatedAt: now,
    sourceKind: "torrent",
    torrentInfoHash: probe.infoHash,
    torrentFilesJson: JSON.stringify(files),
  };
  state.downloads = [item, ...state.downloads];
  state.torrentStats = {
    ...(state.torrentStats ?? {}),
    [id]: {
      infoHash: probe.infoHash,
      peersConnected: input.startPaused ? 0 : 14,
      seeders: input.startPaused ? 0 : 6,
      uploadSpeedBytesPerSec: input.startPaused ? 0 : 65_536,
      uploadedBytes: 0,
      seeding: false,
      files,
    },
  };
  writePreviewState(state);
  return item;
}

export async function ipcUpdateTorrentFiles(
  id: string,
  selectedIndices: number[],
): Promise<TorrentFileEntry[]> {
  if (isTauriRuntime()) {
    return commands.updateTorrentFiles(id, selectedIndices);
  }
  const state = readPreviewState();
  const idx = state.downloads.findIndex((d) => d.id === id);
  if (idx === -1) throw new Error("Download not found");
  const existing = state.downloads[idx];
  if (!existing) throw new Error("Download not found");
  const selectedSet = new Set(selectedIndices);
  let files: TorrentFileEntry[] = [];
  if (existing.torrentFilesJson) {
    try {
      const parsed = JSON.parse(existing.torrentFilesJson);
      if (Array.isArray(parsed)) {
        files = parsed.map((f: TorrentFileEntry) => ({
          ...f,
          selected: selectedSet.has(f.index),
        }));
      }
    } catch {
      files = [];
    }
  }
  const nextTotal = files
    .filter((f) => f.selected)
    .reduce((sum, f) => sum + f.sizeBytes, 0);
  state.downloads[idx] = {
    ...existing,
    totalBytes: files.length > 0 ? nextTotal : existing.totalBytes,
    torrentFilesJson: JSON.stringify(files),
    updatedAt: Date.now(),
  };
  if (state.torrentStats?.[id]) {
    state.torrentStats[id] = {
      ...state.torrentStats[id],
      files,
    };
  }
  writePreviewState(state);
  return files;
}

function csvEscapeCell(raw: string): string {
  if (/[,"\r\n]/.test(raw)) {
    return `"${raw.replace(/"/g, '""')}"`;
  }
  return raw;
}

export async function ipcExportHistoryReport(
  libraryId: string | null,
  format: HistoryExportFormat,
): Promise<string> {
  if (isTauriRuntime()) {
    return commands.exportHistoryReport(libraryId, format);
  }
  const state = readPreviewState();
  const sourceRows: DownloadHistoryItem_Serialize[] =
    state.history.length > 0
      ? state.history.filter((h) => !libraryId || h.libraryId === libraryId)
      : state.downloads
          .filter(
            (d) =>
              d.status === "completed" &&
              (!libraryId || d.libraryId === libraryId),
          )
          .map((d) => ({
            id: `hist-${d.id}`,
            downloadId: d.id,
            libraryId: d.libraryId,
            filename: d.filename,
            url: d.url,
            savePath: d.savePath,
            category: d.category,
            totalBytes: d.totalBytes ?? d.downloadedBytes,
            status: d.status,
            integrityStatus: d.integrityStatus,
            completedAt: d.completedAt ?? d.updatedAt,
          }));

  if (format === "json") {
    return JSON.stringify(sourceRows, null, 2);
  }
  const header =
    "id,downloadId,libraryId,filename,url,savePath,category,totalBytes,status,integrityStatus,completedAt\r\n";
  const lines = sourceRows.map((item) =>
    [
      csvEscapeCell(item.id),
      csvEscapeCell(item.downloadId ?? ""),
      csvEscapeCell(item.libraryId),
      csvEscapeCell(item.filename),
      csvEscapeCell(item.url),
      csvEscapeCell(item.savePath),
      csvEscapeCell(item.category),
      item.totalBytes !== null && item.totalBytes !== undefined
        ? String(item.totalBytes)
        : "",
      csvEscapeCell(item.status),
      csvEscapeCell(item.integrityStatus),
      String(item.completedAt),
    ].join(","),
  );
  return header + lines.join("\r\n") + (lines.length > 0 ? "\r\n" : "");
}

export async function ipcSaveTextExportFile(
  defaultFilename: string,
  content: string,
  extension: string,
): Promise<string | null> {
  if (isTauriRuntime()) {
    return commands.saveTextExportFile(defaultFilename, content, extension);
  }
  if (
    typeof document !== "undefined" &&
    typeof URL.createObjectURL === "function"
  ) {
    const mime =
      extension.toLowerCase() === "json"
        ? "application/json;charset=utf-8"
        : "text/csv;charset=utf-8";
    const blob = new Blob([content], { type: mime });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = defaultFilename;
    link.style.display = "none";
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  return defaultFilename;
}

export async function ipcStartRemoteControlServer(
  port = 6800,
  useHttps = false,
  pkcs12Path: string | null = null,
  pkcs12Password: string | null = null,
  authToken: string | null = null,
  deviceName: string | null = null,
): Promise<RemoteServerStatus> {
  if (isTauriRuntime()) {
    return commands.startRemoteControlServer(
      port,
      useHttps,
      pkcs12Path,
      pkcs12Password,
      authToken,
      deviceName,
    );
  }
  const scheme = useHttps ? "https" : "http";
  const wsScheme = useHttps ? "wss" : "ws";
  const name = deviceName?.trim() || "DropDock-PC";
  return {
    running: true,
    bindAddr: "0.0.0.0",
    port,
    wsPort: port + 1,
    useHttps,
    deviceName: name,
    remoteUiUrl: `${scheme}://127.0.0.1:${port}/remote`,
    jsonRpcUrl: `${scheme}://127.0.0.1:${port}/jsonrpc`,
    wsRpcUrl: `${wsScheme}://127.0.0.1:${port + 1}/ws`,
    mcpUrl: `${scheme}://127.0.0.1:${port}/mcp`,
  };
}

export async function ipcGetRemoteServerStatus(): Promise<RemoteServerStatus | null> {
  if (isTauriRuntime()) {
    return commands.getRemoteServerStatus();
  }
  return null;
}

export async function ipcGenerateDevicePairingCode(
  deviceName: string | null = null,
): Promise<PairingChallenge> {
  if (isTauriRuntime()) {
    return commands.generateDevicePairingCode(deviceName);
  }
  return {
    code: "482910",
    expiresAt: Math.floor(Date.now() / 1000) + 300,
    hostName: deviceName?.trim() || "DropDock-PC",
    port: 6800,
    useHttps: false,
  };
}

export async function ipcListPairedDevices(): Promise<PairedDevice[]> {
  if (isTauriRuntime()) {
    return commands.listPairedDevices();
  }
  return [
    {
      id: "preview-pixel-9",
      name: "Pixel 9 Pro",
      host: "192.168.1.42",
      port: 6800,
      useHttps: false,
      token: "preview-token",
      lastSeenAt: Math.floor(Date.now() / 1000),
      platform: "android",
    },
  ];
}

export async function ipcDiscoverLanDevices(): Promise<DiscoveredDevice[]> {
  if (isTauriRuntime()) {
    return commands.discoverLanDevices();
  }
  return [
    {
      name: "Workstation-LAN",
      host: "192.168.1.24",
      port: 6800,
      useHttps: false,
      version: "1.3.1",
      platform: "windows",
    },
  ];
}

export async function ipcSendUrlToDevice(
  deviceId: string,
  url: string,
  filename: string | null = null,
): Promise<void> {
  if (isTauriRuntime()) {
    await commands.sendUrlToDevice(deviceId, url, filename);
  }
}

export async function ipcHandoverFileToDevice(
  deviceId: string,
  filePath: string,
): Promise<HandoverRecord> {
  if (isTauriRuntime()) {
    return commands.handoverFileToDevice(deviceId, filePath);
  }
  return {
    id: "preview-handover-1",
    filename: filePath.split(/[\\/]/).pop() || "handover.bin",
    sizeBytes: 1024,
    sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    savedPath: filePath,
    fromDevice: "DropDock-PC",
    receivedAt: Math.floor(Date.now() / 1000),
  };
}

export async function ipcGetMcpCliInfo(): Promise<McpCliInfo> {
  if (isTauriRuntime()) {
    return commands.getMcpCliInfo();
  }
  return {
    cliPath: "C:\\Users\\User\\AppData\\Local\\DropDock\\dropdock-cli.exe",
    cliInstalled: true,
    dbPath: "C:\\Users\\User\\AppData\\Local\\DropDock\\dropdock.db",
    version: APP_VERSION,
  };
}

const PREVIEW_QUEUES_KEY = "dropdock-preview-queues-v1";
const PREVIEW_QUEUE_MAP_KEY = "dropdock-preview-queue-map-v1";

function readPreviewQueues(): DownloadQueue[] {
  const now = Date.now();
  const defaults: DownloadQueue[] = [
    {
      id: "main",
      name: "Main Queue",
      maxConcurrent: 3,
      speedLimitKbps: null,
      position: 0,
      isBuiltin: true,
      createdAt: now,
      updatedAt: now,
    },
    {
      id: "night",
      name: "Night Queue",
      maxConcurrent: 2,
      speedLimitKbps: null,
      position: 1,
      isBuiltin: true,
      createdAt: now,
      updatedAt: now,
    },
  ];
  if (typeof window === "undefined") return defaults;
  try {
    const raw = window.localStorage.getItem(PREVIEW_QUEUES_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as DownloadQueue[];
      if (Array.isArray(parsed) && parsed.length > 0) return parsed;
    }
  } catch {
    // ignore
  }
  return defaults;
}

export async function ipcListQueues(): Promise<DownloadQueue[]> {
  if (isTauriRuntime()) {
    return commands.listQueues();
  }
  return readPreviewQueues();
}

export async function ipcUpsertQueue(
  queue: DownloadQueue,
): Promise<DownloadQueue> {
  if (isTauriRuntime()) {
    return commands.upsertQueue(queue);
  }
  const existing = readPreviewQueues();
  const idx = existing.findIndex((q) => q.id === queue.id);
  const next = [...existing];
  if (idx >= 0) next[idx] = queue;
  else next.push(queue);
  try {
    window.localStorage.setItem(PREVIEW_QUEUES_KEY, JSON.stringify(next));
  } catch {
    // ignore
  }
  return queue;
}

export async function ipcDeleteQueue(id: string): Promise<void> {
  if (isTauriRuntime()) {
    await commands.deleteQueue(id);
    return;
  }
  const next = readPreviewQueues().filter((q) => q.id !== id || q.isBuiltin);
  try {
    window.localStorage.setItem(PREVIEW_QUEUES_KEY, JSON.stringify(next));
  } catch {
    // ignore
  }
}

export async function ipcListDownloadQueueMap(): Promise<
  Record<string, string>
> {
  if (isTauriRuntime()) {
    return commands.listDownloadQueueMap();
  }
  try {
    const raw = window.localStorage.getItem(PREVIEW_QUEUE_MAP_KEY);
    return raw ? (JSON.parse(raw) as Record<string, string>) : {};
  } catch {
    return {};
  }
}

export async function ipcAssignDownloadQueue(
  downloadId: string,
  queueId: string,
): Promise<void> {
  if (isTauriRuntime()) {
    await commands.assignDownloadQueue(downloadId, queueId);
    return;
  }
  const map = await ipcListDownloadQueueMap();
  map[downloadId] = queueId;
  try {
    window.localStorage.setItem(PREVIEW_QUEUE_MAP_KEY, JSON.stringify(map));
  } catch {
    // ignore
  }
}

export async function ipcReloadWebview(): Promise<void> {
  if (isTauriRuntime()) {
    await commands.reloadWebview();
    return;
  }
  if (typeof window !== "undefined") {
    window.location.reload();
  }
}

export async function ipcSaveExportTextFile(
  defaultFilename: string,
  content: string,
  extension: string,
): Promise<string | null> {
  if (isTauriRuntime()) {
    return commands.saveTextExportFile(defaultFilename, content, extension);
  }
  if (typeof document !== "undefined") {
    const blob = new Blob([content], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = defaultFilename;
    a.click();
    URL.revokeObjectURL(url);
  }
  return defaultFilename;
}

export async function ipcDiscoverLocalsendDevices(): Promise<DiscoveredDevice[]> {
  if (isTauriRuntime()) {
    return commands.discoverLocalsendDevices();
  }
  return [
    {
      name: "Pixel 9 (LocalSend)",
      host: "192.168.1.44",
      port: 53317,
      useHttps: false,
      version: "localsend/2.1",
      platform: "mobile",
    },
  ];
}

export async function ipcSearchHuggingfaceModels(
  query: string,
  limit: number | null = 15,
  mirrorBase: string | null = null,
): Promise<HuggingFaceModelSummary[]> {
  if (isTauriRuntime()) {
    return commands.searchHuggingfaceModels(query, limit, mirrorBase);
  }
  const q = query.trim().toLowerCase();
  const sample: HuggingFaceModelSummary[] = [
    {
      id: "Qwen/Qwen3-8B-GGUF",
      downloads: 482100,
      likes: 1940,
      gated: false,
      pipelineTag: "text-generation",
      lastModified: "2026-11-18T10:20:00Z",
    },
    {
      id: "bartowski/Llama-3.2-3B-Instruct-GGUF",
      downloads: 319400,
      likes: 880,
      gated: false,
      pipelineTag: "text-generation",
      lastModified: "2026-10-29T08:15:00Z",
    },
    {
      id: "meta-llama/Llama-3.3-70B-Instruct",
      downloads: 210500,
      likes: 2610,
      gated: true,
      pipelineTag: "text-generation",
      lastModified: "2026-11-04T14:00:00Z",
    },
  ];
  return q
    ? sample.filter((m) => m.id.toLowerCase().includes(q))
    : sample;
}

export async function ipcListHuggingfaceModelFiles(
  repoOrUrl: string,
  revision: string | null = "main",
  quantFilter: string | null = null,
  mirrorBase: string | null = null,
): Promise<HuggingFaceModelPlan> {
  if (isTauriRuntime()) {
    return commands.listHuggingfaceModelFiles(
      repoOrUrl,
      revision,
      quantFilter,
      mirrorBase,
    );
  }
  const base = (mirrorBase || "https://huggingface.co").replace(/\/+$/, "");
  const repoId = repoOrUrl.trim() || "Qwen/Qwen3-8B-GGUF";
  const allFiles = [
    {
      path: "Qwen3-8B-Q4_K_M.gguf",
      sizeBytes: 4928307200,
      sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
      downloadUrl: `${base}/${repoId}/resolve/${revision || "main"}/Qwen3-8B-Q4_K_M.gguf`,
      isGguf: true,
      quantization: "Q4_K_M",
    },
    {
      path: "Qwen3-8B-Q8_0.gguf",
      sizeBytes: 8709120000,
      sha256: "8c6976e5b5410415bde908bd4dee15dfb167a9c873fc4bb8a81f6f2ab448a918",
      downloadUrl: `${base}/${repoId}/resolve/${revision || "main"}/Qwen3-8B-Q8_0.gguf`,
      isGguf: true,
      quantization: "Q8_0",
    },
  ];
  const filtered = quantFilter
    ? allFiles.filter(
        (f) => f.quantization?.toLowerCase() === quantFilter.toLowerCase(),
      )
    : allFiles;
  return {
    repoId,
    revision: revision || "main",
    mirrorBaseUrl: base,
    files: filtered,
    ggufVariants: ["Q4_K_M", "Q8_0"],
  };
}

export async function ipcGetLmStudioModelsDir(): Promise<string | null> {
  if (isTauriRuntime()) {
    return commands.getLmStudioModelsDir();
  }
  return "C:\\Users\\DropDock\\.lmstudio\\models";
}

export async function ipcConvertOrShrinkMedia(
  inputPath: string,
  outputPath: string | null = null,
  format: MediaConvertFormat | null = "mp4",
  targetMb: number | null = null,
): Promise<MediaToolResult> {
  if (isTauriRuntime()) {
    return commands.convertOrShrinkMedia(
      inputPath,
      outputPath,
      format,
      targetMb,
    );
  }
  return {
    outputPath: outputPath || inputPath.replace(/\.[^.]+$/, targetMb ? `-${Math.round(targetMb)}mb.mp4` : `.${format || "mp4"}`),
    sizeBytes: targetMb ? Math.round(targetMb * 1024 * 1024 * 0.92) : 12_582_912,
    targetBytes: targetMb ? Math.round(targetMb * 1024 * 1024) : null,
    videoBitrateKbps: targetMb ? 1450 : null,
  };
}
