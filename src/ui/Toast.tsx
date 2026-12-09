import { AnimatePresence } from "motion/react";
import * as m from "motion/react-m";
import {
  UNSTABLE_Toast as AriaToast,
  UNSTABLE_ToastContent as AriaToastContent,
  UNSTABLE_ToastRegion as AriaToastRegion,
  UNSTABLE_ToastQueue as ToastQueue,
} from "react-aria-components";
import { IconButton } from "./Button";
import {
  IconCheckCircleOutline,
  IconClose,
  IconErrorOutline,
  IconInfoOutline,
  IconWarningOutline,
} from "./Icons";

export interface ToastPayload {
  title: string;
  description?: string;
  tone?: "info" | "success" | "warning" | "error";
}

const toastQueue = new ToastQueue<ToastPayload>({
  maxVisibleToasts: 4,
});

export function addToast(payload: ToastPayload, timeout = 4500) {
  return toastQueue.add(payload, { timeout });
}

export function ToastRegion() {
  return (
    <AriaToastRegion
      queue={toastQueue}
      aria-label="Notifications"
      className="fixed bottom-gutter-lg right-gutter-lg z-[70] flex flex-col gap-gutter-sm w-80 pointer-events-none outline-none"
    >
      {({ toast }) => {
        const tone = toast.content.tone ?? "info";
        const Icon =
          tone === "success"
            ? IconCheckCircleOutline
            : tone === "warning"
              ? IconWarningOutline
              : tone === "error"
                ? IconErrorOutline
                : IconInfoOutline;
        const iconTone =
          tone === "success"
            ? "text-dd-success"
            : tone === "warning"
              ? "text-dd-warning"
              : tone === "error"
                ? "text-dd-error"
                : "text-dd-text-muted";

        return (
          <AriaToast
            key={toast.key}
            toast={toast}
            className="pointer-events-auto outline-none"
          >
            <AnimatePresence>
              <m.div
                initial={{ opacity: 0, y: 8, scale: 0.98 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{ opacity: 0, y: 4, scale: 0.98 }}
                transition={{ duration: 0.18, ease: [0.2, 0, 0, 1] }}
                className="flex items-start justify-between gap-gutter-md p-gutter-md rounded-lg bg-dd-surface border border-dd-border shadow-[0_8px_24px_rgba(0,0,0,0.08)] dark:shadow-none"
              >
                <AriaToastContent className="flex items-start gap-gutter-sm min-w-0">
                  <Icon
                    aria-hidden="true"
                    className={`w-4 h-4 mt-0.5 shrink-0 ${iconTone}`}
                  />
                  <div className="flex flex-col gap-0.5 min-w-0">
                    <span className="font-title text-title-sm text-dd-text">
                      {toast.content.title}
                    </span>
                    {toast.content.description ? (
                      <span className="font-body text-body-sm text-dd-text-muted">
                        {toast.content.description}
                      </span>
                    ) : null}
                  </div>
                </AriaToastContent>
                <IconButton
                  slot="close"
                  aria-label="Dismiss notification"
                  className="w-6 h-6 shrink-0 border-0"
                >
                  <IconClose className="w-3.5 h-3.5" />
                </IconButton>
              </m.div>
            </AnimatePresence>
          </AriaToast>
        );
      }}
    </AriaToastRegion>
  );
}
