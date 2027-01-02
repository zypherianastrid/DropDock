import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { AppSettings_Serialize, McpCliInfo } from "../../lib/bindings";
import { ipcGetMcpCliInfo } from "../../lib/ipc";
import {
  addToast,
  Badge,
  Button,
  Card,
  IconContentCopyOutline,
  IconHubOutline,
  IconTerminal,
  Switch,
  TextField,
} from "../../ui";
import { SettingsRow } from "./SettingsRow";

export interface McpCliSettingsTabProps {
  settings: AppSettings_Serialize;
  onPatch: (patch: Partial<AppSettings_Serialize>) => void;
}

const MCP_TOOLS = [
  "add_download",
  "pause_download",
  "resume_download",
  "list_downloads",
  "get_download_status",
  "wait_for_download",
  "remove_downloads",
  "set_speed_limit",
  "list_queues",
  "verify_download",
  "grab_links",
  "send_to_device",
] as const;

const CLI_COMMANDS: ReadonlyArray<{ cmd: string; key: string }> = [
  { cmd: 'dropdock-cli download "<url>"', key: "download" },
  { cmd: "dropdock-cli list", key: "list" },
  { cmd: "dropdock-cli pause <id>", key: "pause" },
  { cmd: "dropdock-cli resume <id>", key: "resume" },
  { cmd: "dropdock-cli serve --port 6800", key: "serve" },
  { cmd: "dropdock-cli mcp", key: "mcp" },
  { cmd: "dropdock-cli discover", key: "discover" },
  { cmd: "dropdock-cli pair <host:port> <code>", key: "pair" },
  { cmd: 'dropdock-cli send <host:port> "<url>" --token <tok>', key: "send" },
  {
    cmd: 'dropdock-cli handover <host:port> "<file>" --token <tok>',
    key: "handover",
  },
];

export function McpCliSettingsTab({
  settings,
  onPatch,
}: McpCliSettingsTabProps) {
  const { t } = useTranslation();
  const [info, setInfo] = useState<McpCliInfo | null>(null);

  useEffect(() => {
    let active = true;
    void ipcGetMcpCliInfo()
      .then((res) => {
        if (active) setInfo(res);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  const cliPath = info?.cliPath ?? "dropdock-cli.exe";

  const mcpJsonConfig = useMemo(
    () =>
      JSON.stringify(
        {
          mcpServers: {
            dropdock: {
              command: cliPath,
              args: ["mcp"],
            },
          },
        },
        null,
        2,
      ),
    [cliPath],
  );

  const claudeCodeCommand = useMemo(
    () => `claude mcp add dropdock -- "${cliPath}" mcp`,
    [cliPath],
  );

  const copyText = (text: string, label: string) => {
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(text).catch(() => {});
    }
    addToast({ title: t("settings.mcp.copiedToast", { label }), tone: "success" });
  };

  return (
    <div className="flex flex-col gap-gutter-xl">
      <Card
        variant="outlined"
        title={t("settings.mcp.accessTitle")}
        description={t("settings.mcp.accessDesc")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <SettingsRow
            icon={<IconHubOutline className="w-4 h-4" />}
            title={t("settings.mcp.enableTitle")}
            description={t("settings.mcp.enableDesc")}
          >
            <Switch
              aria-label={t("settings.mcp.enableTitle")}
              isSelected={settings.mcpEnabled}
              onChange={(mcpEnabled) => onPatch({ mcpEnabled })}
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconTerminal className="w-4 h-4" />}
            title={t("settings.mcp.cliStatusTitle")}
            description={
              info
                ? t("settings.mcp.cliStatusDesc", {
                    version: info.version,
                    dbPath: info.dbPath,
                  })
                : t("settings.mcp.cliStatusLoading")
            }
          >
            <div className="flex items-center gap-gutter-sm shrink-0">
              <Badge variant={settings.mcpEnabled ? "accent" : "neutral"}>
                {settings.mcpEnabled
                  ? t("settings.mcp.stateEnabled")
                  : t("settings.mcp.stateDisabled")}
              </Badge>
              <Badge variant={info?.cliInstalled ? "success" : "warning"}>
                {info?.cliInstalled
                  ? t("settings.mcp.cliReady")
                  : t("settings.mcp.cliMissing")}
              </Badge>
            </div>
          </SettingsRow>

          <div className="py-gutter-md flex flex-col gap-gutter-sm">
            <div className="flex items-center justify-between gap-gutter-sm">
              <span className="font-label text-label-md text-dd-text">
                {t("settings.mcp.toolsTitle")}
              </span>
              <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums">
                {MCP_TOOLS.length}
              </span>
            </div>
            <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-gutter-sm">
              {MCP_TOOLS.map((tool) => (
                <div
                  key={tool}
                  className="h-8 px-2.5 rounded-lg border border-dd-border bg-dd-surface-low flex items-center min-w-0"
                >
                  <span className="font-mono text-mono-xs text-dd-text-secondary truncate">
                    {tool}
                  </span>
                </div>
              ))}
            </div>
          </div>
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.mcp.configTitle")}
        description={t("settings.mcp.configDesc")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col gap-gutter-md">
          <div className="flex items-end gap-gutter-sm">
            <div className="flex-1 min-w-0">
              <TextField
                label={t("settings.mcp.cliPathLabel")}
                value={cliPath}
                isReadOnly
                mono
              />
            </div>
            <Button
              variant="secondary"
              onPress={() => copyText(cliPath, t("settings.mcp.cliPathLabel"))}
            >
              <IconContentCopyOutline className="w-4 h-4" />
              <span>{t("settings.copyAction")}</span>
            </Button>
          </div>

          <div className="flex flex-col gap-gutter-xs">
            <div className="flex items-center justify-between gap-gutter-sm">
              <span className="font-label text-label-md text-dd-text">
                {t("settings.mcp.jsonConfigLabel")}
              </span>
              <Button
                variant="secondary"
                size="sm"
                onPress={() =>
                  copyText(mcpJsonConfig, t("settings.mcp.jsonConfigLabel"))
                }
              >
                <IconContentCopyOutline className="w-4 h-4" />
                <span>{t("settings.copyAction")}</span>
              </Button>
            </div>
            <TextField
              aria-label={t("settings.mcp.jsonConfigLabel")}
              value={mcpJsonConfig}
              isReadOnly
              multiline
              rows={8}
              mono
            />
          </div>

          <div className="flex items-end gap-gutter-sm">
            <div className="flex-1 min-w-0">
              <TextField
                label={t("settings.mcp.claudeCodeLabel")}
                value={claudeCodeCommand}
                isReadOnly
                mono
              />
            </div>
            <Button
              variant="secondary"
              onPress={() =>
                copyText(claudeCodeCommand, t("settings.mcp.claudeCodeLabel"))
              }
            >
              <IconContentCopyOutline className="w-4 h-4" />
              <span>{t("settings.copyAction")}</span>
            </Button>
          </div>
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.mcp.commandsTitle")}
        description={t("settings.mcp.commandsDesc")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          {CLI_COMMANDS.map((entry) => (
            <div
              key={entry.key}
              className="py-2 flex flex-wrap items-center justify-between gap-gutter-sm"
            >
              <code className="font-mono text-mono-xs text-dd-text">
                {entry.cmd}
              </code>
              <span className="font-body text-body-sm text-dd-text-muted">
                {t(`settings.mcp.cmds.${entry.key}`)}
              </span>
            </div>
          ))}
        </div>
      </Card>
    </div>
  );
}
