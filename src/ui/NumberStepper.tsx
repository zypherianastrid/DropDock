import type { NumberFieldProps as AriaNumberFieldProps } from "react-aria-components";
import {
  Button as AriaButton,
  Group as AriaGroup,
  Input as AriaInput,
  NumberField as AriaNumberField,
  Label,
} from "react-aria-components";

export interface NumberStepperProps
  extends Omit<AriaNumberFieldProps, "className" | "children"> {
  label?: string;
  decrementLabel?: string;
  incrementLabel?: string;
  className?: string;
}

export function NumberStepper({
  label,
  decrementLabel = "Decrease value",
  incrementLabel = "Increase value",
  className = "",
  ...props
}: NumberStepperProps) {
  return (
    <AriaNumberField
      {...props}
      className={`inline-flex flex-col gap-gutter-xs ${className}`}
    >
      {label ? (
        <Label className="font-label text-label-md text-dd-text">{label}</Label>
      ) : null}
      <AriaGroup className="w-fit inline-flex items-center rounded bg-dd-surface-container border border-dd-border focus-within:ring-2 focus-within:ring-dd-primary">
        <AriaButton
          slot="decrement"
          aria-label={decrementLabel}
          className="appearance-none px-gutter-sm py-1 text-dd-text-muted hover:text-dd-text hover:bg-dd-surface-high rounded-l cursor-pointer transition-colors duration-150 ease-state-change disabled:opacity-40 disabled:pointer-events-none"
        >
          −
        </AriaButton>
        <AriaInput className="appearance-none w-12 text-center bg-transparent border-0 font-label text-label-md text-dd-text tabular-nums focus:outline-none py-1" />
        <AriaButton
          slot="increment"
          aria-label={incrementLabel}
          className="appearance-none px-gutter-sm py-1 text-dd-text-muted hover:text-dd-text hover:bg-dd-surface-high rounded-r cursor-pointer transition-colors duration-150 ease-state-change disabled:opacity-40 disabled:pointer-events-none"
        >
          +
        </AriaButton>
      </AriaGroup>
    </AriaNumberField>
  );
}
