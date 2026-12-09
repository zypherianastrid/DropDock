import type { ReactNode } from "react";
import type { PopoverProps as AriaPopoverProps } from "react-aria-components";
import {
  Dialog as AriaDialog,
  Popover as AriaPopover,
  DialogTrigger,
} from "react-aria-components";

export interface PopoverProps extends Omit<AriaPopoverProps, "className"> {
  children: ReactNode;
  className?: string;
}

export function Popover({ children, className = "", ...props }: PopoverProps) {
  return (
    <AriaPopover
      offset={props.offset ?? 6}
      {...props}
      className={`z-[60] rounded-lg bg-dd-surface border border-dd-border shadow-[0_8px_24px_rgba(0,0,0,0.08)] dark:shadow-none p-gutter-md outline-none transition-[opacity,transform] duration-180 ease-surface-enter exiting:duration-120 exiting:ease-surface-exit entering:opacity-0 entering:-translate-y-1 exiting:opacity-0 exiting:-translate-y-1 ${className}`}
    >
      <AriaDialog className="outline-none">{children}</AriaDialog>
    </AriaPopover>
  );
}

export { DialogTrigger as PopoverTrigger };
