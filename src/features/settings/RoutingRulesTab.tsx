import { useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  Category,
  RoutingRule_Deserialize,
  RoutingRule_Serialize,
  RuleConditionType,
} from "../../lib/bindings";
import {
  AlertDialog,
  addToast,
  Badge,
  Button,
  Card,
  Dialog,
  EmptyState,
  IconAdd,
  IconButton,
  IconContentPaste,
  IconDeleteOutline,
  IconDownload,
  IconDragIndicator,
  IconExpandMore,
  IconFilterAltOutline,
  IconRestartAlt,
  IconUpload,
  Select,
  Switch,
  TextField,
} from "../../ui";

export interface RoutingRulesTabProps {
  rules: RoutingRule_Serialize[];
  onUpsertRule: (
    rule: RoutingRule_Deserialize,
  ) => Promise<RoutingRule_Serialize>;
  onDeleteRule: (id: string) => Promise<void>;
  onReorderRules: (orderedIds: string[]) => Promise<RoutingRule_Serialize[]>;
  onRestoreBuiltinRules: () => Promise<RoutingRule_Serialize[]>;
  onExportRulesJson: () => Promise<string>;
  onImportRulesJson: (rawJson: string) => Promise<RoutingRule_Serialize[]>;
  onPickFolder: (initialDir?: string | null) => Promise<string | null>;
}

interface RuleFormDraft {
  id: string;
  name: string;
  enabled: boolean;
  priority: number;
  conditionType: RuleConditionType;
  pattern: string;
  minSizeMb: string;
  maxSizeMb: string;
  targetCategory: Category;
  targetDir: string;
  createdAt: number;
}

function emptyDraft(nextPriority: number): RuleFormDraft {
  return {
    id: "",
    name: "",
    enabled: true,
    priority: nextPriority,
    conditionType: "extension",
    pattern: "",
    minSizeMb: "",
    maxSizeMb: "",
    targetCategory: "applications",
    targetDir: "",
    createdAt: Date.now(),
  };
}

function draftFromRule(rule: RoutingRule_Serialize): RuleFormDraft {
  const bytesToMbString = (bytes: number | null) =>
    bytes == null
      ? ""
      : String(Math.round((bytes / (1024 * 1024)) * 100) / 100);
  return {
    id: rule.id,
    name: rule.name,
    enabled: rule.enabled,
    priority: rule.priority,
    conditionType: rule.conditionType,
    pattern: rule.pattern,
    minSizeMb: bytesToMbString(rule.minSizeBytes),
    maxSizeMb: bytesToMbString(rule.maxSizeBytes),
    targetCategory: rule.targetCategory,
    targetDir: rule.targetDir,
    createdAt: rule.createdAt,
  };
}

const MB_IN_BYTES = 1024 * 1024;

export function RoutingRulesTab({
  rules,
  onUpsertRule,
  onDeleteRule,
  onReorderRules,
  onRestoreBuiltinRules,
  onExportRulesJson,
  onImportRulesJson,
  onPickFolder,
}: RoutingRulesTabProps) {
  const { t } = useTranslation();

  const [draggedId, setDraggedId] = useState<string | null>(null);
  const [editorOpen, setEditorOpen] = useState(false);
  const [editingIsNew, setEditingIsNew] = useState(true);
  const [draft, setDraft] = useState<RuleFormDraft>(() => emptyDraft(0));
  const [nameError, setNameError] = useState<string | null>(null);
  const [patternError, setPatternError] = useState<string | null>(null);
  const [sizeError, setSizeError] = useState<string | null>(null);
  const [dirError, setDirError] = useState<string | null>(null);

  const [deleteTarget, setDeleteTarget] =
    useState<RoutingRule_Serialize | null>(null);

  const [exportOpen, setExportOpen] = useState(false);
  const [exportJsonText, setExportJsonText] = useState("");
  const [importOpen, setImportOpen] = useState(false);
  const [importJsonText, setImportJsonText] = useState("");
  const [importError, setImportError] = useState<string | null>(null);

  const conditionLabels: Record<RuleConditionType, string> = {
    extension: t("settings.routing.condExtension"),
    domain: t("settings.routing.condDomain"),
    urlRegex: t("settings.routing.condUrlRegex"),
    sizeRange: t("settings.routing.condSizeRange"),
    mimeType: t("settings.routing.condMimeType"),
  };

  const categoryOptions: Array<{ id: Category; label: string }> = [
    { id: "documents", label: t("sidebar.documents") },
    { id: "media", label: t("sidebar.media") },
    { id: "applications", label: t("sidebar.applications") },
    { id: "compressed", label: t("sidebar.compressed") },
    { id: "others", label: t("sidebar.others") },
  ];

  const patternPlaceholders: Record<RuleConditionType, string> = {
    extension: t("settings.routing.patternPlaceholderExt"),
    domain: t("settings.routing.patternPlaceholderDomain"),
    urlRegex: t("settings.routing.patternPlaceholderRegex"),
    sizeRange: "",
    mimeType: t("settings.routing.patternPlaceholderMime"),
  };

  const openCreateDialog = () => {
    setEditingIsNew(true);
    setDraft(emptyDraft(rules.length));
    setNameError(null);
    setPatternError(null);
    setSizeError(null);
    setDirError(null);
    setEditorOpen(true);
  };

  const openEditDialog = (rule: RoutingRule_Serialize) => {
    setEditingIsNew(false);
    setDraft(draftFromRule(rule));
    setNameError(null);
    setPatternError(null);
    setSizeError(null);
    setDirError(null);
    setEditorOpen(true);
  };

  const handleSaveRule = () => {
    let valid = true;
    const trimmedName = draft.name.trim();
    const trimmedPattern = draft.pattern.trim();
    const trimmedDir = draft.targetDir.trim();

    if (!trimmedName) {
      setNameError(t("settings.routing.ruleNameError"));
      valid = false;
    } else {
      setNameError(null);
    }

    if (draft.conditionType !== "sizeRange" && !trimmedPattern) {
      setPatternError(t("settings.routing.patternError"));
      valid = false;
    } else if (draft.conditionType === "urlRegex") {
      try {
        new RegExp(trimmedPattern);
        setPatternError(null);
      } catch {
        setPatternError(t("settings.routing.regexError"));
        valid = false;
      }
    } else {
      setPatternError(null);
    }

    const minBytes = draft.minSizeMb.trim()
      ? Math.round(Number(draft.minSizeMb) * MB_IN_BYTES)
      : null;
    const maxBytes = draft.maxSizeMb.trim()
      ? Math.round(Number(draft.maxSizeMb) * MB_IN_BYTES)
      : null;

    if (
      (minBytes !== null && (!Number.isFinite(minBytes) || minBytes < 0)) ||
      (maxBytes !== null && (!Number.isFinite(maxBytes) || maxBytes < 0)) ||
      (minBytes !== null && maxBytes !== null && minBytes > maxBytes)
    ) {
      setSizeError(t("settings.routing.sizeRangeError"));
      valid = false;
    } else {
      setSizeError(null);
    }

    if (trimmedDir.includes("..")) {
      setDirError(t("settings.routing.targetDirError"));
      valid = false;
    } else {
      setDirError(null);
    }

    if (!valid) return;

    const payload: RoutingRule_Deserialize = {
      id: draft.id,
      name: trimmedName,
      enabled: draft.enabled,
      priority: draft.priority,
      conditionType: draft.conditionType,
      pattern: draft.conditionType === "sizeRange" ? "" : trimmedPattern,
      minSizeBytes: minBytes,
      maxSizeBytes: maxBytes,
      targetCategory: draft.targetCategory,
      targetDir: trimmedDir,
      createdAt: draft.createdAt,
      updatedAt: Date.now(),
    };

    void onUpsertRule(payload)
      .then((saved) => {
        setEditorOpen(false);
        addToast({
          title: t("settings.routing.savedToast", { name: saved.name }),
          tone: "success",
        });
      })
      .catch((err) => {
        setPatternError(err instanceof Error ? err.message : String(err));
      });
  };

  const moveRule = (index: number, delta: -1 | 1) => {
    const targetIndex = index + delta;
    if (targetIndex < 0 || targetIndex >= rules.length) return;
    const nextOrder = rules.map((r) => r.id);
    const [moved] = nextOrder.splice(index, 1);
    if (!moved) return;
    nextOrder.splice(targetIndex, 0, moved);
    void onReorderRules(nextOrder).catch((err) => {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    });
  };

  const handleDropOnRule = (targetId: string) => {
    if (!draggedId || draggedId === targetId) {
      setDraggedId(null);
      return;
    }
    const fromIndex = rules.findIndex((r) => r.id === draggedId);
    const toIndex = rules.findIndex((r) => r.id === targetId);
    setDraggedId(null);
    if (fromIndex < 0 || toIndex < 0) return;
    const nextOrder = rules.map((r) => r.id);
    const [moved] = nextOrder.splice(fromIndex, 1);
    if (!moved) return;
    nextOrder.splice(toIndex, 0, moved);
    void onReorderRules(nextOrder);
  };

  const handleToggleRuleEnabled = (
    rule: RoutingRule_Serialize,
    enabled: boolean,
  ) => {
    void onUpsertRule({
      ...rule,
      enabled,
      updatedAt: Date.now(),
    }).catch((err) => {
      addToast({
        title: err instanceof Error ? err.message : String(err),
        tone: "error",
      });
    });
  };

  const handleRestoreBuiltins = () => {
    void onRestoreBuiltinRules()
      .then((updated) => {
        addToast({
          title: t("settings.routing.restoredBuiltinsToast", {
            count: updated.length,
          }),
          tone: "success",
        });
      })
      .catch((err) => {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      });
  };

  const handleConfirmDelete = () => {
    if (!deleteTarget) return;
    void onDeleteRule(deleteTarget.id)
      .then(() => {
        setDeleteTarget(null);
        addToast({ title: t("settings.routing.deletedToast"), tone: "info" });
      })
      .catch((err) => {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      });
  };

  const handleOpenExportRules = () => {
    void onExportRulesJson()
      .then((json) => {
        setExportJsonText(json);
        setExportOpen(true);
      })
      .catch((err) => {
        addToast({
          title: err instanceof Error ? err.message : String(err),
          tone: "error",
        });
      });
  };

  const handleImportRules = () => {
    setImportError(null);
    void onImportRulesJson(importJsonText)
      .then((imported) => {
        setImportOpen(false);
        setImportJsonText("");
        addToast({
          title: t("settings.routing.importedToast", {
            count: imported.length,
          }),
          tone: "success",
        });
      })
      .catch((err) => {
        setImportError(err instanceof Error ? err.message : String(err));
      });
  };

  const summarizeCondition = (rule: RoutingRule_Serialize) => {
    const label = conditionLabels[rule.conditionType];
    if (rule.conditionType === "sizeRange") {
      const minMb =
        rule.minSizeBytes != null
          ? Math.round(rule.minSizeBytes / MB_IN_BYTES)
          : 0;
      const maxMb =
        rule.maxSizeBytes != null
          ? Math.round(rule.maxSizeBytes / MB_IN_BYTES)
          : "∞";
      return `${label}: ${t("settings.routing.sizeRangeSummary", {
        min: minMb,
        max: maxMb,
      })}`;
    }
    return `${label}: ${rule.pattern}`;
  };

  return (
    <div className="flex flex-col gap-gutter-lg">
      <Card variant="outlined" className="p-gutter-xl">
        <div className="flex flex-wrap items-center justify-between gap-gutter-md pb-gutter-lg border-b border-dd-border">
          <div>
            <h2 className="font-heading text-heading-md text-dd-text">
              {t("settings.routing.title")}
            </h2>
            <p className="font-body text-body-sm text-dd-text-muted">
              {t("settings.routing.subtitle")}
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-gutter-sm">
            <Button variant="secondary" onPress={handleRestoreBuiltins}>
              <IconRestartAlt className="w-4 h-4" />
              <span>{t("settings.routing.restoreBuiltins")}</span>
            </Button>
            <Button variant="secondary" onPress={handleOpenExportRules}>
              <IconUpload className="w-4 h-4" />
              <span>{t("settings.routing.exportRules")}</span>
            </Button>
            <Button
              variant="secondary"
              onPress={() => {
                setImportError(null);
                setImportOpen(true);
              }}
            >
              <IconDownload className="w-4 h-4" />
              <span>{t("settings.routing.importRules")}</span>
            </Button>
            <Button variant="primary" onPress={openCreateDialog}>
              <IconAdd className="w-4 h-4" />
              <span>{t("settings.routing.addRule")}</span>
            </Button>
          </div>
        </div>

        {rules.length === 0 ? (
          <EmptyState
            icon={<IconFilterAltOutline className="w-5 h-5" />}
            title={t("settings.routing.emptyTitle")}
            description={t("settings.routing.emptyDesc")}
            action={
              <Button variant="primary" onPress={openCreateDialog}>
                <IconAdd className="w-4 h-4" />
                <span>{t("settings.routing.addRule")}</span>
              </Button>
            }
            className="py-section"
          />
        ) : (
          <div className="mt-gutter-md rounded border border-dd-border overflow-hidden">
            <div className="grid grid-cols-[64px_1.2fr_1.6fr_1.1fr_68px_150px] gap-gutter-md px-gutter-md py-gutter-sm bg-dd-surface-low border-b border-dd-border font-label text-label-md text-dd-text-muted">
              <span>{t("settings.routing.colPriority")}</span>
              <span>{t("settings.routing.colName")}</span>
              <span>{t("settings.routing.colCondition")}</span>
              <span>{t("settings.routing.colTarget")}</span>
              <span>{t("settings.routing.colEnabled")}</span>
              <span className="text-right">
                {t("settings.routing.colActions")}
              </span>
            </div>

            <ol className="divide-y divide-dd-border list-none m-0 p-0">
              {rules.map((rule, index) => (
                <li
                  key={rule.id}
                  draggable
                  onDragStart={() => setDraggedId(rule.id)}
                  onDragOver={(e) => e.preventDefault()}
                  onDrop={() => handleDropOnRule(rule.id)}
                  className="grid grid-cols-[64px_1.2fr_1.6fr_1.1fr_68px_150px] gap-gutter-md items-center px-gutter-md py-gutter-sm bg-dd-surface hover:bg-dd-surface-low/60 transition-colors"
                >
                  <div className="flex items-center gap-1.5 text-dd-text-muted">
                    <IconDragIndicator
                      aria-hidden="true"
                      className="w-4 h-4 cursor-grab shrink-0"
                    />
                    <Badge variant="neutral" className="font-mono">
                      #{index + 1}
                    </Badge>
                  </div>

                  <div className="flex items-center gap-1.5 min-w-0">
                    <span className="font-label text-label-lg text-dd-text truncate">
                      {rule.name}
                    </span>
                    {rule.id.startsWith("builtin-") ? (
                      <Badge variant="neutral">
                        {t("settings.routing.builtinBadge")}
                      </Badge>
                    ) : null}
                  </div>

                  <span className="font-mono text-mono-xs text-dd-text-muted truncate">
                    {summarizeCondition(rule)}
                  </span>

                  <div className="flex flex-col gap-0.5 min-w-0">
                    <div className="flex items-center gap-1.5">
                      <Badge variant="neutral">
                        {t(`sidebar.${rule.targetCategory}`)}
                      </Badge>
                    </div>
                    {rule.targetDir ? (
                      <span className="font-mono text-mono-xs text-dd-text-muted truncate">
                        {rule.targetDir}
                      </span>
                    ) : null}
                  </div>

                  <div>
                    <Switch
                      aria-label={`${rule.name} ${t("settings.routing.enabledLabel")}`}
                      isSelected={rule.enabled}
                      onChange={(enabled) =>
                        handleToggleRuleEnabled(rule, enabled)
                      }
                    />
                  </div>

                  <div className="flex items-center justify-end gap-1">
                    <IconButton
                      aria-label={`${t("settings.routing.moveUp")}: ${rule.name}`}
                      tooltip={t("settings.routing.moveUp")}
                      isDisabled={index === 0}
                      onPress={() => moveRule(index, -1)}
                    >
                      <IconExpandMore className="w-4 h-4 rotate-180" />
                    </IconButton>
                    <IconButton
                      aria-label={`${t("settings.routing.moveDown")}: ${rule.name}`}
                      tooltip={t("settings.routing.moveDown")}
                      isDisabled={index === rules.length - 1}
                      onPress={() => moveRule(index, 1)}
                    >
                      <IconExpandMore className="w-4 h-4" />
                    </IconButton>
                    <Button
                      size="sm"
                      variant="ghost"
                      onPress={() => openEditDialog(rule)}
                    >
                      {t("settings.routing.editRule")}
                    </Button>
                    <IconButton
                      aria-label={`${t("settings.routing.deleteRule")}: ${rule.name}`}
                      tooltip={t("settings.routing.deleteRule")}
                      onPress={() => setDeleteTarget(rule)}
                    >
                      <IconDeleteOutline className="w-4 h-4 text-dd-error" />
                    </IconButton>
                  </div>
                </li>
              ))}
            </ol>
          </div>
        )}
      </Card>

      <Dialog
        isOpen={editorOpen}
        onOpenChange={setEditorOpen}
        title={
          editingIsNew
            ? t("settings.routing.dialogCreateTitle")
            : t("settings.routing.dialogEditTitle")
        }
        description={t("settings.routing.dialogDesc")}
        size="lg"
        footer={
          <>
            <Button variant="ghost" onPress={() => setEditorOpen(false)}>
              {t("settings.cancelAction")}
            </Button>
            <Button variant="primary" onPress={handleSaveRule}>
              {t("settings.routing.saveRule")}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-gutter-md">
          <TextField
            label={t("settings.routing.ruleName")}
            value={draft.name}
            onChange={(name) => {
              setDraft((prev) => ({ ...prev, name }));
              setNameError(null);
            }}
            placeholder="e.g. Disk Images"
            errorMessage={nameError ?? undefined}
          />

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-gutter-md">
            <Select<RuleConditionType>
              label={t("settings.routing.conditionType")}
              selectedKey={draft.conditionType}
              onSelectionChange={(conditionType) => {
                setDraft((prev) => ({ ...prev, conditionType }));
                setPatternError(null);
              }}
              options={[
                { id: "extension", label: conditionLabels.extension },
                { id: "domain", label: conditionLabels.domain },
                { id: "urlRegex", label: conditionLabels.urlRegex },
                { id: "sizeRange", label: conditionLabels.sizeRange },
                { id: "mimeType", label: conditionLabels.mimeType },
              ]}
            />

            <Select<Category>
              label={t("settings.routing.targetCategory")}
              selectedKey={draft.targetCategory}
              onSelectionChange={(targetCategory) =>
                setDraft((prev) => ({ ...prev, targetCategory }))
              }
              options={categoryOptions}
            />
          </div>

          {draft.conditionType !== "sizeRange" ? (
            <TextField
              label={t("settings.routing.patternLabel")}
              value={draft.pattern}
              onChange={(pattern) => {
                setDraft((prev) => ({ ...prev, pattern }));
                setPatternError(null);
              }}
              placeholder={patternPlaceholders[draft.conditionType]}
              mono
              errorMessage={patternError ?? undefined}
            />
          ) : null}

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-gutter-md">
            <TextField
              label={t("settings.routing.minSizeMb")}
              value={draft.minSizeMb}
              onChange={(minSizeMb) => {
                setDraft((prev) => ({ ...prev, minSizeMb }));
                setSizeError(null);
              }}
              placeholder="0"
              mono
              inputMode="decimal"
              errorMessage={sizeError ?? undefined}
            />
            <TextField
              label={t("settings.routing.maxSizeMb")}
              value={draft.maxSizeMb}
              onChange={(maxSizeMb) => {
                setDraft((prev) => ({ ...prev, maxSizeMb }));
                setSizeError(null);
              }}
              placeholder="Optional"
              mono
              inputMode="decimal"
            />
          </div>

          <div className="flex items-end gap-gutter-sm">
            <div className="flex-1">
              <TextField
                label={t("settings.routing.targetDir")}
                value={draft.targetDir}
                onChange={(targetDir) => {
                  setDraft((prev) => ({ ...prev, targetDir }));
                  setDirError(null);
                }}
                placeholder="D:\\Downloads\\ISO"
                mono
                errorMessage={dirError ?? undefined}
              />
            </div>
            <Button
              variant="secondary"
              onPress={() => {
                void onPickFolder(draft.targetDir || undefined).then(
                  (folder) => {
                    if (folder) {
                      setDraft((prev) => ({ ...prev, targetDir: folder }));
                      setDirError(null);
                    }
                  },
                );
              }}
            >
              {t("settings.routing.browseDir")}
            </Button>
          </div>

          <Switch
            label={t("settings.routing.enabledLabel")}
            isSelected={draft.enabled}
            onChange={(enabled) => setDraft((prev) => ({ ...prev, enabled }))}
          />
        </div>
      </Dialog>

      <Dialog
        isOpen={exportOpen}
        onOpenChange={setExportOpen}
        title={t("settings.routing.exportTitle")}
        description={t("settings.routing.exportDesc")}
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
          aria-label={t("settings.routing.exportTitle")}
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
        title={t("settings.routing.importTitle")}
        description={t("settings.routing.importDesc")}
        size="lg"
        footer={
          <>
            <Button variant="ghost" onPress={() => setImportOpen(false)}>
              {t("settings.cancelAction")}
            </Button>
            <Button
              variant="primary"
              isDisabled={!importJsonText.trim()}
              onPress={handleImportRules}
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
        isOpen={deleteTarget !== null}
        onOpenChange={(open) => {
          if (!open) setDeleteTarget(null);
        }}
        title={t("settings.routing.confirmDeleteTitle")}
        description={t("settings.routing.confirmDeleteDesc", {
          name: deleteTarget?.name ?? "",
        })}
        confirmLabel={t("settings.routing.deleteRule")}
        cancelLabel={t("settings.cancelAction")}
        tone="danger"
        onConfirm={handleConfirmDelete}
      />
    </div>
  );
}
