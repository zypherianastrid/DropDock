import type { SearchFieldProps as AriaSearchFieldProps } from "react-aria-components";
import {
  Input as AriaInput,
  SearchField as AriaSearchField,
} from "react-aria-components";
import { IconSearch } from "./Icons";
import { Kbd } from "./Kbd";

export interface SearchFieldProps
  extends Omit<AriaSearchFieldProps, "className"> {
  placeholder?: string;
  className?: string;
  inputRef?: React.RefObject<HTMLInputElement | null>;
}

export function SearchField({
  placeholder = "Search downloads",
  className = "",
  inputRef,
  ...props
}: SearchFieldProps) {
  const showShortcutHint = !props.value;
  return (
    <AriaSearchField
      {...props}
      aria-label={props["aria-label"] ?? "Search downloads"}
      className={`relative flex items-center w-full max-w-xs ${className}`}
    >
      <IconSearch
        aria-hidden="true"
        className="w-4 h-4 text-dd-text-muted absolute left-3 pointer-events-none"
      />
      <AriaInput
        ref={inputRef}
        placeholder={placeholder}
        className={`appearance-none w-full pl-9 ${showShortcutHint ? "pr-14" : "pr-3"} py-1.5 rounded bg-dd-surface-container border border-transparent text-body-sm text-dd-text placeholder:text-dd-text-muted transition-[background-color,border-color] duration-150 ease-state-change focus:outline-none focus:bg-dd-surface focus:border-dd-outline focus-visible:ring-2 focus-visible:ring-dd-primary [&::-webkit-search-cancel-button]:appearance-none`}
      />
      {showShortcutHint ? (
        <span
          aria-hidden="true"
          className="absolute right-2 pointer-events-none"
        >
          <Kbd className="bg-dd-surface/80 border-0 text-[10px]">Ctrl+K</Kbd>
        </span>
      ) : null}
    </AriaSearchField>
  );
}
