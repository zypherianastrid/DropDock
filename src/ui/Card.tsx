import type { ReactNode } from "react";
import type { VariantProps } from "tailwind-variants";
import { tv } from "./tv";

const cardStyles = tv({
  base: "rounded-lg border border-dd-border transition-[background-color,border-color,box-shadow] duration-150 ease-state-change",
  variants: {
    variant: {
      outlined:
        "bg-dd-surface p-gutter-xl shadow-[0_1px_2px_rgba(0,0,0,0.03)] dark:shadow-none",
      elevated:
        "bg-dd-surface p-gutter-xl shadow-[0_2px_8px_rgba(0,0,0,0.05)] dark:shadow-none",
      action:
        "bg-dd-surface p-gutter-xl flex flex-wrap items-center justify-between gap-gutter-lg shadow-[0_1px_2px_rgba(0,0,0,0.03)] dark:shadow-none",
      interactive:
        "bg-dd-surface p-gutter-lg cursor-pointer hover:bg-dd-surface-container/60 hover:border-dd-outline shadow-[0_1px_2px_rgba(0,0,0,0.03)] dark:shadow-none",
    },
  },
  defaultVariants: {
    variant: "outlined",
  },
});

export interface CardProps extends VariantProps<typeof cardStyles> {
  title?: string;
  description?: string;
  headerAction?: ReactNode;
  children: ReactNode;
  className?: string;
}

export function Card({
  variant,
  title,
  description,
  headerAction,
  children,
  className,
}: CardProps) {
  return (
    <div className={cardStyles({ variant, className })}>
      {title || description || headerAction ? (
        <div className="flex items-start justify-between gap-gutter-md mb-gutter-lg">
          <div className="flex flex-col gap-0.5">
            {title ? (
              <h2 className="font-title text-title-md text-dd-text">{title}</h2>
            ) : null}
            {description ? (
              <p className="font-body text-body-sm text-dd-text-muted">
                {description}
              </p>
            ) : null}
          </div>
          {headerAction ? <div className="shrink-0">{headerAction}</div> : null}
        </div>
      ) : null}
      {children}
    </div>
  );
}
