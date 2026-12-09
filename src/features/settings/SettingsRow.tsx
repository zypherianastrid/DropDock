import { Time } from "@internationalized/date";
import type { ReactNode } from "react";

export interface SettingsRowProps {
  icon?: ReactNode;
  title: string;
  description?: string;
  children: ReactNode;
}

export function SettingsRow({
  icon,
  title,
  description,
  children,
}: SettingsRowProps) {
  return (
    <div className="py-gutter-md first:pt-0 last:pb-0 flex flex-wrap items-center justify-between gap-gutter-lg">
      <div className="flex items-start gap-gutter-md min-w-[240px] flex-1">
        {icon ? (
          <span
            className="mt-0.5 text-dd-text-muted shrink-0"
            aria-hidden="true"
          >
            {icon}
          </span>
        ) : null}
        <div className="flex flex-col gap-0.5">
          <span className="font-label text-label-lg text-dd-text">{title}</span>
          {description ? (
            <span className="font-body text-body-sm text-dd-text-muted">
              {description}
            </span>
          ) : null}
        </div>
      </div>
      <div className="shrink-0 flex items-center gap-gutter-sm">{children}</div>
    </div>
  );
}

export function parseTime24(hhmm: string): Time {
  const match = /^([01]?\d|2[0-3]):([0-5]\d)$/.exec(hhmm.trim());
  if (!match) return new Time(0, 0);
  return new Time(Number(match[1]), Number(match[2]));
}

export function formatTime24(value: Time): string {
  const hh = String(value.hour).padStart(2, "0");
  const mm = String(value.minute).padStart(2, "0");
  return `${hh}:${mm}`;
}
