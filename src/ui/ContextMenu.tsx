import { type ReactNode, useRef, useState } from "react";
import { Group, Popover } from "react-aria-components";
import { type MenuEntry, MenuList } from "./Menu";

export interface ContextMenuProps {
  items: readonly MenuEntry[];
  onAction: (id: string) => void;
  children: ReactNode;
  className?: string;
  "aria-label"?: string;
}

export interface ControlledContextMenuProps {
  isOpen: boolean;
  onOpenChange: (isOpen: boolean) => void;
  point: { x: number; y: number };
  items: readonly MenuEntry[];
  onAction: (id: string) => void;
  "aria-label"?: string;
}

export function ControlledContextMenu({
  isOpen,
  onOpenChange,
  point,
  items,
  onAction,
  "aria-label": ariaLabel = "Context menu",
}: ControlledContextMenuProps) {
  const anchorRef = useRef<HTMLDivElement>(null);

  return (
    <>
      <div
        ref={anchorRef}
        aria-hidden="true"
        className="fixed w-px h-px pointer-events-none"
        style={{ left: point.x, top: point.y }}
      />
      <Popover
        isOpen={isOpen}
        onOpenChange={onOpenChange}
        triggerRef={anchorRef}
        placement="bottom start"
        offset={2}
        className="z-[60] rounded-lg bg-dd-surface border border-dd-border shadow-md outline-none transition-[opacity,transform] duration-180 ease-surface-enter exiting:duration-120 exiting:ease-surface-exit entering:opacity-0 entering:scale-95 exiting:opacity-0 exiting:scale-95"
      >
        <MenuList
          items={items}
          aria-label={ariaLabel}
          onAction={(id) => {
            onOpenChange(false);
            onAction(id);
          }}
        />
      </Popover>
    </>
  );
}

export function ContextMenu({
  items,
  onAction,
  children,
  className = "",
  "aria-label": ariaLabel = "Context menu",
}: ContextMenuProps) {
  const [open, setOpen] = useState(false);
  const [point, setPoint] = useState({ x: 0, y: 0 });
  const anchorRef = useRef<HTMLDivElement>(null);

  const openAt = (x: number, y: number) => {
    setPoint({ x, y });
    setOpen(true);
  };

  return (
    <Group
      aria-label={ariaLabel}
      className={className}
      onContextMenu={(event) => {
        event.preventDefault();
        openAt(event.clientX, event.clientY);
      }}
      onKeyDown={(event) => {
        if (
          (event.shiftKey && event.key === "F10") ||
          event.key === "ContextMenu"
        ) {
          event.preventDefault();
          const rect = event.currentTarget.getBoundingClientRect();
          openAt(rect.left + 16, rect.top + 16);
        }
      }}
    >
      {children}
      <div
        ref={anchorRef}
        aria-hidden="true"
        className="fixed w-px h-px pointer-events-none"
        style={{ left: point.x, top: point.y }}
      />
      <Popover
        isOpen={open}
        onOpenChange={setOpen}
        triggerRef={anchorRef}
        placement="bottom start"
        offset={2}
        className="rounded-lg bg-dd-surface border border-dd-border shadow-md outline-none transition-[opacity,transform] duration-180 ease-surface-enter exiting:duration-120 exiting:ease-surface-exit entering:opacity-0 entering:scale-95 exiting:opacity-0 exiting:scale-95"
      >
        <MenuList
          items={items}
          aria-label={ariaLabel}
          onAction={(id) => {
            setOpen(false);
            onAction(id);
          }}
        />
      </Popover>
    </Group>
  );
}
