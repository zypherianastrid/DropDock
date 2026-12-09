import type { ReactNode, RefObject } from "react";
import type { TextFieldProps as AriaTextFieldProps } from "react-aria-components";
import {
  Input as AriaInput,
  TextArea as AriaTextArea,
  TextField as AriaTextField,
  FieldError,
  Label,
  Text,
} from "react-aria-components";

export interface TextFieldProps
  extends Omit<AriaTextFieldProps, "className" | "children"> {
  label?: string;
  description?: string;
  errorMessage?: string;
  placeholder?: string;
  leadingIcon?: ReactNode;
  trailingElement?: ReactNode;
  mono?: boolean;
  multiline?: boolean;
  rows?: number;
  className?: string;
  inputClassName?: string;
  inputRef?: RefObject<HTMLInputElement | null>;
}

export function TextField({
  label,
  description,
  errorMessage,
  placeholder,
  leadingIcon,
  trailingElement,
  mono = false,
  multiline = false,
  rows = 4,
  className = "",
  inputClassName = "",
  inputRef,
  ...props
}: TextFieldProps) {
  return (
    <AriaTextField
      {...props}
      isInvalid={props.isInvalid ?? Boolean(errorMessage)}
      className={`flex flex-col gap-gutter-xs w-full ${className}`}
    >
      {label ? (
        <Label className="font-label text-label-md text-dd-text">{label}</Label>
      ) : null}
      <div className="relative flex items-center w-full">
        {leadingIcon ? (
          <span
            aria-hidden="true"
            className="absolute left-3 flex items-center text-dd-text-muted pointer-events-none"
          >
            {leadingIcon}
          </span>
        ) : null}
        {multiline ? (
          <AriaTextArea
            rows={rows}
            placeholder={placeholder}
            className={`appearance-none w-full py-gutter-sm px-gutter-md rounded border border-dd-border text-dd-text placeholder:text-dd-text-muted transition-[background-color,border-color] duration-150 ease-state-change focus:outline-none focus:border-dd-outline focus-visible:border-dd-primary focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-dd-primary disabled:opacity-50 resize-y dropdock-scroll ${
              props.isReadOnly
                ? "bg-dd-surface-container/60 text-dd-text-muted"
                : "bg-dd-surface-container"
            } ${mono ? "font-mono text-mono-sm" : "font-body text-body-md"} invalid:border-dd-error ${inputClassName}`}
          />
        ) : (
          <AriaInput
            ref={inputRef}
            placeholder={placeholder}
            className={`appearance-none w-full py-gutter-sm rounded border border-dd-border text-dd-text placeholder:text-dd-text-muted transition-[background-color,border-color] duration-150 ease-state-change focus:outline-none focus:border-dd-outline focus-visible:border-dd-primary focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-dd-primary disabled:opacity-50 ${
              props.isReadOnly
                ? "bg-dd-surface-container/60 text-dd-text-muted"
                : "bg-dd-surface-container"
            } ${mono ? "font-mono text-mono-sm" : "font-body text-body-md"} ${
              leadingIcon ? "pl-9" : "px-gutter-md"
            } ${trailingElement ? "pr-9" : leadingIcon ? "pr-3" : ""} invalid:border-dd-error ${inputClassName}`}
          />
        )}
        {trailingElement ? (
          <span className="absolute right-2 flex items-center">
            {trailingElement}
          </span>
        ) : null}
      </div>
      {description && !errorMessage ? (
        <Text
          slot="description"
          className="font-body text-body-sm text-dd-text-muted"
        >
          {description}
        </Text>
      ) : null}
      <FieldError className="font-body text-body-sm text-dd-error">
        {errorMessage}
      </FieldError>
    </AriaTextField>
  );
}
