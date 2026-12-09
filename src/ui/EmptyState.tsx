import * as m from "motion/react-m";
import type { ReactNode } from "react";

export interface EmptyStateProps {
  icon?: ReactNode;
  title: string;
  description?: string;
  action?: ReactNode;
  className?: string;
}

export function EmptyState({
  icon,
  title,
  description,
  action,
  className = "",
}: EmptyStateProps) {
  return (
    <m.div
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.18, ease: [0.2, 0, 0, 1] }}
      className={`w-full flex flex-col items-center justify-center p-section text-center ${className}`}
    >
      {icon ? (
        <div aria-hidden="true" className="mb-gutter-md text-dd-text-muted">
          {icon}
        </div>
      ) : null}
      <p className="font-title text-title-md text-dd-text">{title}</p>
      {description ? (
        <p className="font-body text-body-sm text-dd-text-muted mt-gutter-xs max-w-md">
          {description}
        </p>
      ) : null}
      {action ? <div className="mt-gutter-lg">{action}</div> : null}
    </m.div>
  );
}
