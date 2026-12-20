import { type FocusEvent, type ReactNode, useEffect, useRef, useState } from "react";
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
  delay = 100,
  placement = "top",
}: TooltipProps) {
  const [open, setOpen] = useState(false);
  const timerRef = useRef<number | null>(null);

  const clearTimer = () => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  };

  useEffect(() => clearTimer, []);

  const scheduleOpen = () => {
    clearTimer();
    if (delay <= 0) {
      setOpen(true);
      return;
    }
    timerRef.current = window.setTimeout(() => {
      setOpen(true);
    }, delay);
  };

  const closeNow = () => {
    clearTimer();
    setOpen(false);
  };

  useEffect(() => {
    const handleVisibility = () => {
      if (document.hidden) {
        closeNow();
      }
    };
    window.addEventListener("blur", closeNow);
    document.addEventListener("visibilitychange", handleVisibility);
    return () => {
      window.removeEventListener("blur", closeNow);
      document.removeEventListener("visibilitychange", handleVisibility);
    };
  }, []);

  const handleFocus = (e: FocusEvent<HTMLSpanElement>) => {
    const target = e.target;
    if (target instanceof Element) {
      try {
        if (!target.matches(":focus-visible")) {
          return;
        }
      } catch {
        return;
      }
    }
    scheduleOpen();
  };

  return (
    <TooltipTrigger isOpen={open} onOpenChange={setOpen} delay={delay}>
      <span
        className="inline-flex shrink-0"
        onPointerEnter={scheduleOpen}
        onPointerLeave={closeNow}
        onPointerDown={closeNow}
        onFocus={handleFocus}
        onBlur={closeNow}
      >
        {children}
      </span>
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
