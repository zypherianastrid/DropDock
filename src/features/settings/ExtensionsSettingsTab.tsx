import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  AppSettings_Serialize,
  BrowserId,
  DetectedBrowserInfo_Serialize,
  DiscoveredDevice,
  InstallBrowserExtensionResult_Serialize,
  PairedDevice,
  PairingChallenge,
  RemoteServerStatus,
} from "../../lib/bindings";
import {
  ipcDetectInstalledBrowsers,
  ipcDiscoverLanDevices,
  ipcDiscoverLocalsendDevices,
  ipcGenerateDevicePairingCode,
  ipcGetRemoteServerStatus,
  ipcInstallBrowserExtension,
  ipcListPairedDevices,
  ipcOpenExtensionFolder,
  ipcStartRemoteControlServer,
} from "../../lib/ipc";
import {
  addToast,
  Badge,
  Button,
  Card,
  IconAdd,
  IconBrowserBrave,
  IconBrowserChrome,
  IconBrowserEdge,
  IconBrowserFirefox,
  IconBrowserOpera,
  IconBrowserVivaldi,
  IconCheckCircleOutline,
  IconContentCopyOutline,
  IconExtensionOutline,
  IconFolderOpenOutline,
  IconInfoOutline,
  IconSyncOutline,
  Switch,
  TextField,
} from "../../ui";
import { SettingsRow } from "./SettingsRow";

export interface ExtensionsSettingsTabProps {
  settings: AppSettings_Serialize;
  onPatch: (patch: Partial<AppSettings_Serialize>) => void;
}

function renderBrowserLogo(id: BrowserId) {
  const cls = "w-4 h-4";
  switch (id) {
    case "chrome":
    case "chromium":
      return <IconBrowserChrome aria-hidden="true" className={cls} />;
    case "firefox":
      return <IconBrowserFirefox aria-hidden="true" className={cls} />;
    case "edge":
      return <IconBrowserEdge aria-hidden="true" className={cls} />;
    case "brave":
      return <IconBrowserBrave aria-hidden="true" className={cls} />;
    case "vivaldi":
      return <IconBrowserVivaldi aria-hidden="true" className={cls} />;
    case "opera":
      return <IconBrowserOpera aria-hidden="true" className={cls} />;
  }
}

export function ExtensionsSettingsTab({
  settings,
  onPatch,
}: ExtensionsSettingsTabProps) {
  const { t } = useTranslation();
  const [browsers, setBrowsers] = useState<DetectedBrowserInfo_Serialize[]>([]);
  const [selectedBrowser, setSelectedBrowser] = useState<BrowserId>("chrome");
  const [scanning, setScanning] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [installResult, setInstallResult] =
    useState<InstallBrowserExtensionResult_Serialize | null>(null);
  const [minSizeDraft, setMinSizeDraft] = useState(
    String(settings.minimumInterceptSizeKb),
  );
  const [minSizeError, setMinSizeError] = useState<string | null>(null);
  const [remotePortDraft, setRemotePortDraft] = useState("6800");
  const [remoteTokenDraft, setRemoteTokenDraft] = useState("");
  const [remoteHttps, setRemoteHttps] = useState(false);
  const [remoteStatus, setRemoteStatus] = useState<RemoteServerStatus | null>(null);
  const [pairingChallenge, setPairingChallenge] = useState<PairingChallenge | null>(null);
  const [pairedDevices, setPairedDevices] = useState<PairedDevice[]>([]);
  const [discoveredDevices, setDiscoveredDevices] = useState<DiscoveredDevice[]>([]);
  const [webhookUrlDraft, setWebhookUrlDraft] = useState(
    settings.webhookUrl ?? "",
  );
  const [webhookSecretDraft, setWebhookSecretDraft] = useState(
    settings.webhookSecret ?? "",
  );

  useEffect(() => {
    setWebhookUrlDraft(settings.webhookUrl ?? "");
  }, [settings.webhookUrl]);

  useEffect(() => {
    setWebhookSecretDraft(settings.webhookSecret ?? "");
  }, [settings.webhookSecret]);

  useEffect(() => {
    void ipcGetRemoteServerStatus()
      .then((s) => {
        if (s) setRemoteStatus(s);
      })
      .catch(() => {});
    void ipcListPairedDevices().then(setPairedDevices).catch(() => {});
  }, []);

  const handleStartRemote = async () => {
    const portNum = Number.parseInt(remotePortDraft, 10) || 6800;
    try {
      const status = await ipcStartRemoteControlServer(
        portNum,
        remoteHttps,
        null,
        null,
        remoteTokenDraft.trim() || null,
        "DropDock-PC",
      );
      setRemoteStatus(status);
      addToast({ title: t("settings.extensions.remoteStartedToast"), tone: "success" });
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    }
  };

  const handleGeneratePairing = async () => {
    try {
      const ch = await ipcGenerateDevicePairingCode("DropDock-PC");
      setPairingChallenge(ch);
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    }
  };

  const handleDiscoverDevices = async () => {
    try {
      const found = await ipcDiscoverLanDevices();
      setDiscoveredDevices(found);
      const paired = await ipcListPairedDevices();
      setPairedDevices(paired);
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    }
  };

  const handleDiscoverLocalSend = async () => {
    try {
      const peers = await ipcDiscoverLocalsendDevices();
      setDiscoveredDevices((prev) => {
        const merged = [...prev];
        for (const p of peers) {
          if (!merged.some((x) => x.host === p.host && x.port === p.port)) {
            merged.push(p);
          }
        }
        return merged;
      });
      addToast({
        title: t("settings.extensions.localSendFoundToast", {
          count: peers.length,
        }),
        tone: peers.length > 0 ? "success" : "info",
      });
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    }
  };

  useEffect(() => {
    setMinSizeDraft(String(settings.minimumInterceptSizeKb));
  }, [settings.minimumInterceptSizeKb]);

  const scanBrowsers = useCallback(async () => {
    setScanning(true);
    try {
      const detected = await ipcDetectInstalledBrowsers();
      setBrowsers(detected);
      setSelectedBrowser((prev) => {
        if (detected.some((b) => b.id === prev && b.installed)) return prev;
        return detected.find((b) => b.installed)?.id ?? "chrome";
      });
    } catch {
      // Preview or host failure safely leaves empty list
    } finally {
      setScanning(false);
    }
  }, []);

  useEffect(() => {
    void scanBrowsers();
  }, [scanBrowsers]);

  // Poll silently every 2s while mounted if any installed browser isn't connected yet (MDM pattern),
  // so status automatically updates as soon as the extension finishes loading & pings the host.
  const needsLivePoll = browsers.some(
    (b) => b.installed && !b.extensionConnected,
  );
  useEffect(() => {
    if (!needsLivePoll) return;
    let ticks = 0;
    let inFlight = false;
    const timer = window.setInterval(() => {
      if (document.hidden || inFlight) return;
      ticks += 1;
      if (ticks > 20) {
        window.clearInterval(timer);
        return;
      }
      inFlight = true;
      void ipcDetectInstalledBrowsers()
        .then((detected) => setBrowsers(detected))
        .catch(() => {})
        .finally(() => {
          inFlight = false;
        });
    }, 3000);
    return () => window.clearInterval(timer);
  }, [needsLivePoll]);

  const activeBrowser =
    browsers.find((b) => b.id === selectedBrowser) ?? browsers[0] ?? null;

  const handleInstallSelected = async () => {
    if (!activeBrowser) return;
    setInstalling(true);
    setInstallResult(null);
    try {
      const res = await ipcInstallBrowserExtension(activeBrowser.id);
      setInstallResult(res);
      setBrowsers((prev) =>
        prev.map((b) => (b.id === res.browser.id ? res.browser : b)),
      );
      if (res.browser.extensionInstalledInBrowser) {
        addToast({
          title: t("settings.extensions.addedToast", {
            browser: res.browser.name,
          }),
          tone: "success",
        });
      } else if (res.browser.storePublished) {
        addToast({
          title: t("settings.extensions.storeOpenedToast", {
            browser: res.browser.name,
          }),
          tone: "info",
        });
      } else {
        addToast({
          title: t("settings.extensions.manualOpenedToast", {
            browser: res.browser.name,
            url: res.browser.managementUrl,
          }),
          tone: "info",
        });
      }
    } catch (err) {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    } finally {
      setInstalling(false);
    }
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

  const installedBrowsers = browsers.filter((b) => b.installed);
  const missingBrowsers = browsers.filter((b) => !b.installed);

  const renderBrowserRow = (browser: DetectedBrowserInfo_Serialize) => {
    const isSelected = browser.id === selectedBrowser;
    return (
      <div
        key={browser.id}
        className={`flex items-center justify-between gap-gutter-md px-gutter-lg py-gutter-md transition-colors duration-100 ease-state-change ${
          isSelected
            ? "bg-dd-surface-container/80"
            : "bg-dd-surface hover:bg-dd-surface-low/80"
        }`}
      >
        <Button
          variant="ghost"
          onPress={() => {
            setSelectedBrowser(browser.id);
            setInstallResult(null);
          }}
          aria-pressed={isSelected}
          className="flex-1 h-auto p-0 justify-start text-left hover:bg-transparent min-w-0"
        >
          <div className="flex items-center gap-gutter-md w-full min-w-0">
            <span
              className={`w-8 h-8 rounded-md border flex items-center justify-center shrink-0 transition-colors duration-100 ease-state-change ${
                isSelected
                  ? "bg-dd-primary text-dd-on-primary border-transparent"
                  : "bg-dd-surface-container text-dd-text-secondary border-dd-border"
              }`}
            >
              {renderBrowserLogo(browser.id)}
            </span>

            <div className="flex flex-col min-w-0 flex-1">
              <div className="flex items-center gap-gutter-sm min-w-0">
                <span className="font-label text-label-lg text-dd-text truncate">
                  {browser.name}
                </span>
                {browser.nativeHostRegistered ? (
                  <span className="font-mono text-mono-xs text-dd-text-muted shrink-0">
                    · {t("settings.extensions.hostRegistered")}
                  </span>
                ) : null}
              </div>
              <span className="font-mono text-mono-xs text-dd-text-muted truncate">
                {browser.executablePath ??
                  t("settings.extensions.notFoundBadge")}
              </span>
            </div>
          </div>
        </Button>

        <div className="flex items-center gap-gutter-md shrink-0">
          <span className="inline-flex items-center gap-1.5 font-label text-label-sm text-dd-text-secondary tabular-nums">
            <span
              className={`w-1.5 h-1.5 rounded-full ${
                browser.extensionInstalledInBrowser
                  ? "bg-dd-success"
                  : browser.installed
                    ? "bg-dd-text-secondary"
                    : "bg-dd-text-muted/40"
              }`}
            />
            <span>
              {browser.extensionConnected
                ? browser.connectedVersion
                  ? `${t("settings.extensions.connectedBadge")} · v${browser.connectedVersion}`
                  : t("settings.extensions.connectedBadge")
                : browser.extensionInstalledInBrowser
                  ? t("settings.extensions.installedBadge")
                  : browser.installed
                    ? t("settings.extensions.detectedBadge")
                    : t("settings.extensions.notFoundBadge")}
            </span>
          </span>
        </div>
      </div>
    );
  };

  return (
    <div className="flex flex-col gap-gutter-xl">
      <Card variant="outlined" className="p-gutter-xl">
        {/* Card Header + Re-scan action */}
        <div className="flex flex-wrap items-center justify-between gap-gutter-md pb-gutter-lg border-b border-dd-border">
          <div>
            <h2 className="font-heading text-heading-md text-dd-text">
              {t("settings.extensions.installerTitle")}
            </h2>
            <p className="font-body text-body-sm text-dd-text-muted tabular-nums">
              {t("settings.extensions.installerSubtitle", {
                count: installedBrowsers.length,
              })}
            </p>
          </div>
          <Button
            variant="secondary"
            size="sm"
            isDisabled={scanning}
            onPress={() => void scanBrowsers()}
          >
            <IconSyncOutline className="w-4 h-4" />
            <span>{t("settings.extensions.rescanAction")}</span>
          </Button>
        </div>

        {/* Detected Browsers List (Primary) */}
        <div className="mt-gutter-lg flex flex-col gap-gutter-md">
          {installedBrowsers.length > 0 ? (
            <div className="rounded-lg border border-dd-border divide-y divide-dd-border overflow-hidden">
              {installedBrowsers.map(renderBrowserRow)}
            </div>
          ) : null}

          {/* Action Deck for Selected Browser */}
          {activeBrowser ? (
            <div className="p-gutter-lg rounded-lg bg-dd-surface-low border border-dd-border flex flex-col gap-gutter-md">
              <div className="flex flex-wrap items-center justify-between gap-gutter-md">
                <div className="flex flex-col gap-0.5 min-w-0 flex-1">
                  <div className="flex items-center gap-gutter-sm">
                    <span className="font-title text-title-sm text-dd-text">
                      {activeBrowser.name}
                    </span>
                    <Badge
                      variant={
                        activeBrowser.nativeHostRegistered
                          ? "success"
                          : "neutral"
                      }
                    >
                      {activeBrowser.nativeHostRegistered
                        ? t("settings.extensions.hostRegistered")
                        : t("settings.extensions.hostPending")}
                    </Badge>
                  </div>
                  <span className="font-mono text-mono-xs text-dd-text-muted truncate">
                    {activeBrowser.extensionSourcePath}
                  </span>
                </div>

                <div className="flex items-center gap-gutter-sm shrink-0">
                  <Button
                    variant="secondary"
                    size="sm"
                    onPress={() =>
                      void ipcOpenExtensionFolder(
                        activeBrowser.id === "firefox" ? "firefox" : "chromium",
                      ).catch((err) =>
                        addToast({
                          title:
                            err instanceof Error ? err.message : String(err),
                          tone: "error",
                        }),
                      )
                    }
                  >
                    <IconFolderOpenOutline className="w-4 h-4" />
                    <span>{t("settings.extensions.openFolderAction")}</span>
                  </Button>
                  <Button
                    variant="secondary"
                    size="sm"
                    onPress={() => {
                      const path = activeBrowser.extensionSourcePath;
                      if (navigator.clipboard?.writeText) {
                        void navigator.clipboard.writeText(path).then(
                          () =>
                            addToast({
                              title: t("settings.extensions.pathCopiedToast"),
                              tone: "success",
                            }),
                          (err) =>
                            addToast({
                              title:
                                err instanceof Error ? err.message : String(err),
                              tone: "error",
                            }),
                        );
                      }
                    }}
                  >
                    <IconContentCopyOutline className="w-4 h-4" />
                    <span>{t("settings.extensions.copyPathAction")}</span>
                  </Button>
                  <Button
                    variant="primary"
                    size="sm"
                    isDisabled={installing || !activeBrowser.installed}
                    onPress={() => void handleInstallSelected()}
                  >
                    <IconAdd className="w-4 h-4" />
                    <span>
                      {installing
                        ? t("settings.extensions.addingAction")
                        : activeBrowser.storePublished
                          ? t("settings.extensions.addStoreAction")
                          : t("settings.extensions.addAction")}
                    </span>
                  </Button>
                </div>
              </div>

              {installResult ? (
                installResult.browser.extensionInstalledInBrowser ? (
                  <div className="pt-gutter-md border-t border-dd-border flex items-start gap-gutter-sm">
                    <IconCheckCircleOutline
                      aria-hidden="true"
                      className="w-4 h-4 text-dd-success shrink-0 mt-0.5"
                    />
                    <div className="flex flex-col gap-0.5 min-w-0">
                      <span className="font-label text-label-md text-dd-text">
                        {installResult.statusMessage}
                      </span>
                    </div>
                  </div>
                ) : (
                  <div className="pt-gutter-md border-t border-dd-border flex items-start gap-gutter-sm">
                    <IconInfoOutline
                      aria-hidden="true"
                      className="w-4 h-4 text-dd-primary shrink-0 mt-0.5"
                    />
                    <div className="flex flex-col gap-1.5 min-w-0">
                      <span className="font-label text-label-md text-dd-text">
                        {installResult.statusMessage}
                      </span>
                      {activeBrowser.storePublished ? (
                        <p className="font-body text-body-sm text-dd-text-muted">
                          {t("settings.extensions.storeStepsDesc", {
                            browser: activeBrowser.name,
                          })}
                        </p>
                      ) : (
                        <div className="flex flex-col gap-1">
                          <span className="font-label text-label-sm text-dd-text">
                            {activeBrowser.id === "firefox"
                              ? t("settings.extensions.firefoxStepsTitle", {
                                  browser: activeBrowser.name,
                                })
                              : t("settings.extensions.chromiumStepsTitle", {
                                  browser: activeBrowser.name,
                                })}
                          </span>
                          <ol className="list-decimal list-inside font-body text-body-sm text-dd-text-muted space-y-0.5">
                            <li>
                              {activeBrowser.id === "firefox"
                                ? t("settings.extensions.firefoxStep1")
                                : t("settings.extensions.chromiumStep1", {
                                    url: activeBrowser.managementUrl,
                                  })}
                            </li>
                            <li>
                              {activeBrowser.id === "firefox"
                                ? t("settings.extensions.firefoxStep2")
                                : t("settings.extensions.chromiumStep2")}
                            </li>
                            <li>
                              {activeBrowser.id === "firefox"
                                ? t("settings.extensions.firefoxStep3")
                                : t("settings.extensions.chromiumStep3")}
                            </li>
                          </ol>
                        </div>
                      )}
                    </div>
                  </div>
                )
              ) : (
                <p className="font-body text-body-sm text-dd-text-muted">
                  {activeBrowser.installed
                    ? activeBrowser.storePublished
                      ? t("settings.extensions.readyStoreDesc", {
                          browser: activeBrowser.name,
                        })
                      : activeBrowser.id === "firefox"
                        ? t("settings.extensions.readyFirefoxDesc")
                        : t("settings.extensions.readyChromiumDesc", {
                            url: activeBrowser.managementUrl,
                          })
                    : t("settings.extensions.notInstalledHint", {
                        browser: activeBrowser.name,
                      })}
                </p>
              )}
            </div>
          ) : null}

          {/* Not-Installed Browsers (Quiet secondary group) */}
          {missingBrowsers.length > 0 ? (
            <div className="flex flex-col gap-gutter-xs pt-gutter-xs">
              <span className="font-label text-label-sm text-dd-text-muted px-gutter-xs">
                {t("settings.extensions.unavailableGroup")}
              </span>
              <div className="rounded-lg border border-dd-border divide-y divide-dd-border overflow-hidden opacity-75">
                {missingBrowsers.map(renderBrowserRow)}
              </div>
            </div>
          ) : null}
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.extensions.interceptionTitle")}
        description={t("settings.extensions.interceptionSubtitle")}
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
        </div>
      </Card>

      {/* Remote Control, Automation API, aria2 JSON-RPC, MCP & Devices */}
      <Card
        variant="outlined"
        title={t("settings.extensions.remoteTitle")}
        description={t("settings.extensions.remoteSubtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <div className="py-gutter-md first:pt-0 flex flex-col gap-gutter-sm">
            <div className="flex flex-col gap-0.5">
              <span className="font-label text-label-lg text-dd-text">
                {t("settings.extensions.remoteServerLabel")}
              </span>
              <span className="font-body text-body-sm text-dd-text-muted">
                {t("settings.extensions.remoteServerDesc")}
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-gutter-sm pt-gutter-xs">
              <div className="w-24">
                <TextField
                  aria-label="Remote Port"
                  value={remotePortDraft}
                  onChange={setRemotePortDraft}
                  mono
                  inputMode="numeric"
                />
              </div>
              <div className="flex-1 min-w-[180px] max-w-xs">
                <TextField
                  aria-label="RPC Auth Token"
                  placeholder={t("settings.extensions.remoteTokenPlaceholder")}
                  value={remoteTokenDraft}
                  onChange={setRemoteTokenDraft}
                  mono
                />
              </div>
              <div className="flex items-center gap-2 shrink-0 px-1">
                <Switch
                  aria-label="HTTPS"
                  isSelected={remoteHttps}
                  onChange={setRemoteHttps}
                />
                <span className="font-label text-label-sm text-dd-text-secondary">
                  HTTPS
                </span>
              </div>
              <Button
                variant="primary"
                size="sm"
                onPress={() => void handleStartRemote()}
              >
                {remoteStatus?.running
                  ? t("settings.extensions.remoteRunningBtn")
                  : t("settings.extensions.remoteStartBtn")}
              </Button>
            </div>
            <span className="font-mono text-mono-xs text-dd-text-muted">
              {t("settings.extensions.openApiHint")}
            </span>
          </div>

          {remoteStatus ? (
            <div className="py-gutter-md flex flex-col gap-gutter-xs">
              <div className="flex flex-wrap items-center gap-gutter-xs">
                <Badge variant="success">{t("settings.extensions.remoteActiveBadge")}</Badge>
                <span className="font-mono text-mono-xs text-dd-text-muted">
                  Phone-to-PC: {remoteStatus.remoteUiUrl}
                </span>
              </div>
              <span className="font-mono text-mono-xs text-dd-text-muted">
                JSON-RPC (aria2): {remoteStatus.jsonRpcUrl} · WS: {remoteStatus.wsRpcUrl} · MCP: {remoteStatus.mcpUrl}
              </span>
            </div>
          ) : null}

          <SettingsRow
            title={t("settings.extensions.cliMcpLabel")}
            description={t("settings.extensions.cliMcpDesc")}
          >
            <code className="px-2 py-1 rounded bg-dd-surface-container font-mono text-mono-xs text-dd-text-secondary">
              dropdock-cli download &lt;url&gt; · dropdock-cli mcp
            </code>
          </SettingsRow>

          <div className="py-gutter-md flex flex-col gap-gutter-sm">
            <SettingsRow
              title={t("settings.extensions.webhooksLabel")}
              description={t("settings.extensions.webhooksDesc")}
            >
              <Switch
                aria-label={t("settings.extensions.webhooksLabel")}
                isSelected={Boolean(settings.webhookEnabled)}
                onChange={(webhookEnabled) => onPatch({ webhookEnabled })}
              />
            </SettingsRow>
            <div className="flex flex-wrap items-center gap-gutter-sm">
              <div className="flex-1 min-w-[220px]">
                <TextField
                  aria-label={t("settings.extensions.webhookUrlPlaceholder")}
                  placeholder={t("settings.extensions.webhookUrlPlaceholder")}
                  value={webhookUrlDraft}
                  onChange={setWebhookUrlDraft}
                  mono
                />
              </div>
              <div className="w-56">
                <TextField
                  aria-label={t("settings.extensions.webhookSecretPlaceholder")}
                  placeholder={t("settings.extensions.webhookSecretPlaceholder")}
                  type="password"
                  value={webhookSecretDraft}
                  onChange={setWebhookSecretDraft}
                  mono
                />
              </div>
              <Button
                variant="secondary"
                size="sm"
                onPress={() =>
                  onPatch({
                    webhookUrl: webhookUrlDraft.trim(),
                    webhookSecret: webhookSecretDraft.trim() || null,
                  })
                }
              >
                {t("settings.saveAction")}
              </Button>
            </div>
          </div>

          <SettingsRow
            title={t("settings.extensions.devicesLabel")}
            description={t("settings.extensions.devicesDesc")}
          >
            <div className="flex flex-wrap items-center gap-gutter-sm">
              <Button variant="secondary" size="sm" onPress={() => void handleGeneratePairing()}>
                {t("settings.extensions.pairCodeBtn")}
              </Button>
              <Button variant="secondary" size="sm" onPress={() => void handleDiscoverDevices()}>
                {t("settings.extensions.discoverBtn")}
              </Button>
              <Button variant="secondary" size="sm" onPress={() => void handleDiscoverLocalSend()}>
                {t("settings.extensions.discoverLocalSendBtn")}
              </Button>
              {pairingChallenge ? (
                <Badge variant="neutral" className="font-mono text-mono-sm tabular-nums">
                  {pairingChallenge.code}
                </Badge>
              ) : null}
            </div>
          </SettingsRow>

          {pairedDevices.length > 0 || discoveredDevices.length > 0 ? (
            <div className="pt-gutter-md flex flex-wrap gap-gutter-xs">
              {pairedDevices.map((d) => (
                <Badge key={d.id} variant="success">
                  {d.name} ({d.host}:{d.port})
                </Badge>
              ))}
              {discoveredDevices.map((d, idx) => (
                <Badge key={`${d.host}:${d.port}:${idx}`} variant="neutral">
                  LAN: {d.name} ({d.host}:{d.port})
                </Badge>
              ))}
            </div>
          ) : null}
        </div>
      </Card>
    </div>
  );
}
