import type { ReactNode } from "react";
import type { VariantProps } from "tailwind-variants";
import { tv } from "./tv";

const badgeStyles = tv({
  base: "inline-flex items-center gap-1 px-gutter-sm py-0.5 rounded-sm font-label tabular-nums whitespace-nowrap shrink-0",
  variants: {
    variant: {
      neutral: "bg-dd-surface-container text-dd-text-muted text-label-sm",
      success: "bg-dd-surface-container text-dd-success text-label-sm",
      warning: "bg-dd-surface-container text-dd-warning text-label-sm",
      error: "bg-dd-surface-container text-dd-error text-label-sm",
    },
  },
  defaultVariants: {
    variant: "neutral",
  },
});

export interface BadgeProps extends VariantProps<typeof badgeStyles> {
  children: ReactNode;
  className?: string;
}

export function Badge({ variant, children, className }: BadgeProps) {
  return (
    <span className={badgeStyles({ variant, className })}>{children}</span>
  );
}

export interface SpeedIndicatorProps {
  speedText: string;
  active?: boolean;
}

export function SpeedIndicator({
  speedText,
  active = false,
}: SpeedIndicatorProps) {
  return (
    <span className="inline-flex items-center gap-1.5 px-gutter-sm py-gutter-xs rounded-sm bg-dd-surface-container">
      <span
        className={`w-1.5 h-1.5 rounded-full inline-block ${
          active ? "bg-dd-success" : "bg-dd-text-muted/50"
        }`}
      />
      <span className="font-mono text-mono-xs text-dd-text-secondary tabular-nums">
        {speedText}
      </span>
    </span>
  );
}
