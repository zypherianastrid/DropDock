import { ProgressBar as AriaProgressBar, Group } from "react-aria-components";

export interface ProgressBarProps {
  value: number;
  maxValue?: number;
  label?: string;
  "aria-label"?: string;
  size?: "sm" | "md";
  tone?: "primary" | "muted" | "success" | "error";
  isIndeterminate?: boolean;
  className?: string;
}

export function ProgressBar({
  value,
  maxValue = 100,
  label,
  "aria-label": ariaLabel,
  size = "sm",
  tone = "primary",
  isIndeterminate = false,
  className = "",
}: ProgressBarProps) {
  const heightClass = size === "md" ? "h-2" : "h-1.5";
  const barToneClass =
    tone === "success"
      ? "bg-dd-success"
      : tone === "error"
        ? "bg-dd-error"
        : tone === "muted"
          ? "bg-dd-text-muted"
          : "bg-dd-primary";

  return (
    <AriaProgressBar
      value={value}
      maxValue={maxValue}
      isIndeterminate={isIndeterminate}
      aria-label={ariaLabel ?? label ?? "Progress"}
      className={`w-full ${className}`}
    >
      {({ percentage }) => {
        const clamped = Math.max(0, Math.min(100, percentage ?? 0));
        return (
          <div
            className={`w-full ${heightClass} bg-dd-surface-container rounded-full overflow-hidden`}
          >
            <div
              className={`h-full w-full ${barToneClass} rounded-full origin-left transition-transform duration-400 ease-linear`}
              style={{
                transform: isIndeterminate
                  ? "scaleX(0.35)"
                  : `scaleX(${clamped / 100})`,
              }}
            />
          </div>
        );
      }}
    </AriaProgressBar>
  );
}

export interface SegmentSlice {
  id: string | number;
  progress: number;
  status?: "active" | "completed" | "paused" | "error";
}

export interface SegmentBarProps {
  segments: readonly SegmentSlice[];
  height?: "sm" | "md";
  "aria-label"?: string;
  className?: string;
}

export function SegmentBar({
  segments,
  height = "sm",
  "aria-label": ariaLabel = "Segment download progress",
  className = "",
}: SegmentBarProps) {
  const heightClass = height === "md" ? "h-2" : "h-1.5";

  return (
    <Group
      aria-label={ariaLabel}
      className={`w-full flex items-center gap-0.5 ${className}`}
    >
      {segments.map((seg) => {
        const clamped = Math.max(0, Math.min(1, seg.progress));
        const fillClass =
          seg.status === "error"
            ? "bg-dd-error"
            : seg.status === "paused"
              ? "bg-dd-text-muted"
              : seg.status === "completed"
                ? "bg-dd-success"
                : "bg-dd-primary";

        return (
          <div
            key={seg.id}
            className={`flex-1 ${heightClass} bg-dd-surface-container rounded-full overflow-hidden`}
          >
            <div
              className={`h-full w-full ${fillClass} rounded-full origin-left transition-transform duration-400 ease-linear`}
              style={{ transform: `scaleX(${clamped})` }}
            />
          </div>
        );
      })}
    </Group>
  );
}
