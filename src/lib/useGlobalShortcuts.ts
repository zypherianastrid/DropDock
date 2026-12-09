import { type RefObject, useEffect } from "react";

interface GlobalShortcutsOptions {
  searchRef: RefObject<HTMLInputElement | null>;
  searchValue: string;
  onClearSearch: () => void;
  onNavigate: (path: string) => void;
  onNewUrl?: () => void;
}

function isEditableElement(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
    return true;
  }
  return target.isContentEditable;
}

export function useGlobalShortcuts({
  searchRef,
  searchValue,
  onClearSearch,
  onNavigate,
  onNewUrl,
}: GlobalShortcutsOptions) {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const key = event.key.toLowerCase();

      if ((event.ctrlKey || event.metaKey) && key === "k") {
        event.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
        return;
      }

      if ((event.ctrlKey || event.metaKey) && key === ",") {
        event.preventDefault();
        onNavigate("/settings");
        return;
      }

      if ((event.ctrlKey || event.metaKey) && key === "n") {
        event.preventDefault();
        onNewUrl?.();
        return;
      }

      if (
        event.key === "/" &&
        !event.ctrlKey &&
        !event.metaKey &&
        !event.altKey
      ) {
        if (!isEditableElement(event.target)) {
          event.preventDefault();
          searchRef.current?.focus();
          return;
        }
      }

      if (event.altKey && !event.ctrlKey && !event.metaKey) {
        const routeMap: Record<string, string> = {
          "1": "/all",
          "2": "/active",
          "3": "/paused",
          "4": "/completed",
          "5": "/scheduled",
        };
        const targetRoute = routeMap[event.key];
        if (targetRoute) {
          event.preventDefault();
          onNavigate(targetRoute);
          return;
        }
      }

      if (
        event.key === "Escape" &&
        document.activeElement === searchRef.current
      ) {
        if (searchValue.length > 0) {
          event.preventDefault();
          onClearSearch();
        } else {
          searchRef.current?.blur();
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClearSearch, onNavigate, onNewUrl, searchRef, searchValue]);
}
