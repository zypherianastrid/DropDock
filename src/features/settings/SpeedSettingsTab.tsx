import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { AppSettings_Serialize, ProxyMode } from "../../lib/bindings";
import {
  Button,
  Card,
  IconAutorenew,
  IconCallSplit,
  IconDownload,
  IconGraphicEq,
  IconHubOutline,
  IconNetworkCheck,
  IconSpeedOutline,
  IconUpload,
  IconVpnLock,
  NumberStepper,
  SegmentedControl,
  Select,
  Slider,
  Switch,
  TextField,
} from "../../ui";
import { SettingsRow } from "./SettingsRow";

export interface SpeedSettingsTabProps {
  settings: AppSettings_Serialize;
  onPatch: (patch: Partial<AppSettings_Serialize>) => void;
}

export function SpeedSettingsTab({ settings, onPatch }: SpeedSettingsTabProps) {
  const { t } = useTranslation();

  const speedMode = settings.speedLimitKbps === null ? "uncapped" : "custom";
  const [speedDraft, setSpeedDraft] = useState(
    String(settings.speedLimitKbps ?? 5120),
  );
  const [speedError, setSpeedError] = useState<string | null>(null);
  const [sliderDraft, setSliderDraft] = useState(
    settings.speedLimitKbps ?? 5120,
  );
  const [throttleDraft, setThrottleDraft] = useState(
    settings.adaptiveThrottlePercent,
  );

  const [proxyModeDraft, setProxyModeDraft] = useState<ProxyMode>(
    settings.proxyMode,
  );
  const [proxyHostDraft, setProxyHostDraft] = useState(settings.proxyHost);
  const [proxyPortDraft, setProxyPortDraft] = useState(
    String(settings.proxyPort),
  );
  const [proxyUserDraft, setProxyUserDraft] = useState(
    settings.proxyUsername ?? "",
  );
  const [proxyPassDraft, setProxyPassDraft] = useState(
    settings.proxyPassword ?? "",
  );
  const [proxyHostError, setProxyHostError] = useState<string | null>(null);
  const [proxyPortError, setProxyPortError] = useState<string | null>(null);
  const [torrentUpDraft, setTorrentUpDraft] = useState(
    settings.torrentUploadLimitKbps !== null &&
      settings.torrentUploadLimitKbps !== undefined
      ? String(settings.torrentUploadLimitKbps)
      : "",
  );

  useEffect(() => {
    setTorrentUpDraft(
      settings.torrentUploadLimitKbps !== null &&
        settings.torrentUploadLimitKbps !== undefined
        ? String(settings.torrentUploadLimitKbps)
        : "",
    );
  }, [settings.torrentUploadLimitKbps]);

  useEffect(() => {
    if (settings.speedLimitKbps !== null) {
      setSpeedDraft(String(settings.speedLimitKbps));
      setSliderDraft(settings.speedLimitKbps);
    }
  }, [settings.speedLimitKbps]);

  useEffect(() => {
    setThrottleDraft(settings.adaptiveThrottlePercent);
  }, [settings.adaptiveThrottlePercent]);

  useEffect(() => {
    setProxyModeDraft(settings.proxyMode);
    setProxyHostDraft(settings.proxyHost);
    setProxyPortDraft(String(settings.proxyPort));
    setProxyUserDraft(settings.proxyUsername ?? "");
    setProxyPassDraft(settings.proxyPassword ?? "");
  }, [
    settings.proxyHost,
    settings.proxyMode,
    settings.proxyPassword,
    settings.proxyPort,
    settings.proxyUsername,
  ]);

  const handleSpeedModeChange = (mode: "uncapped" | "custom") => {
    setSpeedError(null);
    if (mode === "uncapped") {
      onPatch({ speedLimitKbps: null });
      return;
    }
    const parsed = Number.parseInt(speedDraft, 10);
    const nextKbps = Number.isFinite(parsed) && parsed > 0 ? parsed : 5120;
    setSpeedDraft(String(nextKbps));
    setSliderDraft(nextKbps);
    onPatch({ speedLimitKbps: nextKbps });
  };

  const commitSpeedDraft = () => {
    const parsed = Number.parseInt(speedDraft.trim(), 10);
    if (!Number.isFinite(parsed) || parsed <= 0) {
      setSpeedError(t("settings.bandwidth.speedLimitError"));
      return;
    }
    setSpeedError(null);
    setSliderDraft(parsed);
    onPatch({ speedLimitKbps: parsed });
  };

  const handleProxyModeChange = (mode: ProxyMode) => {
    setProxyModeDraft(mode);
    setProxyHostError(null);
    setProxyPortError(null);
    if (mode === "system" || mode === "direct") {
      onPatch({ proxyMode: mode });
      return;
    }
    const portNum = Number.parseInt(proxyPortDraft.trim(), 10);
    if (
      proxyHostDraft.trim().length > 0 &&
      Number.isFinite(portNum) &&
      portNum >= 1 &&
      portNum <= 65535
    ) {
      onPatch({
        proxyMode: mode,
        proxyHost: proxyHostDraft.trim(),
        proxyPort: portNum,
        proxyUsername: proxyUserDraft.trim() || null,
        proxyPassword: proxyPassDraft || null,
      });
    }
  };

  const commitProxySettings = () => {
    const trimmedHost = proxyHostDraft.trim();
    const portNum = Number.parseInt(proxyPortDraft.trim(), 10);
    let hasError = false;
    if (!trimmedHost) {
      setProxyHostError(t("settings.bandwidth.proxyHostError"));
      hasError = true;
    } else {
      setProxyHostError(null);
    }
    if (!Number.isFinite(portNum) || portNum < 1 || portNum > 65535) {
      setProxyPortError(t("settings.bandwidth.proxyPortError"));
      hasError = true;
    } else {
      setProxyPortError(null);
    }
    if (hasError) return;
    onPatch({
      proxyMode: proxyModeDraft,
      proxyHost: trimmedHost,
      proxyPort: portNum,
      proxyUsername: proxyUserDraft.trim() || null,
      proxyPassword: proxyPassDraft || null,
    });
  };

  const mbpsEquivalent =
    settings.speedLimitKbps !== null
      ? `${(settings.speedLimitKbps / 1024).toFixed(1)} MB/s`
      : null;

  return (
    <div className="flex flex-col gap-gutter-xl">
      <Card
        variant="outlined"
        title={t("settings.bandwidth.title")}
        description={t("settings.bandwidth.subtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <div className="py-gutter-md first:pt-0 flex flex-col gap-gutter-md">
            <SettingsRow
              icon={<IconSpeedOutline className="w-4 h-4" />}
              title={t("settings.bandwidth.speedLimit")}
              description={t("settings.bandwidth.speedLimitDesc")}
            >
              <SegmentedControl<"uncapped" | "custom">
                aria-label={t("settings.bandwidth.speedLimit")}
                value={speedMode}
                onChange={handleSpeedModeChange}
                options={[
                  {
                    value: "uncapped",
                    label: t("settings.bandwidth.uncapped"),
                  },
                  {
                    value: "custom",
                    label: t("settings.bandwidth.custom"),
                  },
                ]}
              />
            </SettingsRow>

            {speedMode === "custom" ? (
              <div className="pl-7 flex flex-col gap-gutter-md pt-gutter-xs">
                <div className="flex flex-wrap items-end gap-gutter-md">
                  <div className="w-56">
                    <TextField
                      label={t("settings.bandwidth.speedLimitValue")}
                      value={speedDraft}
                      onChange={(val) => {
                        setSpeedDraft(val);
                        setSpeedError(null);
                      }}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") commitSpeedDraft();
                      }}
                      mono
                      inputMode="numeric"
                      errorMessage={speedError ?? undefined}
                      trailingElement={
                        <span className="font-mono text-mono-xs text-dd-text-muted">
                          KB/s
                        </span>
                      }
                    />
                  </div>
                  <Button variant="secondary" onPress={commitSpeedDraft}>
                    {t("settings.applyAction")}
                  </Button>
                  {mbpsEquivalent ? (
                    <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums pb-2">
                      ≈ {mbpsEquivalent}
                    </span>
                  ) : null}
                </div>

                <Slider
                  aria-label={t("settings.bandwidth.speedLimitSlider")}
                  minValue={256}
                  maxValue={51200}
                  step={256}
                  value={Math.min(51200, Math.max(256, sliderDraft))}
                  onChange={(value) => {
                    setSliderDraft(value);
                    setSpeedDraft(String(value));
                    setSpeedError(null);
                  }}
                  onChangeEnd={(value) => {
                    onPatch({ speedLimitKbps: value });
                  }}
                  formatValue={(val) => `${val.toLocaleString()} KB/s`}
                  className="max-w-md"
                />
              </div>
            ) : null}
          </div>

          <div className="py-gutter-md last:pb-0 flex flex-col gap-gutter-md">
            <SettingsRow
              icon={<IconGraphicEq className="w-4 h-4" />}
              title={t("settings.bandwidth.adaptiveThrottle")}
              description={t("settings.bandwidth.adaptiveThrottleDesc")}
            >
              <Switch
                aria-label={t("settings.bandwidth.adaptiveThrottle")}
                isSelected={settings.adaptiveThrottling}
                onChange={(adaptiveThrottling) =>
                  onPatch({ adaptiveThrottling })
                }
              />
            </SettingsRow>

            {settings.adaptiveThrottling ? (
              <div className="pl-7 max-w-md">
                <Slider
                  label={t("settings.bandwidth.adaptivePercent")}
                  minValue={5}
                  maxValue={90}
                  step={5}
                  value={throttleDraft}
                  onChange={setThrottleDraft}
                  onChangeEnd={(adaptiveThrottlePercent) =>
                    onPatch({ adaptiveThrottlePercent })
                  }
                  formatValue={(v) => `${v}%`}
                />
              </div>
            ) : null}
          </div>
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.bandwidth.connectionsTitle")}
        description={t("settings.bandwidth.connectionsSubtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <SettingsRow
            icon={<IconCallSplit className="w-4 h-4" />}
            title={t("settings.bandwidth.connectionsPerDownload")}
            description={t("settings.bandwidth.connectionsPerDownloadDesc")}
          >
            <NumberStepper
              aria-label={t("settings.bandwidth.connectionsPerDownload")}
              value={settings.connectionsPerDownload}
              minValue={1}
              maxValue={32}
              onChange={(val) => {
                if (Number.isFinite(val)) {
                  const patch: Partial<AppSettings_Serialize> = {
                    connectionsPerDownload: val,
                  };
                  if (settings.totalConnections < val) {
                    patch.totalConnections = val;
                  }
                  onPatch(patch);
                }
              }}
            />
          </SettingsRow>

          {settings.connectionsPerDownload > settings.totalConnections ? (
            <div className="py-gutter-sm flex flex-wrap items-center justify-between gap-gutter-sm text-dd-warning">
              <span className="font-body text-body-sm">
                {t("settings.bandwidth.totalConnectionsMismatch", {
                  per: settings.connectionsPerDownload,
                  total: settings.totalConnections,
                })}
              </span>
              <Button
                variant="secondary"
                size="sm"
                onPress={() =>
                  onPatch({ totalConnections: settings.connectionsPerDownload })
                }
              >
                {t("settings.bandwidth.syncTotalConnections", {
                  count: settings.connectionsPerDownload,
                })}
              </Button>
            </div>
          ) : null}

          <SettingsRow
            icon={<IconDownload className="w-4 h-4" />}
            title={t("settings.bandwidth.simultaneousDownloads")}
            description={t("settings.bandwidth.simultaneousDownloadsDesc")}
          >
            <NumberStepper
              aria-label={t("settings.bandwidth.simultaneousDownloads")}
              value={settings.simultaneousDownloads}
              minValue={1}
              maxValue={20}
              onChange={(val) => {
                if (Number.isFinite(val)) {
                  onPatch({ simultaneousDownloads: val });
                }
              }}
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconNetworkCheck className="w-4 h-4" />}
            title={t("settings.bandwidth.totalConnections")}
            description={t("settings.bandwidth.totalConnectionsDesc")}
          >
            <NumberStepper
              aria-label={t("settings.bandwidth.totalConnections")}
              value={settings.totalConnections}
              minValue={1}
              maxValue={128}
              onChange={(val) => {
                if (Number.isFinite(val)) {
                  const patch: Partial<AppSettings_Serialize> = {
                    totalConnections: val,
                  };
                  if (val < settings.connectionsPerDownload) {
                    patch.connectionsPerDownload = val;
                  }
                  onPatch(patch);
                }
              }}
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconAutorenew className="w-4 h-4" />}
            title={t("settings.bandwidth.autoRetry")}
            description={t("settings.bandwidth.autoRetryDesc")}
          >
            <Switch
              aria-label={t("settings.bandwidth.autoRetry")}
              isSelected={settings.autoRetryFailedSegments}
              onChange={(autoRetryFailedSegments) =>
                onPatch({ autoRetryFailedSegments })
              }
            />
          </SettingsRow>
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.bandwidth.proxyTitle")}
        description={t("settings.bandwidth.proxySubtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col gap-gutter-lg">
          <SettingsRow
            icon={<IconVpnLock className="w-4 h-4" />}
            title={t("settings.bandwidth.proxyMode")}
            description={t("settings.bandwidth.proxyModeDesc")}
          >
            <Select<ProxyMode>
              aria-label={t("settings.bandwidth.proxyMode")}
              selectedKey={proxyModeDraft}
              onSelectionChange={handleProxyModeChange}
              options={[
                { id: "system", label: t("settings.bandwidth.proxySystem") },
                { id: "http", label: t("settings.bandwidth.proxyHttp") },
                { id: "socks5", label: t("settings.bandwidth.proxySocks5") },
                { id: "direct", label: t("settings.bandwidth.proxyDirect") },
              ]}
              className="w-56"
            />
          </SettingsRow>

          {proxyModeDraft === "http" || proxyModeDraft === "socks5" ? (
            <div className="grid grid-cols-1 md:grid-cols-2 gap-gutter-md pt-gutter-sm border-t border-dd-border">
              <TextField
                label={t("settings.bandwidth.proxyHost")}
                value={proxyHostDraft}
                onChange={(val) => {
                  setProxyHostDraft(val);
                  setProxyHostError(null);
                }}
                placeholder="127.0.0.1"
                mono
                errorMessage={proxyHostError ?? undefined}
              />
              <TextField
                label={t("settings.bandwidth.proxyPort")}
                value={proxyPortDraft}
                onChange={(val) => {
                  setProxyPortDraft(val);
                  setProxyPortError(null);
                }}
                placeholder="8080"
                mono
                inputMode="numeric"
                errorMessage={proxyPortError ?? undefined}
              />
              <TextField
                label={t("settings.bandwidth.proxyUsername")}
                value={proxyUserDraft}
                onChange={setProxyUserDraft}
                placeholder={t("settings.bandwidth.optionalPlaceholder")}
              />
              <TextField
                label={t("settings.bandwidth.proxyPassword")}
                type="password"
                value={proxyPassDraft}
                onChange={setProxyPassDraft}
                placeholder={t("settings.bandwidth.optionalPlaceholder")}
              />
              <div className="md:col-span-2 flex justify-end">
                <Button variant="primary" onPress={commitProxySettings}>
                  {t("settings.bandwidth.saveProxy")}
                </Button>
              </div>
            </div>
          ) : null}
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.bandwidth.torrentTitle")}
        description={t("settings.bandwidth.torrentSubtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <SettingsRow
            icon={<IconHubOutline className="w-4 h-4" />}
            title={t("settings.bandwidth.torrentSeedAfterComplete")}
            description={t("settings.bandwidth.torrentSeedAfterCompleteDesc")}
          >
            <Switch
              aria-label={t("settings.bandwidth.torrentSeedAfterComplete")}
              isSelected={Boolean(settings.torrentSeedAfterComplete)}
              onChange={(torrentSeedAfterComplete) =>
                onPatch({ torrentSeedAfterComplete })
              }
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconUpload className="w-4 h-4" />}
            title={t("settings.bandwidth.torrentUploadLimit")}
            description={t("settings.bandwidth.torrentUploadLimitDesc")}
          >
            <div className="flex items-start gap-gutter-sm">
              <div className="w-40">
                <TextField
                  aria-label={t("settings.bandwidth.torrentUploadLimitKbps")}
                  value={torrentUpDraft}
                  onChange={setTorrentUpDraft}
                  placeholder={t("settings.bandwidth.uncapped")}
                  mono
                  inputMode="numeric"
                  trailingElement={
                    <span className="font-mono text-mono-xs text-dd-text-muted">
                      KB/s
                    </span>
                  }
                />
              </div>
              <Button
                variant="secondary"
                onPress={() => {
                  const trimmed = torrentUpDraft.trim();
                  if (!trimmed || trimmed === "0") {
                    setTorrentUpDraft("");
                    onPatch({ torrentUploadLimitKbps: null });
                    return;
                  }
                  const parsed = Number.parseInt(trimmed, 10);
                  if (Number.isFinite(parsed) && parsed > 0) {
                    onPatch({ torrentUploadLimitKbps: parsed });
                  }
                }}
              >
                {t("settings.bandwidth.saveUploadCap")}
              </Button>
            </div>
          </SettingsRow>
        </div>
      </Card>
    </div>
  );
}
