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
  className = "",
}: TabsProps) {
  const layoutId = useId();

  return (
    <AriaTabs
      selectedKey={selectedKey}
      defaultSelectedKey={defaultSelectedKey ?? items[0]?.id}
      onSelectionChange={(k: Key) => onSelectionChange?.(String(k))}
      className={`flex flex-col gap-gutter-xl w-full min-w-0 ${className}`}
    >
      <LayoutGroup id={layoutId}>
        <AriaTabList
          aria-label={ariaLabel}
          className="inline-flex flex-wrap items-center gap-1 p-1 rounded-xl bg-dd-surface-container border border-dd-border self-start max-w-full"
        >
          {items.map((item) => (
            <AriaTab
              key={item.id}
              id={item.id}
              isDisabled={item.isDisabled}
              className="relative px-3 py-1.5 rounded-lg inline-flex items-center gap-2 cursor-pointer select-none outline-none font-label text-label-md text-dd-text-secondary hover:text-dd-text hover:bg-dd-surface/70 selected:text-dd-on-primary focus-visible:ring-2 focus-visible:ring-dd-primary transition-colors duration-150 ease-state-change disabled:opacity-40 disabled:pointer-events-none whitespace-nowrap"
            >
              {({ isSelected }) => (
                <>
                  {isSelected ? (
                    <m.span
                      layoutId={`${layoutId}-active-pill`}
                      transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
                      className="absolute inset-0 rounded-lg bg-dd-primary"
                    />
                  ) : null}
                  {item.icon ? (
                    <span
                      aria-hidden="true"
                      className={`relative z-10 flex items-center shrink-0 transition-colors duration-150 ${
                        isSelected ? "text-dd-on-primary" : "text-dd-text-muted"
                      }`}
                    >
                      {item.icon}
                    </span>
                  ) : null}
                  <span className="relative z-10">{item.label}</span>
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
          className="outline-none focus-visible:ring-2 focus-visible:ring-dd-primary rounded w-full min-w-0"
        >
          {item.content}
        </AriaTabPanel>
      ))}
    </AriaTabs>
  );
}
