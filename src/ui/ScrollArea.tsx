import type { ReactNode } from "react";

export interface ScrollAreaProps {
  children: ReactNode;
  className?: string;
}

export function ScrollArea({ children, className = "" }: ScrollAreaProps) {
  return (
    <div className={`dropdock-scroll overflow-auto ${className}`}>
      {children}
    </div>
  );
}
