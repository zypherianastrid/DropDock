import type { ReactNode } from "react";
import { FileTrigger } from "react-aria-components";
import { Button, type ButtonProps } from "./Button";

export interface FileUploadTriggerProps {
  acceptedFileTypes?: string[];
  onSelectFiles: (files: FileList | null) => void;
  buttonVariant?: ButtonProps["variant"];
  buttonSize?: ButtonProps["size"];
  isDisabled?: boolean;
  children: ReactNode;
  className?: string;
}

export function FileUploadTrigger({
  acceptedFileTypes,
  onSelectFiles,
  buttonVariant = "secondary",
  buttonSize = "sm",
  isDisabled = false,
  children,
  className = "",
}: FileUploadTriggerProps) {
  return (
    <FileTrigger acceptedFileTypes={acceptedFileTypes} onSelect={onSelectFiles}>
      <Button
        variant={buttonVariant}
        size={buttonSize}
        isDisabled={isDisabled}
        className={className}
      >
        {children}
      </Button>
    </FileTrigger>
  );
}
