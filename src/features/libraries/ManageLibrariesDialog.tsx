import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppLibraries } from "../../lib/useAppData";
import {
  addToast,
  Badge,
  Button,
  Card,
  Dialog,
  IconAdd,
  IconCheck,
  IconDeleteOutline,
  IconFolderOutline,
  IconSettingsOutline,
  TextField,
  Tooltip,
} from "../../ui";

export interface ManageLibrariesDialogProps {
  isOpen: boolean;
  onOpenChange: (isOpen: boolean) => void;
}

export function ManageLibrariesDialog({
  isOpen,
  onOpenChange,
}: ManageLibrariesDialogProps) {
  const { t } = useTranslation();
  const {
    libraries,
    activeLibraryId,
    selectLibrary,
    createLibrary,
    updateLibrary,
    deleteLibrary,
  } = useAppLibraries();

  const [newName, setNewName] = useState("");
  const [newRootDir, setNewRootDir] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editName, setEditName] = useState("");
  const [editRootDir, setEditRootDir] = useState("");
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const handleCreate = async () => {
    setErrorMessage(null);
    setBusy(true);
    try {
      const created = await createLibrary({
        name: newName,
        rootDir: newRootDir,
      });
      setNewName("");
      setNewRootDir("");
      addToast({
        title: t("libraries.createdToast", { name: created.name }),
        tone: "success",
      });
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleSaveEdit = async (id: string) => {
    setErrorMessage(null);
    setBusy(true);
    try {
      const updated = await updateLibrary({
        id,
        name: editName,
        rootDir: editRootDir,
      });
      setEditingId(null);
      addToast({
        title: t("libraries.updatedToast", { name: updated.name }),
        tone: "success",
      });
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async (id: string) => {
    setErrorMessage(null);
    setBusy(true);
    try {
      await deleteLibrary(id);
      addToast({
        title: t("libraries.deletedToast"),
        tone: "info",
      });
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => {
        if (!open) {
          setEditingId(null);
          setErrorMessage(null);
        }
        onOpenChange(open);
      }}
      title={t("libraries.manageTitle")}
      description={t("libraries.manageDesc")}
      size="lg"
      footer={
        <Button variant="secondary" onPress={() => onOpenChange(false)}>
          {t("settings.closeAction")}
        </Button>
      }
    >
      <div className="flex flex-col gap-gutter-lg">
        {errorMessage ? (
          <Card variant="outlined" className="p-gutter-md border-dd-error">
            <p className="font-body text-body-sm text-dd-error">
              {errorMessage}
            </p>
          </Card>
        ) : null}

        <div className="flex flex-col gap-gutter-sm">
          {libraries.map((lib) => {
            const isEditing = editingId === lib.id;
            const isActive = lib.id === activeLibraryId;
            return (
              <Card key={lib.id} variant="outlined" className="p-gutter-md">
                {isEditing ? (
                  <div className="flex flex-col gap-gutter-md">
                    <div className="grid grid-cols-1 md:grid-cols-2 gap-gutter-md">
                      <TextField
                        label={t("libraries.nameLabel")}
                        value={editName}
                        onChange={setEditName}
                      />
                      <TextField
                        label={t("libraries.rootDirLabel")}
                        value={editRootDir}
                        onChange={setEditRootDir}
                        mono
                      />
                    </div>
                    <div className="flex items-center justify-end gap-gutter-sm">
                      <Button
                        variant="ghost"
                        onPress={() => setEditingId(null)}
                        isDisabled={busy}
                      >
                        {t("libraries.cancelAction")}
                      </Button>
                      <Button
                        variant="primary"
                        onPress={() => void handleSaveEdit(lib.id)}
                        isDisabled={busy}
                      >
                        {t("libraries.saveAction")}
                      </Button>
                    </div>
                  </div>
                ) : (
                  <div className="flex flex-wrap items-center justify-between gap-gutter-md">
                    <div className="flex flex-col gap-gutter-xs min-w-0 flex-1">
                      <div className="flex items-center gap-gutter-sm">
                        <IconFolderOutline
                          aria-hidden="true"
                          className="w-4 h-4 text-dd-text-muted shrink-0"
                        />
                        <span className="font-title text-title-sm text-dd-text truncate">
                          {lib.name}
                        </span>
                        {lib.isDefault ? (
                          <Badge variant="neutral">
                            {t("libraries.defaultBadge")}
                          </Badge>
                        ) : null}
                        {isActive ? (
                          <Badge variant="success">
                            {t("libraries.activeBadge")}
                          </Badge>
                        ) : null}
                      </div>
                      <span className="font-mono text-mono-sm text-dd-text-muted truncate pl-6">
                        {lib.rootDir || "—"}
                      </span>
                    </div>

                    <div className="flex items-center gap-gutter-xs shrink-0">
                      {!isActive ? (
                        <Button
                          variant="ghost"
                          onPress={() => void selectLibrary(lib.id)}
                          isDisabled={busy}
                        >
                          <IconCheck className="w-4 h-4" />
                          <span>{t("libraries.useAction")}</span>
                        </Button>
                      ) : null}
                      <Button
                        variant="secondary"
                        onPress={() => {
                          setEditingId(lib.id);
                          setEditName(lib.name);
                          setEditRootDir(lib.rootDir);
                          setErrorMessage(null);
                        }}
                        isDisabled={busy}
                      >
                        <IconSettingsOutline className="w-4 h-4" />
                        <span>{t("libraries.editAction")}</span>
                      </Button>
                      <Tooltip content={t("libraries.deleteAction")}>
                        <Button
                          variant="danger"
                          aria-label={`${t("libraries.deleteAction")} ${lib.name}`}
                          onPress={() => void handleDelete(lib.id)}
                          isDisabled={busy || libraries.length <= 1}
                        >
                          <IconDeleteOutline className="w-4 h-4" />
                        </Button>
                      </Tooltip>
                    </div>
                  </div>
                )}
              </Card>
            );
          })}
        </div>

        <Card
          variant="outlined"
          title={t("libraries.createSection")}
          className="p-gutter-lg"
        >
          <div className="flex flex-col gap-gutter-md">
            <div className="grid grid-cols-1 md:grid-cols-2 gap-gutter-md">
              <TextField
                label={t("libraries.nameLabel")}
                placeholder={t("libraries.namePlaceholder")}
                value={newName}
                onChange={setNewName}
              />
              <TextField
                label={t("libraries.rootDirLabel")}
                placeholder={t("libraries.rootDirPlaceholder")}
                value={newRootDir}
                onChange={setNewRootDir}
                mono
              />
            </div>
            <div className="flex justify-end">
              <Button
                variant="primary"
                onPress={() => void handleCreate()}
                isDisabled={busy || !newName.trim() || !newRootDir.trim()}
              >
                <IconAdd className="w-4 h-4" />
                <span>{t("libraries.addAction")}</span>
              </Button>
            </div>
          </div>
        </Card>
      </div>
    </Dialog>
  );
}
