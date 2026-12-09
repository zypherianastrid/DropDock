import type { ReactNode } from "react";

export interface KbdProps {
  children: ReactNode;
  className?: string;
}

export function Kbd({ children, className = "" }: KbdProps) {
  return (
    <kbd
      className={`inline-flex items-center justify-center min-w-5 px-1.5 py-0.5 rounded-sm bg-dd-surface-container font-mono text-mono-xs text-dd-text-muted ${className}`}
    >
      {children}
    </kbd>
  );
}
