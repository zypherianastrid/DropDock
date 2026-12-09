import { useId } from "react";
import type { Key } from "react-aria-components";
import { Label, ToggleButton, ToggleButtonGroup } from "react-aria-components";

export interface SegmentedOption<T extends string = string> {
  value: T;
  label: string;
  disabled?: boolean;
}

export interface SegmentedControlProps<T extends string = string> {
  options: readonly SegmentedOption<T>[];
  value: T;
  onChange: (value: T) => void;
  label?: string;
  "aria-label"?: string;
  fullWidth?: boolean;
  className?: string;
}

export function SegmentedControl<T extends string = string>({
  options,
  value,
  onChange,
  label,
  "aria-label": ariaLabel,
  fullWidth = false,
  className = "",
}: SegmentedControlProps<T>) {
  const labelId = useId();

  return (
    <div
      className={`flex flex-col gap-gutter-xs ${fullWidth ? "w-full" : "inline-flex"} ${className}`}
    >
      {label ? (
        <Label id={labelId} className="font-label text-label-md text-dd-text">
          {label}
        </Label>
      ) : null}
      <ToggleButtonGroup
        selectionMode="single"
        disallowEmptySelection
        selectedKeys={new Set<Key>([value])}
        onSelectionChange={(keys) => {
          const first = keys.values().next().value;
          if (first !== undefined) onChange(String(first) as T);
        }}
        aria-label={label ? undefined : ariaLabel}
        aria-labelledby={label ? labelId : undefined}
        className={`items-center p-0.5 rounded bg-dd-surface-container ${
          fullWidth ? "grid w-full" : "inline-flex"
        }`}
        style={
          fullWidth
            ? {
                gridTemplateColumns: `repeat(${options.length}, minmax(0, 1fr))`,
              }
            : undefined
        }
      >
        {options.map((opt) => (
          <ToggleButton
            key={opt.value}
            id={opt.value}
            isDisabled={opt.disabled}
            className="appearance-none relative flex items-center justify-center px-gutter-sm py-1 rounded-sm cursor-pointer select-none outline-none font-label text-label-md text-dd-text-muted hover:text-dd-text selected:text-dd-text selected:bg-dd-surface selected:shadow-sm dark:selected:bg-dark-surface-container-high focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-dd-primary disabled:opacity-40 disabled:pointer-events-none transition-[background-color,color,box-shadow] duration-150 ease-state-change"
          >
            {opt.label}
          </ToggleButton>
        ))}
      </ToggleButtonGroup>
    </div>
  );
}
