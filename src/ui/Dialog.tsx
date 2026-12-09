import type { ReactNode } from "react";
import {
  Dialog as AriaDialog,
  DialogTrigger,
  Heading,
  Modal,
  ModalOverlay,
} from "react-aria-components";
import { Button, IconButton } from "./Button";
import { IconClose } from "./Icons";

export interface DialogProps {
  isOpen?: boolean;
  onOpenChange?: (isOpen: boolean) => void;
  title: string;
  description?: string;
  children: ReactNode;
  footer?: ReactNode;
  variant?: "standard" | "alert" | "drawer";
  size?: "sm" | "md" | "lg";
  isDismissable?: boolean;
}

export function Dialog({
  isOpen,
  onOpenChange,
  title,
  description,
  children,
  footer,
  variant = "standard",
  size = "md",
  isDismissable = true,
}: DialogProps) {
  const widthClass =
    variant === "drawer"
      ? "w-full max-w-md h-full rounded-none rounded-l-xl"
      : size === "sm"
        ? "w-full max-w-sm rounded-xl"
        : size === "lg"
          ? "w-full max-w-2xl rounded-xl"
          : "w-full max-w-lg rounded-xl";

  return (
    <ModalOverlay
      isOpen={isOpen}
      onOpenChange={onOpenChange}
      isDismissable={variant === "alert" ? false : isDismissable}
      className={`fixed inset-0 z-50 bg-light-primary/20 dark:bg-black/50 flex transition-opacity duration-180 ease-surface-enter entering:opacity-0 exiting:opacity-0 exiting:duration-120 ${
        variant === "drawer"
          ? "justify-end items-stretch p-0"
          : "items-center justify-center p-gutter-xl"
      }`}
    >
      <Modal
        className={`${widthClass} bg-dd-surface border border-dd-border shadow-[0_16px_48px_rgba(0,0,0,0.12)] dark:shadow-none outline-none transition-[opacity,transform] duration-180 ease-surface-enter exiting:duration-120 exiting:ease-surface-exit ${
          variant === "drawer"
            ? "entering:translate-x-6 entering:opacity-0 exiting:translate-x-6 exiting:opacity-0"
            : "entering:scale-95 entering:translate-y-2 entering:opacity-0 exiting:scale-95 exiting:translate-y-1 exiting:opacity-0"
        }`}
      >
        <AriaDialog
          role={variant === "alert" ? "alertdialog" : "dialog"}
          className="flex flex-col h-full max-h-[85vh] py-gutter-xl gap-gutter-lg outline-none"
        >
          {({ close }) => (
            <>
              <div className="flex items-start justify-between gap-gutter-md shrink-0 px-gutter-xl">
                <div className="flex flex-col gap-gutter-xs">
                  <Heading
                    slot="title"
                    className="font-headline text-headline-md text-dd-text"
                  >
                    {title}
                  </Heading>
                  {description ? (
                    <p className="font-body text-body-sm text-dd-text-muted">
                      {description}
                    </p>
                  ) : null}
                </div>
                {variant !== "alert" ? (
                  <IconButton aria-label="Close dialog" onPress={close}>
                    <IconClose className="w-4 h-4" />
                  </IconButton>
                ) : null}
              </div>

              <div className="flex-1 min-h-0 overflow-auto dropdock-scroll px-gutter-xl py-1">
                {children}
              </div>

              {footer ? (
                <div className="flex items-center justify-end gap-gutter-sm pt-gutter-sm shrink-0 px-gutter-xl">
                  {footer}
                </div>
              ) : null}
            </>
          )}
        </AriaDialog>
      </Modal>
    </ModalOverlay>
  );
}

export interface AlertDialogProps {
  isOpen: boolean;
  onOpenChange: (isOpen: boolean) => void;
  title: string;
  description: string;
  confirmLabel?: string;
  cancelLabel?: string;
  tone?: "primary" | "danger";
  onConfirm: () => void;
}

export function AlertDialog({
  isOpen,
  onOpenChange,
  title,
  description,
  confirmLabel = "Confirm",
  cancelLabel = "Cancel",
  tone = "primary",
  onConfirm,
}: AlertDialogProps) {
  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={onOpenChange}
      variant="alert"
      size="sm"
      title={title}
      description={description}
      footer={
        <>
          <Button variant="secondary" onPress={() => onOpenChange(false)}>
            {cancelLabel}
          </Button>
          <Button
            variant={tone === "danger" ? "danger" : "primary"}
            onPress={() => {
              onConfirm();
              onOpenChange(false);
            }}
          >
            {confirmLabel}
          </Button>
        </>
      }
    >
      <div />
    </Dialog>
  );
}

export { DialogTrigger };
