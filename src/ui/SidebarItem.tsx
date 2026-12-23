import * as m from "motion/react-m";
import type { ReactNode } from "react";
import { Button } from "./Button";

export interface SidebarItemProps {
  label: string;
  icon: ReactNode;
  badge?: string | number;
  active?: boolean;
  layoutId?: string;
  onPress?: () => void;
}

export function SidebarItem({
  label,
  icon,
  badge,
  active = false,
  layoutId,
  onPress,
}: SidebarItemProps) {
  return (
    <Button
      variant="navItem"
      active={layoutId ? false : active}
      aria-current={active ? "page" : undefined}
      onPress={onPress}
      className="relative"
    >
      {active && layoutId ? (
        <m.span
          layoutId={layoutId}
          transition={{ duration: 0.14, ease: [0.22, 1, 0.36, 1] }}
          className="pointer-events-none absolute inset-0 rounded-lg bg-dd-primary shadow-[0_1px_2px_rgba(24,28,50,0.12)] dark:shadow-none"
        />
      ) : null}
      <span className="relative z-10 flex items-center gap-gutter-sm min-w-0">
        <span
          aria-hidden="true"
          className={`flex items-center shrink-0 transition-colors duration-150 ${
            active ? "text-dd-on-primary" : "text-dd-text-muted"
          }`}
        >
          {icon}
        </span>
        <span
          className={`font-label text-label-lg truncate transition-colors duration-150 ${
            active ? "text-dd-on-primary font-medium" : "text-dd-text-secondary"
          }`}
        >
          {label}
        </span>
      </span>
      {badge !== undefined ? (
        <span
          className={`relative z-10 font-mono text-mono-xs tabular-nums shrink-0 transition-colors duration-150 ${
            active ? "text-dd-on-primary/85" : "text-dd-text-muted"
          }`}
        >
          {badge}
        </span>
      ) : null}
    </Button>
  );
}
