import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { QueueCompletionAction } from "../lib/bindings";
import { useAppStore } from "../stores/appStore";
import { addToast, Badge, Button, Dialog, IconScheduleOutline } from "../ui";

function resolveActionDescriptionKey(action: QueueCompletionAction): string {
  switch (action) {
    case "sleep":
      return "settings.powerCountdown.descSleep";
    case "hibernate":
      return "settings.powerCountdown.descHibernate";
    case "shutDown":
      return "settings.powerCountdown.descShutDown";
    case "closeApp":
      return "settings.powerCountdown.descCloseApp";
    default:
      return "settings.powerCountdown.descCloseApp";
  }
}

export function PowerCountdownDialog() {
  const { t } = useTranslation();
  const powerCountdown = useAppStore((s) => s.powerCountdown);
  const cancelPowerCountdown = useAppStore((s) => s.cancelPowerCountdown);
  const refreshSnapshot = useAppStore((s) => s.refreshSnapshot);

  const [displaySeconds, setDisplaySeconds] = useState(
    powerCountdown?.remainingSeconds ?? 0,
  );
  const [cancelling, setCancelling] = useState(false);

  useEffect(() => {
    if (!powerCountdown) return;
    setDisplaySeconds(powerCountdown.remainingSeconds);

    const timer = window.setInterval(() => {
      setDisplaySeconds((prev) => {
        if (prev <= 1) {
          void refreshSnapshot();
          return 0;
        }
        return prev - 1;
      });
    }, 1000);

    return () => window.clearInterval(timer);
  }, [powerCountdown, refreshSnapshot]);

  if (!powerCountdown || powerCountdown.action === "doNothing") {
    return null;
  }

  const actionLabelKey = `settings.schedule.action${powerCountdown.action.charAt(0).toUpperCase()}${powerCountdown.action.slice(1)}`;
  const descriptionText = t(
    resolveActionDescriptionKey(powerCountdown.action),
    {
      seconds: displaySeconds,
    },
  );

  const handleCancel = async () => {
    setCancelling(true);
    try {
      await cancelPowerCountdown();
      addToast({
        title: t("settings.powerCountdown.cancelledToast"),
        tone: "info",
      });
    } finally {
      setCancelling(false);
    }
  };

  return (
    <Dialog
      isOpen
      variant="alert"
      size="sm"
      title={t("settings.powerCountdown.title")}
      description={descriptionText}
      footer={
        <Button
          variant="primary"
          isDisabled={cancelling}
          onPress={() => void handleCancel()}
        >
          {t("settings.powerCountdown.cancelButton")}
        </Button>
      }
    >
      <div className="flex items-center justify-between gap-gutter-md p-gutter-md rounded-lg bg-dd-surface-low border border-dd-border">
        <div className="flex items-center gap-gutter-sm min-w-0">
          <IconScheduleOutline
            aria-hidden="true"
            className="w-4 h-4 text-dd-warning shrink-0"
          />
          <span className="font-label text-label-md text-dd-text truncate">
            {t(actionLabelKey)}
          </span>
        </div>
        <Badge variant="warning">
          {t("settings.powerCountdown.remainingBadge", {
            seconds: displaySeconds,
          })}
        </Badge>
      </div>
    </Dialog>
  );
}
