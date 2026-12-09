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
          transition={{ duration: 0.14, ease: [0.2, 0, 0, 1] }}
          className="pointer-events-none absolute inset-0 rounded-sm bg-dd-surface-container"
        />
      ) : null}
      <span className="relative z-10 flex items-center gap-gutter-sm min-w-0">
        <span
          aria-hidden="true"
          className={`flex items-center shrink-0 ${
            active ? "text-dd-text" : "text-dd-text-muted"
          }`}
        >
          {icon}
        </span>
        <span className="font-label text-label-lg truncate">{label}</span>
      </span>
      {badge !== undefined ? (
        <span className="relative z-10 font-label text-label-sm text-dd-text-muted tabular-nums shrink-0">
          {badge}
        </span>
      ) : null}
    </Button>
  );
}
