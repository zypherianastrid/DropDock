import { LayoutGroup } from "motion/react";
import * as m from "motion/react-m";
import { type ReactNode, useId } from "react";
import type { Key } from "react-aria-components";
import {
  Tab as AriaTab,
  TabList as AriaTabList,
  TabPanel as AriaTabPanel,
  Tabs as AriaTabs,
} from "react-aria-components";

export interface TabItem {
  id: string;
  label: string;
  icon?: ReactNode;
  content: ReactNode;
  isDisabled?: boolean;
}

export interface TabsProps {
  items: readonly TabItem[];
  selectedKey?: string;
  defaultSelectedKey?: string;
  onSelectionChange?: (key: string) => void;
  "aria-label": string;
  variant?: "horizontal" | "with-icon";
  className?: string;
}

export function Tabs({
  items,
  selectedKey,
  defaultSelectedKey,
  onSelectionChange,
  "aria-label": ariaLabel,
  variant = "horizontal",
  className = "",
}: TabsProps) {
  const layoutId = useId();

  return (
    <AriaTabs
      selectedKey={selectedKey}
      defaultSelectedKey={defaultSelectedKey ?? items[0]?.id}
      onSelectionChange={(k: Key) => onSelectionChange?.(String(k))}
      className={`flex flex-col gap-gutter-xl ${className}`}
    >
      <LayoutGroup id={layoutId}>
        <AriaTabList
          aria-label={ariaLabel}
          className="flex items-center gap-gutter-xl border-b border-dd-border"
        >
          {items.map((item) => (
            <AriaTab
              key={item.id}
              id={item.id}
              isDisabled={item.isDisabled}
              className="relative pb-gutter-md inline-flex items-center gap-gutter-xs cursor-pointer select-none outline-none font-label text-label-lg text-dd-text-muted hover:text-dd-text selected:text-dd-text focus-visible:ring-2 focus-visible:ring-dd-primary rounded-t-sm transition-colors duration-100 ease-state-change disabled:opacity-40 disabled:pointer-events-none"
            >
              {({ isSelected }) => (
                <>
                  {variant === "with-icon" && item.icon ? (
                    <span aria-hidden="true" className="flex items-center">
                      {item.icon}
                    </span>
                  ) : null}
                  <span>{item.label}</span>
                  {isSelected ? (
                    <m.span
                      layoutId={`${layoutId}-underline`}
                      transition={{ duration: 0.16, ease: [0.2, 0, 0, 1] }}
                      className="absolute left-0 right-0 -bottom-px h-0.5 bg-dd-primary"
                    />
                  ) : null}
                </>
              )}
            </AriaTab>
          ))}
        </AriaTabList>
      </LayoutGroup>
      {items.map((item) => (
        <AriaTabPanel
          key={item.id}
          id={item.id}
          className="outline-none focus-visible:ring-2 focus-visible:ring-dd-primary rounded"
        >
          {item.content}
        </AriaTabPanel>
      ))}
    </AriaTabs>
  );
}
