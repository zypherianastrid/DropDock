import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { type SupportedLocale, setAppLocale } from "../../app/i18n";
import {
  ACCENT_OPTIONS,
  type AccentColor,
  type ThemePreference,
  useTheme,
} from "../../app/theme";
import type {
  AppSettings_Serialize,
  DefaultDownloadBehavior,
  UpdateCheckStatus_Serialize,
} from "../../lib/bindings";
import {
  ipcCheckForUpdates,
  ipcGetLastUpdateStatus,
  ipcInstallUpdate,
  isTauriRuntime,
} from "../../lib/ipc";
import { APP_VERSION, fetchAppMetadata } from "../../lib/tauri";
import {
  addToast,
  Badge,
  Button,
  Card,
  DropDockMark,
  IconCheck,
  IconContentPaste,
  IconDownload,
  IconLanguage,
  IconNotificationsOutline,
  IconPaletteOutline,
  IconPowerSettingsNew,
  IconSpeedOutline,
  IconSyncOutline,
  IconTableChartOutline,
  IconVolumeUpOutline,
  SegmentedControl,
  Select,
  Switch,
} from "../../ui";
import { ACCENT_ICONS } from "./accentIcons";
import { SettingsRow } from "./SettingsRow";

export interface GeneralSettingsTabProps {
  settings: AppSettings_Serialize;
  currentLocale: SupportedLocale;
  onPatch: (patch: Partial<AppSettings_Serialize>) => void;
}

function FlagUsIcon() {
  return (
    <svg
      viewBox="0 0 20 14"
      className="w-5 h-3.5 rounded-[2px] border border-dd-border shrink-0"
      aria-hidden="true"
    >
      <rect width="20" height="14" fill="#FFFFFF" />
      <rect y="0" width="20" height="2" fill="#B91C1C" />
      <rect y="4" width="20" height="2" fill="#B91C1C" />
      <rect y="8" width="20" height="2" fill="#B91C1C" />
      <rect y="12" width="20" height="2" fill="#B91C1C" />
      <rect width="9" height="8" fill="#1E3A8A" />
      <circle cx="2.5" cy="2.2" r="0.6" fill="#FFFFFF" />
      <circle cx="5.2" cy="2.2" r="0.6" fill="#FFFFFF" />
      <circle cx="3.8" cy="4" r="0.6" fill="#FFFFFF" />
      <circle cx="2.5" cy="5.8" r="0.6" fill="#FFFFFF" />
      <circle cx="5.2" cy="5.8" r="0.6" fill="#FFFFFF" />
    </svg>
  );
}

function FlagIdIcon() {
  return (
    <svg
      viewBox="0 0 20 14"
      className="w-5 h-3.5 rounded-[2px] border border-dd-border shrink-0"
      aria-hidden="true"
    >
      <rect width="20" height="7" fill="#DC2626" />
      <rect y="7" width="20" height="7" fill="#FFFFFF" />
    </svg>
  );
}

export function GeneralSettingsTab({
  settings,
  currentLocale,
  onPatch,
}: GeneralSettingsTabProps) {
  const { t } = useTranslation();
  const { setPreference, resolved, accent, setAccent } = useTheme();
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [appVersion, setAppVersion] = useState(APP_VERSION);
  const [updateStatus, setUpdateStatus] =
    useState<UpdateCheckStatus_Serialize | null>(null);

  useEffect(() => {
    let active = true;
    void fetchAppMetadata()
      .then((meta) => {
        if (active && meta?.version) setAppVersion(meta.version);
      })
      .catch(() => {});
    void ipcGetLastUpdateStatus()
      .then((cached) => {
        if (active && cached) setUpdateStatus(cached);
      })
      .catch(() => {});

    let unlisten: (() => void) | undefined;
    if (isTauriRuntime()) {
      void import("@tauri-apps/api/event").then(async ({ listen }) => {
        if (!active) return;
        unlisten = await listen<UpdateCheckStatus_Serialize>(
          "dropdock://update-checked",
          (ev) => {
            if (active && ev.payload) setUpdateStatus(ev.payload);
          },
        );
      });
    }

    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const handleCheckUpdates = () => {
    setCheckingUpdate(true);
    void ipcCheckForUpdates()
      .then((res) => {
        setUpdateStatus(res);
        if (res.status === "available" && res.latestVersion) {
          addToast({
            title: t("settings.updates.available", {
              version: res.latestVersion,
            }),
            tone: "info",
          });
        }
      })
      .catch((err) => {
        setUpdateStatus({
          status: "offline",
          currentVersion: appVersion,
          latestVersion: null,
          notes: null,
          error: err instanceof Error ? err.message : "Offline",
        });
      })
      .finally(() => {
        setCheckingUpdate(false);
      });
  };

  const handleInstallUpdate = () => {
    setInstallingUpdate(true);
    void ipcInstallUpdate()
      .catch((err) => {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      })
      .finally(() => {
        setInstallingUpdate(false);
      });
  };

  const handleThemeChange = (next: ThemePreference) => {
    setPreference(next);
    onPatch({ theme: next });
  };

  const handleLanguageChange = (next: SupportedLocale) => {
    void setAppLocale(next);
    onPatch({ language: next });
  };

  return (
    <div className="flex flex-col gap-gutter-xl">
      <Card
        variant="outlined"
        title={t("settings.appearance.title")}
        description={t("settings.appearance.subtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <SettingsRow
            icon={<IconPaletteOutline className="w-4 h-4" />}
            title={t("settings.appearance.theme")}
            description={t("settings.appearance.themeDesc")}
          >
            <SegmentedControl<ThemePreference>
              aria-label={t("settings.appearance.theme")}
              value={settings.theme}
              onChange={handleThemeChange}
              options={[
                {
                  value: "light",
                  label: t("settings.appearance.themeLight"),
                },
                {
                  value: "dark",
                  label: t("settings.appearance.themeDark"),
                },
                {
                  value: "system",
                  label: t("settings.appearance.themeSystem"),
                },
              ]}
            />
          </SettingsRow>

          <div className="py-gutter-md flex flex-col gap-gutter-md">
            <div className="flex flex-wrap items-center justify-between gap-gutter-md">
              <div className="flex items-start gap-gutter-md min-w-[240px] flex-1">
                <span className="mt-0.5 text-dd-text-muted shrink-0">
                  <IconPaletteOutline className="w-4 h-4" />
                </span>
                <div className="flex flex-col gap-0.5 min-w-0">
                  <span className="font-label text-label-lg text-dd-text">
                    {t("settings.appearance.accent")}
                  </span>
                  <span className="font-body text-body-sm text-dd-text-muted">
                    {t("settings.appearance.accentDesc")}
                  </span>
                </div>
              </div>
              <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums shrink-0">
                {t(`settings.appearance.accents.${accent}`)} ·{" "}
                {ACCENT_OPTIONS.length}
              </span>
            </div>

            <div
              role="group"
              aria-label={t("settings.appearance.accent")}
              className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6 xl:grid-cols-8 gap-gutter-sm"
            >
              {ACCENT_OPTIONS.map((opt) => {
                const isSelected = accent === opt.id;
                const swatch =
                  resolved === "dark" ? opt.swatchDark : opt.swatchLight;
                const label = t(`settings.appearance.accents.${opt.id}`);
                const AccentIcon = ACCENT_ICONS[opt.id];
                return (
                  <Button
                    key={opt.id}
                    variant="ghost"
                    size="sm"
                    aria-label={label}
                    aria-pressed={isSelected}
                    onPress={() => setAccent(opt.id as AccentColor)}
                    className={`h-8 w-full justify-start px-2 gap-2 rounded-lg border transition-colors min-w-0 ${
                      isSelected
                        ? "border-dd-primary bg-dd-accent-soft text-dd-text"
                        : "border-dd-border bg-dd-surface text-dd-text-secondary hover:border-dd-outline"
                    }`}
                  >
                    <AccentIcon
                      aria-hidden="true"
                      className="w-4 h-4 shrink-0"
                      style={{ color: swatch }}
                    />
                    <span className="font-label text-label-sm truncate">
                      {label}
                    </span>
                    {isSelected ? (
                      <IconCheck
                        aria-hidden="true"
                        className="w-3.5 h-3.5 shrink-0 ml-auto"
                        style={{ color: swatch }}
                      />
                    ) : null}
                  </Button>
                );
              })}
            </div>
          </div>

          <SettingsRow
            icon={<IconLanguage className="w-4 h-4" />}
            title={t("settings.appearance.language")}
            description={t("settings.appearance.languageDesc")}
          >
            <Select<SupportedLocale>
              aria-label={t("settings.appearance.language")}
              selectedKey={currentLocale}
              onSelectionChange={handleLanguageChange}
              options={[
                {
                  id: "en-US",
                  label: t("settings.appearance.langEn"),
                  icon: <FlagUsIcon />,
                },
                {
                  id: "id-ID",
                  label: t("settings.appearance.langId"),
                  icon: <FlagIdIcon />,
                },
                { id: "es-ES", label: "Español (ES)" },
                { id: "de-DE", label: "Deutsch (DE)" },
                { id: "fr-FR", label: "Français (FR)" },
                { id: "pt-BR", label: "Português (BR)" },
                { id: "ru-RU", label: "Русский (RU)" },
                { id: "ja-JP", label: "日本語 (JA)" },
                { id: "zh-CN", label: "简体中文 (ZH)" },
                { id: "ar-SA", label: "العربية (AR / RTL)" },
              ]}
              className="w-56"
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconTableChartOutline className="w-4 h-4" />}
            title={t("settings.appearance.virtualizedList")}
            description={t("settings.appearance.virtualizedListDesc")}
          >
            <Switch
              aria-label={t("settings.appearance.virtualizedList")}
              isSelected={Boolean(settings.virtualizedDownloadsList)}
              onChange={(virtualizedDownloadsList) =>
                onPatch({ virtualizedDownloadsList })
              }
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconSpeedOutline className="w-4 h-4" />}
            title={t("settings.appearance.softwareRendering")}
            description={t("settings.appearance.softwareRenderingDesc")}
          >
            <Switch
              aria-label={t("settings.appearance.softwareRendering")}
              isSelected={settings.softwareRendering}
              onChange={(softwareRendering) =>
                onPatch({ softwareRendering })
              }
            />
          </SettingsRow>
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.behavior.title")}
        description={t("settings.behavior.subtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <SettingsRow
            icon={<IconPowerSettingsNew className="w-4 h-4" />}
            title={t("settings.behavior.startAtLogin")}
            description={t("settings.behavior.startAtLoginDesc")}
          >
            <Switch
              aria-label={t("settings.behavior.startAtLogin")}
              isSelected={settings.startAtLogin}
              onChange={(startAtLogin) => onPatch({ startAtLogin })}
            />
          </SettingsRow>

          <div className="py-gutter-md">
            <Switch
              label={t("settings.behavior.runInBackground")}
              description={t("settings.behavior.runInBackgroundDesc")}
              isSelected={settings.runInBackground}
              onChange={(runInBackground) => onPatch({ runInBackground })}
            />
          </div>

          <SettingsRow
            icon={<IconSyncOutline className="w-4 h-4" />}
            title={t("settings.behavior.automaticUpdates")}
            description={t("settings.behavior.automaticUpdatesDesc")}
          >
            <Switch
              aria-label={t("settings.behavior.automaticUpdates")}
              isSelected={settings.automaticUpdates}
              onChange={(automaticUpdates) => onPatch({ automaticUpdates })}
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconContentPaste className="w-4 h-4" />}
            title={t("settings.behavior.clipboardMonitoring")}
            description={t("settings.behavior.clipboardMonitoringDesc")}
          >
            <Switch
              aria-label={t("settings.behavior.clipboardMonitoring")}
              isSelected={settings.clipboardMonitoring}
              onChange={(clipboardMonitoring) =>
                onPatch({ clipboardMonitoring })
              }
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconNotificationsOutline className="w-4 h-4" />}
            title={t("settings.behavior.desktopNotifications")}
            description={t("settings.behavior.desktopNotificationsDesc")}
          >
            <Switch
              aria-label={t("settings.behavior.desktopNotifications")}
              isSelected={settings.desktopNotifications}
              onChange={(desktopNotifications) =>
                onPatch({ desktopNotifications })
              }
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconVolumeUpOutline className="w-4 h-4" />}
            title={t("settings.behavior.playSound")}
            description={t("settings.behavior.playSoundDesc")}
          >
            <Switch
              aria-label={t("settings.behavior.playSound")}
              isSelected={settings.playSoundOnComplete}
              onChange={(playSoundOnComplete) =>
                onPatch({ playSoundOnComplete })
              }
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconDownload className="w-4 h-4" />}
            title={t("settings.behavior.defaultBehavior")}
            description={t("settings.behavior.defaultBehaviorDesc")}
          >
            <Select<DefaultDownloadBehavior>
              aria-label={t("settings.behavior.defaultBehavior")}
              selectedKey={settings.defaultDownloadBehavior}
              onSelectionChange={(defaultDownloadBehavior) =>
                onPatch({ defaultDownloadBehavior })
              }
              options={[
                {
                  id: "startImmediately",
                  label: t("settings.behavior.behaviorStart"),
                },
                {
                  id: "addPaused",
                  label: t("settings.behavior.behaviorPaused"),
                },
                {
                  id: "askEachTime",
                  label: t("settings.behavior.behaviorAsk"),
                },
              ]}
              className="w-56"
            />
          </SettingsRow>

          <div className="py-gutter-md">
            <Switch
              label={t("settings.behavior.askWhereToSave")}
              description={t("settings.behavior.askWhereToSaveDesc")}
              isSelected={settings.askWhereToSave}
              onChange={(askWhereToSave) => onPatch({ askWhereToSave })}
            />
          </div>

          <SettingsRow
            icon={<IconSpeedOutline className="w-4 h-4" />}
            title={t("settings.behavior.showSpeedInTray")}
            description={t("settings.behavior.showSpeedInTrayDesc")}
          >
            <Switch
              aria-label={t("settings.behavior.showSpeedInTray")}
              isSelected={settings.showSpeedInTray}
              onChange={(showSpeedInTray) => onPatch({ showSpeedInTray })}
            />
          </SettingsRow>
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.updates.title")}
        description={t("settings.updates.subtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col gap-gutter-sm">
          <div className="flex flex-wrap items-center justify-between gap-gutter-md">
            <div className="flex flex-wrap items-center gap-gutter-sm">
              <span className="font-mono text-mono-sm text-dd-text-muted tabular-nums">
                {t("settings.updates.currentVersion", {
                  version: updateStatus?.currentVersion ?? appVersion,
                })}
              </span>
              {updateStatus?.status === "upToDate" ? (
                <Badge variant="success">
                  {t("settings.updates.upToDate", {
                    version: updateStatus.currentVersion,
                  })}
                </Badge>
              ) : null}
              {updateStatus?.status === "available" &&
              updateStatus.latestVersion ? (
                <Badge variant="neutral">
                  {t("settings.updates.available", {
                    version: updateStatus.latestVersion,
                  })}
                </Badge>
              ) : null}
              {updateStatus?.status === "unavailable" ? (
                <Badge variant="warning">
                  {t("settings.updates.unavailable")}
                </Badge>
              ) : null}
              {updateStatus?.status === "offline" ? (
                <Badge variant="warning">{t("settings.updates.offline")}</Badge>
              ) : null}
            </div>

            <div className="flex items-center gap-gutter-sm">
              {updateStatus?.status === "available" &&
              updateStatus.latestVersion ? (
                <Button
                  variant="primary"
                  isDisabled={installingUpdate}
                  onPress={handleInstallUpdate}
                >
                  <IconDownload className="w-4 h-4" />
                  <span>
                    {installingUpdate
                      ? t("settings.updates.installing")
                      : t("settings.updates.installButton", {
                          version: updateStatus.latestVersion,
                        })}
                  </span>
                </Button>
              ) : null}
              <Button
                variant="secondary"
                isDisabled={checkingUpdate}
                onPress={handleCheckUpdates}
              >
                <IconSyncOutline className="w-4 h-4" />
                <span>
                  {checkingUpdate
                    ? t("settings.updates.checking")
                    : t("settings.updates.checkButton")}
                </span>
              </Button>
            </div>
          </div>

          {updateStatus?.error &&
          (updateStatus.status === "unavailable" ||
            updateStatus.status === "offline") ? (
            <p className="font-mono text-mono-xs text-dd-text-muted">
              {updateStatus.error}
            </p>
          ) : null}
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.about.title")}
        description={t("settings.about.subtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col gap-gutter-md">
          <div className="flex items-center gap-gutter-md">
            <div className="w-12 h-12 rounded-lg bg-dd-accent-soft border border-dd-accent-border flex items-center justify-center shrink-0">
              <DropDockMark className="w-7 h-7" />
            </div>
            <div className="flex flex-col gap-0.5 min-w-0">
              <div className="flex items-center gap-gutter-sm">
                <span className="font-title text-title-md text-dd-text">
                  {t("settings.about.appName")}
                </span>
                <Badge variant="neutral">
                  v{updateStatus?.currentVersion ?? appVersion}
                </Badge>
              </div>
              <p className="font-body text-body-sm text-dd-text-secondary">
                {t("settings.about.tagline")}
              </p>
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-gutter-md pt-gutter-sm border-t border-dd-border">
            <div className="flex flex-col gap-0.5">
              <span className="font-label text-label-sm text-dd-text-muted">
                {t("settings.about.engineLabel")}
              </span>
              <span className="font-mono text-mono-xs text-dd-text tabular-nums">
                {t("settings.about.engineValue")}
              </span>
            </div>
            <div className="flex flex-col gap-0.5">
              <span className="font-label text-label-sm text-dd-text-muted">
                {t("settings.about.storageLabel")}
              </span>
              <span className="font-mono text-mono-xs text-dd-text tabular-nums">
                {t("settings.about.storageValue")}
              </span>
            </div>
          </div>
        </div>
      </Card>
    </div>
  );
}
