import type { ReactNode } from "react";
import type { CheckboxProps as AriaCheckboxProps } from "react-aria-components";
import { Checkbox as AriaCheckbox } from "react-aria-components";
import { IconCheck, IconRemove } from "./Icons";

export interface CheckboxProps
  extends Omit<AriaCheckboxProps, "className" | "children"> {
  label?: ReactNode;
  description?: string;
  trailing?: ReactNode;
  className?: string;
}

export function Checkbox({
  label,
  description,
  trailing,
  className = "",
  ...props
}: CheckboxProps) {
  return (
    <AriaCheckbox
      {...props}
      className={`relative group flex items-center justify-between gap-gutter-md min-h-9 px-2 py-1.5 rounded-sm cursor-pointer select-none outline-none hover:bg-dd-surface-high/60 focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-dd-primary disabled:opacity-50 disabled:pointer-events-none ${className}`}
    >
      {({ isSelected, isIndeterminate }) => (
        <>
          <span className="flex items-start gap-gutter-md min-w-0">
            <span
              aria-hidden="true"
              className={`mt-0.5 inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-[5px] border transition-colors duration-150 ${
                isSelected || isIndeterminate
                  ? "border-dd-primary bg-dd-primary text-light-on-primary dark:text-dark-on-primary"
                  : "border-dd-outline bg-dd-surface-lowest text-transparent"
              }`}
            >
              {isIndeterminate ? (
                <IconRemove className="w-3 h-3" />
              ) : isSelected ? (
                <IconCheck className="w-3 h-3" />
              ) : null}
            </span>
            <span className="flex flex-col min-w-0">
              {label ? (
                <span className="font-body text-body-sm text-dd-text truncate">
                  {label}
                </span>
              ) : null}
              {description ? (
                <span className="font-body text-[11px] text-dd-text-muted truncate">
                  {description}
                </span>
              ) : null}
            </span>
          </span>
          {trailing ? (
            <span className="shrink-0 font-mono text-[11px] text-dd-text-muted tabular-nums">
              {trailing}
            </span>
          ) : null}
        </>
      )}
    </AriaCheckbox>
  );
}
