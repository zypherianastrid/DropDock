import type { ReactNode } from "react";
import type { Key } from "react-aria-components";
import {
  Menu as AriaMenu,
  MenuItem as AriaMenuItem,
  Keyboard,
  MenuTrigger,
  Popover,
  Separator,
} from "react-aria-components";

export interface MenuEntry {
  id: string;
  label: string;
  icon?: ReactNode;
  shortcut?: string;
  tone?: "default" | "danger";
  isDisabled?: boolean;
  separatorAfter?: boolean;
}

export interface MenuProps {
  trigger: ReactNode;
  items: readonly MenuEntry[];
  onAction: (id: string) => void;
  "aria-label"?: string;
}

export function MenuList({
  items,
  onAction,
  "aria-label": ariaLabel = "Menu",
}: {
  items: readonly MenuEntry[];
  onAction: (id: string) => void;
  "aria-label"?: string;
}) {
  return (
    <AriaMenu
      aria-label={ariaLabel}
      onAction={(key: Key) => onAction(String(key))}
      className="min-w-44 p-1 outline-none"
    >
      {items.flatMap((item) => {
        const menuItem = (
          <AriaMenuItem
            key={item.id}
            id={item.id}
            textValue={item.label}
            isDisabled={item.isDisabled}
            className={`flex items-center justify-between gap-gutter-md px-gutter-sm py-1.5 rounded-sm cursor-pointer select-none outline-none font-label text-label-md transition-colors duration-100 ease-state-change disabled:opacity-40 disabled:pointer-events-none ${
              item.tone === "danger"
                ? "text-dd-error focus:bg-dd-error focus:text-dd-on-error"
                : "text-dd-text focus:bg-dd-surface-container"
            }`}
          >
            <span className="flex items-center gap-gutter-sm min-w-0">
              {item.icon ? (
                <span aria-hidden="true" className="flex items-center shrink-0">
                  {item.icon}
                </span>
              ) : null}
              <span className="truncate">{item.label}</span>
            </span>
            {item.shortcut ? (
              <Keyboard className="font-mono text-label-sm text-dd-text-muted shrink-0">
                {item.shortcut}
              </Keyboard>
            ) : null}
          </AriaMenuItem>
        );
        return item.separatorAfter
          ? [
              menuItem,
              <Separator
                key={`${item.id}-sep`}
                className="my-1 h-px bg-dd-border"
              />,
            ]
          : [menuItem];
      })}
    </AriaMenu>
  );
}

export function Menu({
  trigger,
  items,
  onAction,
  "aria-label": ariaLabel,
}: MenuProps) {
  return (
    <MenuTrigger>
      {trigger}
      <Popover
        offset={4}
        className="z-[60] rounded-lg bg-dd-surface border border-dd-border shadow-[0_8px_24px_rgba(0,0,0,0.08)] dark:shadow-none outline-none transition-[opacity,transform] duration-180 ease-surface-enter exiting:duration-120 exiting:ease-surface-exit entering:opacity-0 entering:-translate-y-1 exiting:opacity-0 exiting:-translate-y-1"
      >
        <MenuList items={items} onAction={onAction} aria-label={ariaLabel} />
      </Popover>
    </MenuTrigger>
  );
}
