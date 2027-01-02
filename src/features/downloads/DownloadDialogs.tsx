import { useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  ChecksumAlgorithm,
  ChecksumReport_Serialize,
  MediaConvertFormat,
  MediaToolResult,
} from "../../lib/bindings";
import { formatBytes } from "../../lib/format";
import { ipcConvertOrShrinkMedia } from "../../lib/ipc";
import {
  Badge,
  Button,
  Dialog,
  Select,
  type SelectOption,
  TextField,
} from "../../ui";

export interface DeleteDownloadsDialogProps {
  isOpen: boolean;
  count: number;
  busy?: boolean;
  onOpenChange: (isOpen: boolean) => void;
  onConfirmRemoveList: () => void;
  onConfirmMoveToRecycleBin: () => void;
}

export function DeleteDownloadsDialog({
  isOpen,
  count,
  busy = false,
  onOpenChange,
  onConfirmRemoveList,
  onConfirmMoveToRecycleBin,
}: DeleteDownloadsDialogProps) {
  const { t } = useTranslation();

  const title =
    count > 1
      ? t("downloads.dialogs.removeTitlePlural", { count })
      : t("downloads.dialogs.removeTitle");

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={onOpenChange}
      variant="alert"
      size="md"
      title={title}
      description={t("downloads.dialogs.removeDesc")}
      footer={
        <>
          <Button
            variant="secondary"
            isDisabled={busy}
            onPress={() => onOpenChange(false)}
          >
            {t("downloads.dialogs.cancel")}
          </Button>
          <Button
            variant="secondary"
            isDisabled={busy}
            onPress={() => {
              onConfirmRemoveList();
            }}
          >
            {t("downloads.dialogs.removeOnly")}
          </Button>
          <Button
            variant="danger"
            isDisabled={busy}
            onPress={() => {
              onConfirmMoveToRecycleBin();
            }}
          >
            {t("downloads.dialogs.moveToRecycleBin")}
          </Button>
        </>
      }
    >
      <div />
    </Dialog>
  );
}

const ALGORITHM_OPTIONS: SelectOption[] = [
  { id: "sha256", label: "SHA-256" },
  { id: "sha1", label: "SHA-1" },
  { id: "md5", label: "MD5" },
  { id: "crc32", label: "CRC32" },
];

export interface VerifyChecksumDialogProps {
  isOpen: boolean;
  filename: string;
  initialExpectedHash?: string | null;
  onOpenChange: (isOpen: boolean) => void;
  onRunVerify: (
    algorithm: ChecksumAlgorithm,
    expected: string | null,
  ) => Promise<ChecksumReport_Serialize>;
}

export function VerifyChecksumDialog({
  isOpen,
  filename,
  initialExpectedHash,
  onOpenChange,
  onRunVerify,
}: VerifyChecksumDialogProps) {
  const { t } = useTranslation();
  const [algorithm, setAlgorithm] = useState<ChecksumAlgorithm>("sha256");
  const [expected, setExpected] = useState(initialExpectedHash ?? "");
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState<ChecksumReport_Serialize | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const handleRun = async () => {
    setBusy(true);
    setErrorMsg(null);
    try {
      const normalized = expected.trim();
      const result = await onRunVerify(
        algorithm,
        normalized.length > 0 ? normalized : null,
      );
      setReport(result);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => {
        if (!open) {
          setErrorMsg(null);
        }
        onOpenChange(open);
      }}
      size="md"
      title={t("downloads.dialogs.verifyTitle")}
      description={`${filename} — ${t("downloads.dialogs.verifyDesc")}`}
      footer={
        <>
          <Button
            variant="secondary"
            isDisabled={busy}
            onPress={() => onOpenChange(false)}
          >
            {t("downloads.dialogs.cancel")}
          </Button>
          <Button
            variant="primary"
            isDisabled={busy}
            onPress={() => {
              void handleRun();
            }}
          >
            {busy
              ? t("downloads.dialogs.verifyingNow")
              : t("downloads.dialogs.runVerify")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-gutter-lg">
        <Select
          label={t("downloads.dialogs.algorithmLabel")}
          selectedKey={algorithm}
          onSelectionChange={(key) => {
            setAlgorithm(String(key) as ChecksumAlgorithm);
            setReport(null);
          }}
          options={ALGORITHM_OPTIONS}
        />

        <TextField
          label={t("downloads.dialogs.expectedHashLabel")}
          value={expected}
          onChange={(val) => {
            setExpected(val);
            setReport(null);
          }}
          placeholder={t("downloads.dialogs.expectedHashPlaceholder")}
        />

        {errorMsg ? (
          <p className="font-body text-body-sm text-dd-error">{errorMsg}</p>
        ) : null}

        {report ? (
          <div className="p-gutter-md rounded-md bg-dd-surface-low border border-dd-border flex flex-col gap-gutter-xs">
            <div className="flex items-center justify-between gap-gutter-sm">
              <span className="font-label text-label-md text-dd-text-muted">
                {t("downloads.dialogs.computedHash")}
              </span>
              <Badge
                variant={
                  report.matches === false
                    ? "error"
                    : report.matches === true
                      ? "success"
                      : "neutral"
                }
              >
                {report.matches === false
                  ? t("downloads.integrity.hashMismatch")
                  : report.matches === true
                    ? t("downloads.integrity.sha256Verified")
                    : report.algorithm.toUpperCase()}
              </Badge>
            </div>
            <p className="font-mono text-mono-sm text-dd-text break-all select-text">
              {report.computedHex}
            </p>
          </div>
        ) : null}
      </div>
    </Dialog>
  );
}

export interface RefreshUrlDialogProps {
  isOpen: boolean;
  filename: string;
  currentUrl: string;
  onOpenChange: (isOpen: boolean) => void;
  onConfirm: (newUrl: string) => Promise<void>;
}

export function RefreshUrlDialog({
  isOpen,
  filename,
  currentUrl,
  onOpenChange,
  onConfirm,
}: RefreshUrlDialogProps) {
  const { t } = useTranslation();
  const [urlDraft, setUrlDraft] = useState(currentUrl);
  const [busy, setBusy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const handleSubmit = async () => {
    const trimmed = urlDraft.trim();
    try {
      const parsed = new URL(trimmed);
      if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
        setErrorMsg(t("downloads.dialogs.newUrlInvalid"));
        return;
      }
    } catch {
      setErrorMsg(t("downloads.dialogs.newUrlInvalid"));
      return;
    }

    setBusy(true);
    setErrorMsg(null);
    try {
      await onConfirm(trimmed);
      onOpenChange(false);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => {
        if (open) {
          setUrlDraft(currentUrl);
          setErrorMsg(null);
        }
        onOpenChange(open);
      }}
      size="md"
      title={t("downloads.dialogs.refreshUrlTitle")}
      description={`${filename} — ${t("downloads.dialogs.refreshUrlDesc")}`}
      footer={
        <>
          <Button
            variant="secondary"
            isDisabled={busy}
            onPress={() => onOpenChange(false)}
          >
            {t("downloads.dialogs.cancel")}
          </Button>
          <Button
            variant="primary"
            isDisabled={busy || !urlDraft.trim()}
            onPress={() => void handleSubmit()}
          >
            {t("downloads.dialogs.updateAndResume")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-gutter-md">
        <TextField
          type="url"
          mono
          label={t("downloads.dialogs.newUrlLabel")}
          placeholder={t("downloads.dialogs.newUrlPlaceholder")}
          value={urlDraft}
          onChange={(val) => {
            setUrlDraft(val);
            setErrorMsg(null);
          }}
          errorMessage={errorMsg ?? undefined}
        />
      </div>
    </Dialog>
  );
}

const CONVERT_FORMAT_OPTIONS: SelectOption<MediaConvertFormat>[] = [
  { id: "mp4", label: "MP4 (H.264 / AAC)" },
  { id: "mkv", label: "MKV (Stream copy)" },
  { id: "webm", label: "WebM (VP9 / Opus)" },
  { id: "mp3", label: "MP3 (Audio)" },
  { id: "opus", label: "Opus (Audio)" },
  { id: "flac", label: "FLAC (Lossless audio)" },
];

export interface MediaToolDialogProps {
  isOpen: boolean;
  mode: "convert" | "shrink";
  filename: string;
  savePath: string;
  locale: string;
  onOpenChange: (isOpen: boolean) => void;
  onCompleted?: (result: MediaToolResult) => void;
}

export function MediaToolDialog({
  isOpen,
  mode,
  filename,
  savePath,
  locale,
  onOpenChange,
  onCompleted,
}: MediaToolDialogProps) {
  const { t } = useTranslation();
  const [format, setFormat] = useState<MediaConvertFormat>("mp4");
  const [targetMbDraft, setTargetMbDraft] = useState("25");
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<MediaToolResult | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const handleRun = async () => {
    setBusy(true);
    setErrorMsg(null);
    setResult(null);
    try {
      if (mode === "shrink") {
        const mb = Number.parseFloat(targetMbDraft.trim());
        if (!Number.isFinite(mb) || mb < 0.5) {
          setErrorMsg(t("downloads.dialogs.targetMbError"));
          return;
        }
        const res = await ipcConvertOrShrinkMedia(savePath, null, null, mb);
        setResult(res);
        onCompleted?.(res);
      } else {
        const res = await ipcConvertOrShrinkMedia(savePath, null, format, null);
        setResult(res);
        onCompleted?.(res);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => {
        if (!open) {
          setErrorMsg(null);
        }
        onOpenChange(open);
      }}
      size="md"
      title={
        mode === "shrink"
          ? t("downloads.dialogs.shrinkTitle")
          : t("downloads.dialogs.convertTitle")
      }
      description={`${filename} — ${
        mode === "shrink"
          ? t("downloads.dialogs.shrinkDesc")
          : t("downloads.dialogs.convertDesc")
      }`}
      footer={
        <>
          <Button
            variant="secondary"
            isDisabled={busy}
            onPress={() => onOpenChange(false)}
          >
            {t("downloads.dialogs.cancel")}
          </Button>
          <Button
            variant="primary"
            isDisabled={busy}
            onPress={() => void handleRun()}
          >
            {busy
              ? t("downloads.dialogs.processingNow")
              : mode === "shrink"
                ? t("downloads.dialogs.runShrink")
                : t("downloads.dialogs.runConvert")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-gutter-md">
        {mode === "convert" ? (
          <Select<MediaConvertFormat>
            label={t("downloads.dialogs.convertFormatLabel")}
            selectedKey={format}
            onSelectionChange={(key) => setFormat(key)}
            options={CONVERT_FORMAT_OPTIONS}
          />
        ) : (
          <TextField
            label={t("downloads.dialogs.targetMbLabel")}
            value={targetMbDraft}
            onChange={(val) => {
              setTargetMbDraft(val);
              setErrorMsg(null);
            }}
            mono
            inputMode="decimal"
            trailingElement={
              <span className="font-mono text-mono-xs text-dd-text-muted">
                MB
              </span>
            }
          />
        )}
        {errorMsg ? (
          <p className="font-body text-body-sm text-dd-error">{errorMsg}</p>
        ) : null}
        {result ? (
          <div className="rounded-lg border border-dd-border bg-dd-surface-low p-gutter-md flex flex-col gap-gutter-xs">
            <div className="flex items-center justify-between gap-gutter-sm">
              <Badge variant="success">{t("downloads.dialogs.toolDoneBadge")}</Badge>
              <span className="font-mono text-mono-xs text-dd-text tabular-nums">
                {formatBytes(result.sizeBytes, locale)}
                {result.videoBitrateKbps
                  ? ` · ${result.videoBitrateKbps} kbps`
                  : ""}
              </span>
            </div>
            <span className="font-mono text-mono-xs text-dd-text-secondary break-all">
              {result.outputPath}
            </span>
          </div>
        ) : null}
      </div>
    </Dialog>
  );
}
