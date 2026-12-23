import type { ReactNode } from "react";
import type { VariantProps } from "tailwind-variants";
import { tv } from "./tv";

const badgeStyles = tv({
  base: "inline-flex items-center gap-1 px-gutter-sm py-0.5 rounded-sm font-label tabular-nums whitespace-nowrap shrink-0",
  variants: {
    variant: {
      neutral: "bg-dd-surface-container text-dd-text-secondary text-label-sm",
      accent: "bg-dd-primary/12 text-dd-primary dark:bg-dd-primary/16 text-label-sm",
      success:
        "bg-[#ecfdf5] text-[#15803d] dark:bg-[#052e16]/60 dark:text-[#4cc38a] text-label-sm",
      warning:
        "bg-[#fffbeb] text-[#b45309] dark:bg-[#451a03]/60 dark:text-[#f5b942] text-label-sm",
      error:
        "bg-[#fef2f2] text-[#dc2626] dark:bg-[#450a0a]/60 dark:text-[#f87171] text-label-sm",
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
    <span className="inline-flex items-center gap-1.5 px-gutter-sm py-gutter-xs rounded-lg bg-dd-surface border border-dd-border shadow-[0_1px_2px_rgba(24,28,50,0.03)] dark:shadow-none">
      <span
        className={`w-1.5 h-1.5 rounded-full inline-block ${
          active ? "bg-dd-primary" : "bg-dd-text-muted/50"
        }`}
      />
      <span className="font-mono text-mono-xs text-dd-text-secondary tabular-nums">
        {speedText}
      </span>
    </span>
  );
}
