import type { ReactNode } from "react";
import { Tooltip as AriaTooltip, TooltipTrigger } from "react-aria-components";
import { Kbd } from "./Kbd";

export interface TooltipProps {
  children: ReactNode;
  content: ReactNode;
  shortcut?: string;
  delay?: number;
  placement?: "top" | "bottom" | "left" | "right";
}

export function Tooltip({
  children,
  content,
  shortcut,
  delay = 400,
  placement = "top",
}: TooltipProps) {
  return (
    <TooltipTrigger delay={delay}>
      {children}
      <AriaTooltip
        placement={placement}
        offset={6}
        className="z-[80] inline-flex items-center gap-gutter-sm px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary shadow-sm font-label text-label-sm dark:bg-dark-surface-container-high dark:text-dark-on-surface dark:border dark:border-dark-outline-variant transition-[opacity,transform] duration-120 ease-surface-enter entering:opacity-0 entering:scale-95 exiting:opacity-0 exiting:scale-95"
      >
        <span>{content}</span>
        {shortcut ? (
          <Kbd className="bg-transparent border-white/25 text-inherit">
            {shortcut}
          </Kbd>
        ) : null}
      </AriaTooltip>
    </TooltipTrigger>
  );
}
