import type { ReactNode } from "react";
import type { Key } from "react-aria-components";
import {
  Button as AriaButton,
  Select as AriaSelect,
  Label,
  ListBox,
  ListBoxItem,
  Popover,
  SelectValue,
} from "react-aria-components";
import { IconCheck, IconExpandMore } from "./Icons";

export interface SelectOption<T extends string = string> {
  id: T;
  label: string;
  description?: string;
  icon?: ReactNode;
}

export interface SelectProps<T extends string = string> {
  label?: string;
  "aria-label"?: string;
  options: readonly SelectOption<T>[];
  selectedKey: T;
  onSelectionChange: (key: T) => void;
  placeholder?: string;
  isDisabled?: boolean;
  size?: "sm" | "md";
  className?: string;
}

export function Select<T extends string = string>({
  label,
  "aria-label": ariaLabel,
  options,
  selectedKey,
  onSelectionChange,
  placeholder = "Select option",
  isDisabled,
  size = "md",
  className = "",
}: SelectProps<T>) {
  const triggerClass =
    size === "sm"
      ? "appearance-none w-full h-8 inline-flex items-center justify-between gap-gutter-xs px-gutter-sm py-0 rounded bg-dd-surface-container border border-dd-border font-label text-label-md text-dd-text cursor-pointer outline-none transition-[background-color,border-color] duration-150 ease-state-change hover:bg-dd-surface-high focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-dd-primary disabled:opacity-50 disabled:pointer-events-none"
      : "appearance-none w-full inline-flex items-center justify-between gap-gutter-sm px-gutter-md py-1.5 rounded bg-dd-surface-container border border-dd-border font-label text-label-lg text-dd-text cursor-pointer outline-none transition-[background-color,border-color] duration-150 ease-state-change hover:bg-dd-surface-high focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-dd-primary disabled:opacity-50 disabled:pointer-events-none";

  return (
    <AriaSelect
      selectedKey={selectedKey}
      onSelectionChange={(key: Key | null) => {
        if (key !== null) onSelectionChange(String(key) as T);
      }}
      aria-label={ariaLabel ?? label}
      isDisabled={isDisabled}
      placeholder={placeholder}
      className={`flex flex-col gap-gutter-xs ${className}`}
    >
      {label ? (
        <Label className="font-label text-label-md text-dd-text">{label}</Label>
      ) : null}
      <AriaButton className={triggerClass}>
        <SelectValue className="truncate min-w-0" />
        <IconExpandMore
          aria-hidden="true"
          className="w-4 h-4 text-dd-text-muted shrink-0"
        />
      </AriaButton>
      <Popover
        offset={4}
        className="z-[60] min-w-(--trigger-width) rounded-lg bg-dd-surface border border-dd-border shadow-[0_8px_24px_rgba(0,0,0,0.08)] dark:shadow-none p-1 outline-none entering:animate-in exiting:animate-out transition-[opacity,transform] duration-180 ease-surface-enter exiting:duration-120 exiting:ease-surface-exit entering:opacity-0 entering:-translate-y-1 exiting:opacity-0 exiting:-translate-y-1"
      >
        <ListBox
          items={options}
          className="outline-none max-h-60 overflow-auto dropdock-scroll"
        >
          {(item) => (
            <ListBoxItem
              id={item.id}
              textValue={item.label}
              className="group flex items-center justify-between gap-gutter-sm px-gutter-sm py-1.5 rounded-sm cursor-pointer select-none outline-none font-label text-label-md text-dd-text focus:bg-dd-surface-container hovered:bg-dd-surface-low selected:font-semibold"
            >
              {({ isSelected }) => (
                <>
                  <div className="flex items-center gap-gutter-sm min-w-0">
                    {item.icon ? (
                      <span
                        aria-hidden="true"
                        className="shrink-0 flex items-center justify-center"
                      >
                        {item.icon}
                      </span>
                    ) : null}
                    <div className="flex flex-col min-w-0">
                      <span className="truncate">{item.label}</span>
                      {item.description ? (
                        <span className="font-body text-body-sm text-dd-text-muted truncate">
                          {item.description}
                        </span>
                      ) : null}
                    </div>
                  </div>
                  {isSelected ? (
                    <IconCheck
                      aria-hidden="true"
                      className="w-3.5 h-3.5 text-dd-primary shrink-0"
                    />
                  ) : null}
                </>
              )}
            </ListBoxItem>
          )}
        </ListBox>
      </Popover>
    </AriaSelect>
  );
}
