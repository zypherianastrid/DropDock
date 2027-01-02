import { useState } from "react";
import { useTranslation } from "react-i18next";
import { normalizeLocale, type SupportedLocale } from "../../app/i18n";
import {
  useAppSettings,
  useCacheStats,
  useRoutingRules,
} from "../../lib/useAppData";
import {
  AlertDialog,
  addToast,
  Button,
  Dialog,
  IconCallSplit,
  IconContentPaste,
  IconDownload,
  IconExtensionOutline,
  IconHubOutline,
  IconRestartAlt,
  IconScheduleOutline,
  IconSettingsOutline,
  IconSpeedOutline,
  IconTerminal,
  IconUpload,
  type TabItem,
  Tabs,
  TextField,
} from "../../ui";
import { AdvancedSettingsTab } from "./AdvancedSettingsTab";
import { ExtensionsSettingsTab } from "./ExtensionsSettingsTab";
import { GeneralSettingsTab } from "./GeneralSettingsTab";
import { McpCliSettingsTab } from "./McpCliSettingsTab";
import { RoutingRulesTab } from "./RoutingRulesTab";
import { ScheduleSettingsTab } from "./ScheduleSettingsTab";
import { SpeedSettingsTab } from "./SpeedSettingsTab";

export function SettingsPage() {
  const { t, i18n } = useTranslation();
  const {
    settings,
    updateSettings,
    exportSettingsJson,
    importSettingsJson,
    resetSettings,
    pickFolder,
  } = useAppSettings();
  const {
    rules,
    upsertRule,
    deleteRule,
    reorderRules,
    restoreBuiltinRules,
    exportRulesJson,
    importRulesJson,
    pickFolder: pickRuleFolder,
  } = useRoutingRules();
  const { cacheStats, refreshCacheStats, clearTempCache } = useCacheStats();

  const [activeTab, setActiveTab] = useState("general");
  const [exportOpen, setExportOpen] = useState(false);
  const [exportJsonText, setExportJsonText] = useState("");
  const [importOpen, setImportOpen] = useState(false);
  const [importJsonText, setImportJsonText] = useState("");
  const [importError, setImportError] = useState<string | null>(null);
  const [resetConfirmOpen, setResetConfirmOpen] = useState(false);

  const currentLocale: SupportedLocale = normalizeLocale(i18n.language);

  const persistPatch = (patch: Partial<typeof settings>) => {
    void updateSettings(patch).catch((err) => {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    });
  };

  const handleOpenExport = () => {
    void exportSettingsJson()
      .then((json) => {
        setExportJsonText(json);
        setExportOpen(true);
        addToast({ title: t("settings.exportCopied"), tone: "info" });
      })
      .catch((err) => {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      });
  };

  const handleApplyImport = () => {
    setImportError(null);
    void importSettingsJson(importJsonText)
      .then(() => {
        setImportOpen(false);
        setImportJsonText("");
        addToast({ title: t("settings.importSuccess"), tone: "success" });
      })
      .catch((err) => {
        setImportError(err instanceof Error ? err.message : String(err));
      });
  };

  const handleConfirmReset = () => {
    void resetSettings()
      .then(() => {
        addToast({ title: t("settings.resetSuccess"), tone: "info" });
      })
      .catch((err) => {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      });
  };

  const tabItems: TabItem[] = [
    {
      id: "general",
      label: t("settings.tabs.general"),
      icon: <IconSettingsOutline className="w-4 h-4" />,
      content: (
        <GeneralSettingsTab
          settings={settings}
          currentLocale={currentLocale}
          onPatch={persistPatch}
        />
      ),
    },
    {
      id: "speed",
      label: t("settings.tabs.speed"),
      icon: <IconSpeedOutline className="w-4 h-4" />,
      content: <SpeedSettingsTab settings={settings} onPatch={persistPatch} />,
    },
    {
      id: "routing",
      label: t("settings.tabs.routing"),
      icon: <IconCallSplit className="w-4 h-4" />,
      content: (
        <RoutingRulesTab
          rules={rules}
          onUpsertRule={upsertRule}
          onDeleteRule={deleteRule}
          onReorderRules={reorderRules}
          onRestoreBuiltinRules={restoreBuiltinRules}
          onExportRulesJson={exportRulesJson}
          onImportRulesJson={importRulesJson}
          onPickFolder={pickRuleFolder}
        />
      ),
    },
    {
      id: "schedule",
      label: t("settings.tabs.schedule"),
      icon: <IconScheduleOutline className="w-4 h-4" />,
      content: (
        <ScheduleSettingsTab settings={settings} onPatch={persistPatch} />
      ),
    },
    {
      id: "advanced",
      label: t("settings.tabs.advanced"),
      icon: <IconTerminal className="w-4 h-4" />,
      content: (
        <AdvancedSettingsTab
          settings={settings}
          currentLocale={currentLocale}
          cacheStats={cacheStats}
          onPatch={persistPatch}
          onPickFolder={pickFolder}
          onRefreshCacheStats={refreshCacheStats}
          onClearTempCache={clearTempCache}
        />
      ),
    },
    {
      id: "extensions",
      label: t("settings.tabs.extensions"),
      icon: <IconExtensionOutline className="w-4 h-4" />,
      content: (
        <ExtensionsSettingsTab settings={settings} onPatch={persistPatch} />
      ),
    },
    {
      id: "mcp",
      label: t("settings.tabs.mcp"),
      icon: <IconHubOutline className="w-4 h-4" />,
      content: (
        <McpCliSettingsTab settings={settings} onPatch={persistPatch} />
      ),
    },
  ];

  return (
    <div className="px-gutter-xs pt-gutter-xs pb-gutter-xs w-full min-w-0 flex flex-col gap-gutter-xl">
      <header className="flex flex-wrap items-center justify-between gap-gutter-md">
        <div>
          <h1 className="font-heading text-heading-lg text-dd-text">
            {t("settings.title")}
          </h1>
          <p className="font-body text-body-sm text-dd-text-muted">
            {t("settings.subtitle")}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-gutter-sm">
          <Button variant="secondary" onPress={handleOpenExport}>
            <IconUpload className="w-4 h-4" />
            <span>{t("settings.exportSettings")}</span>
          </Button>
          <Button
            variant="secondary"
            onPress={() => {
              setImportError(null);
              setImportOpen(true);
            }}
          >
            <IconDownload className="w-4 h-4" />
            <span>{t("settings.importSettings")}</span>
          </Button>
          <Button variant="danger" onPress={() => setResetConfirmOpen(true)}>
            <IconRestartAlt className="w-4 h-4" />
            <span>{t("settings.resetDefault")}</span>
          </Button>
        </div>
      </header>

      <Tabs
        aria-label={t("settings.title")}
        items={tabItems}
        selectedKey={activeTab}
        onSelectionChange={setActiveTab}
      />

      <Dialog
        isOpen={exportOpen}
        onOpenChange={setExportOpen}
        title={t("settings.exportDialogTitle")}
        description={t("settings.exportDialogDesc")}
        size="lg"
        footer={
          <>
            <Button
              variant="secondary"
              onPress={() => {
                if (typeof navigator !== "undefined" && navigator.clipboard) {
                  void navigator.clipboard.writeText(exportJsonText);
                }
                addToast({
                  title: t("settings.exportCopied"),
                  tone: "success",
                });
              }}
            >
              <IconContentPaste className="w-4 h-4" />
              <span>{t("settings.copyAction")}</span>
            </Button>
            <Button variant="primary" onPress={() => setExportOpen(false)}>
              {t("settings.closeAction")}
            </Button>
          </>
        }
      >
        <TextField
          aria-label={t("settings.exportDialogTitle")}
          value={exportJsonText}
          isReadOnly
          multiline
          rows={12}
          mono
        />
      </Dialog>

      <Dialog
        isOpen={importOpen}
        onOpenChange={setImportOpen}
        title={t("settings.importDialogTitle")}
        description={t("settings.importDialogDesc")}
        size="lg"
        footer={
          <>
            <Button variant="ghost" onPress={() => setImportOpen(false)}>
              {t("settings.cancelAction")}
            </Button>
            <Button
              variant="primary"
              isDisabled={!importJsonText.trim()}
              onPress={handleApplyImport}
            >
              {t("settings.importApply")}
            </Button>
          </>
        }
      >
        <TextField
          label={t("settings.importJsonLabel")}
          value={importJsonText}
          onChange={(val) => {
            setImportJsonText(val);
            setImportError(null);
          }}
          errorMessage={importError ?? undefined}
          multiline
          rows={10}
          mono
        />
      </Dialog>

      <AlertDialog
        isOpen={resetConfirmOpen}
        onOpenChange={setResetConfirmOpen}
        title={t("settings.resetConfirmTitle")}
        description={t("settings.resetConfirmDesc")}
        confirmLabel={t("settings.resetConfirmAction")}
        cancelLabel={t("settings.cancelAction")}
        tone="danger"
        onConfirm={handleConfirmReset}
      />
    </div>
  );
}
