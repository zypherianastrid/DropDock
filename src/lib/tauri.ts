import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauriRuntime } from "./ipc";

export interface AppMetadata {
  name: string;
  version: string;
}

export interface StorageInfo {
  path: string;
  availableBytes: number;
  totalBytes: number;
}

export const APP_VERSION = "1.3.1";

export async function fetchAppMetadata(): Promise<AppMetadata> {
  if (!isTauriRuntime()) {
    return { name: "DropDock", version: APP_VERSION };
  }
  return invoke<AppMetadata>("get_app_metadata");
}

export async function fetchStorageInfo(
  path?: string,
): Promise<StorageInfo | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<StorageInfo>("get_storage_info", { path: path ?? null });
}

export async function showMainWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("show_main_window");
}

export async function minimizeWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().minimize();
}

/// Minimizes the mini window while recording a minimize intent so the
/// outside-click blur auto-close never dismisses a minimized confirmation dialog.
export async function minimizeMiniWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("minimize_mini_window");
}

export async function toggleMaximizeWindow(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  const win = getCurrentWindow();
  await win.toggleMaximize();
  return win.isMaximized();
}

export async function closeWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().close();
}

export async function subscribeWindowMaximized(
  onChange: (maximized: boolean) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  const win = getCurrentWindow();
  onChange(await win.isMaximized());
  return win.onResized(async () => {
    onChange(await win.isMaximized());
  });
}
