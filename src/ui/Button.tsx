import type { ReactNode } from "react";
import type { ButtonProps as AriaButtonProps } from "react-aria-components";
import { Button as AriaButton } from "react-aria-components";
import type { VariantProps } from "tailwind-variants";
import { Tooltip, type TooltipProps } from "./Tooltip";
import { tv } from "./tv";

const buttonStyles = tv({
  base: "appearance-none inline-flex items-center justify-center font-label cursor-pointer select-none outline-none transition-[background-color,border-color,color,transform] duration-150 ease-state-change focus-visible:ring-2 focus-visible:ring-dd-primary disabled:opacity-45 disabled:pointer-events-none",
  variants: {
    variant: {
      primary:
        "gap-gutter-xs px-gutter-lg py-1.5 rounded bg-light-primary text-light-on-primary hover:bg-light-primary-container active:scale-[0.98] dark:bg-dark-primary dark:text-dark-on-primary dark:hover:bg-dark-primary-container dark:shadow-[inset_0_1px_0_rgba(255,255,255,0.2)]",
      secondary:
        "gap-gutter-xs px-gutter-md py-1.5 rounded bg-dd-surface-container text-dd-text hover:bg-dd-surface-high active:scale-[0.98] dark:shadow-[inset_0_1px_0_rgba(255,255,255,0.05)]",
      ghost:
        "gap-gutter-xs px-gutter-sm py-1.5 rounded text-dd-text-secondary hover:text-dd-text hover:bg-dd-surface-container active:scale-[0.98]",
      danger:
        "gap-gutter-xs px-gutter-md py-1.5 rounded bg-dd-error text-dd-on-error hover:opacity-90 active:scale-[0.98]",
      icon: "w-8 h-8 rounded bg-transparent text-dd-text-muted hover:bg-dd-surface-container hover:text-dd-text active:scale-[0.98]",
      sidebar:
        "w-full justify-between px-gutter-sm py-gutter-xs rounded text-dd-text hover:bg-dd-surface-container active:scale-[0.99]",
      navItem:
        "w-full justify-between px-gutter-sm py-1.5 rounded-sm text-dd-text-secondary hover:text-dd-text hover:bg-dd-surface-container/60 active:scale-[0.99]",
      caption:
        "w-11 h-full text-dd-text-muted hover:bg-dd-surface-container hover:text-dd-text",
      captionClose:
        "w-11 h-full text-dd-text-muted hover:bg-dd-error hover:text-dd-on-error",
    },
    size: {
      sm: "text-label-md",
      md: "text-label-lg",
    },
    active: {
      true: "",
      false: "",
    },
  },
  compoundVariants: [
    {
      variant: "navItem",
      active: true,
      class: "bg-dd-surface-container text-dd-text",
    },
    {
      variant: "icon",
      class: "p-0",
    },
  ],
  defaultVariants: {
    variant: "secondary",
    size: "md",
    active: false,
  },
});

export interface ButtonProps
  extends Omit<AriaButtonProps, "className">,
    VariantProps<typeof buttonStyles> {
  className?: string;
}

export function Button({
  variant,
  size,
  active,
  className,
  children,
  ...props
}: ButtonProps) {
  return (
    <AriaButton
      {...props}
      className={buttonStyles({ variant, size, active, className })}
    >
      {children}
    </AriaButton>
  );
}

export interface IconButtonProps
  extends Omit<ButtonProps, "variant" | "aria-label"> {
  "aria-label": string;
  tooltip?: ReactNode | false;
  tooltipPlacement?: TooltipProps["placement"];
}

export function IconButton({
  "aria-label": ariaLabel,
  tooltip,
  tooltipPlacement = "top",
  className,
  children,
  ...props
}: IconButtonProps) {
  const button = (
    <Button
      {...props}
      variant="icon"
      aria-label={ariaLabel}
      className={className}
    >
      {children}
    </Button>
  );

  if (tooltip === false) {
    return button;
  }

  return (
    <Tooltip content={tooltip ?? ariaLabel} placement={tooltipPlacement}>
      {button}
    </Tooltip>
  );
}
