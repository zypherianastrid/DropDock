import type { ReactNode } from "react";
import type { SwitchProps as AriaSwitchProps } from "react-aria-components";
import { Switch as AriaSwitch } from "react-aria-components";

export interface SwitchProps
  extends Omit<AriaSwitchProps, "className" | "children"> {
  label?: string;
  description?: string;
  icon?: ReactNode;
  variant?: "standard" | "label" | "description";
  className?: string;
}

export function Switch({
  label,
  description,
  icon,
  variant = description ? "description" : label ? "label" : "standard",
  className = "",
  ...props
}: SwitchProps) {
  const control = (
    <AriaSwitch
      {...props}
      aria-label={props["aria-label"] ?? label}
      className={`group inline-flex items-center gap-gutter-md cursor-pointer select-none outline-none disabled:opacity-50 disabled:pointer-events-none ${
        variant === "standard" ? "" : "justify-between w-full"
      } ${className}`}
    >
      {variant !== "standard" ? (
        <span className="flex items-start gap-gutter-md min-w-0">
          {icon ? (
            <span
              aria-hidden="true"
              className="mt-0.5 text-dd-text-muted shrink-0"
            >
              {icon}
            </span>
          ) : null}
          <span className="flex flex-col min-w-0">
            {label ? (
              <span className="font-label text-label-lg text-dd-text">
                {label}
              </span>
            ) : null}
            {variant === "description" && description ? (
              <span className="font-body text-body-sm text-dd-text-muted">
                {description}
              </span>
            ) : null}
          </span>
        </span>
      ) : null}

      <span className="relative inline-flex h-5 w-9 shrink-0 rounded-full bg-dd-surface-high p-0.5 transition-colors duration-150 ease-state-change group-selected:bg-dd-primary group-focus-visible:ring-2 group-focus-visible:ring-dd-primary group-focus-visible:ring-offset-1">
        <span className="pointer-events-none inline-block h-4 w-4 rounded-full bg-light-surface shadow-[0_1px_2px_rgba(0,0,0,0.2)] transition-transform duration-150 ease-state-change translate-x-0 group-selected:ltr:translate-x-4 group-selected:rtl:-translate-x-4 group-selected:bg-dd-on-primary" />
      </span>
    </AriaSwitch>
  );

  return control;
}
